//! The desktop through UI Automation: read a window, press its controls and fill its fields without
//! the pointer and without bringing it to the front.
//!
//! Parts are adapted from Freefall (github.com/walidboulanouar/freefall, `clients/windows`), MIT,
//! see `licenses/freefall-MIT.txt`: the cached tree walk, the order of the press patterns, the
//! handling of password fields and the JPEG encoder.

use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::ManuallyDrop;
use std::time::Duration;

use windows::Win32::Foundation::{CloseHandle, HGLOBAL, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatJpeg, GUID_WICPixelFormat24bppBGR,
    IWICBitmapFrameEncode, IWICImagingFactory, WICBitmapEncoderNoCache,
};
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::System::Com::StructuredStorage::{
    CreateStreamOnHGlobal, IPropertyBag2, PROPBAG2,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    IBindCtx, STATFLAG_NONAME, STATSTG, STREAM_SEEK_SET,
};
use windows::Win32::System::Threading::{
    AttachThreadInput, GetCurrentThreadId, OpenProcess, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::System::Variant::{VARIANT, VARIANT_0, VARIANT_0_0, VARIANT_0_0_0, VT_R4};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, KF_FLAG_DEFAULT,
    SHGetKnownFolderItem, SIGDN_NORMALDISPLAY,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, BSTR, GUID, Interface, PCWSTR, PWSTR, w};

use crate::hands::{Control, Desktop, FOLDER, Key, Target, VALUE_MAX, Window};

/// Elements looked at in one read, so that a huge window cannot stall the job.
const NODES_MAX: usize = 6000;
const DEPTH_MAX: usize = 60;
/// Longest edge of a window picture, in pixels.
const PICTURE_MAX: i32 = 1568;
const CALL_TIMEOUT_MS: u32 = 4000;
/// `PW_RENDERFULLCONTENT`: also what the GPU draws, such as a browser page.
const RENDER_FULL: PRINT_WINDOW_FLAGS = PRINT_WINDOW_FLAGS(2);
/// The call timed out; the press itself may have worked, for example by opening a dialog.
const UIA_TIMED_OUT: i32 = 0x8013_1505_u32 as i32;

/// Consoles run commands, the others are the desktop itself.
const HIDDEN_CLASSES: &[&str] = &[
    "ConsoleWindowClass",
    "CASCADIA_HOSTING_WINDOW_CLASS",
    "PseudoConsoleWindow",
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
];

fn err(what: &'static str) -> impl Fn(windows::core::Error) -> String {
    move |e| format!("{what}: {:#010x}", e.code().0)
}

fn hwnd(id: isize) -> HWND {
    HWND(id as *mut c_void)
}

fn class_of(h: HWND) -> String {
    let mut buf = [0u16; 256];
    // SAFETY: a valid out buffer; a stale handle gives 0 characters.
    let n = unsafe { GetClassNameW(h, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// The executable of a process.
pub fn program_of(pid: u32) -> Option<std::path::PathBuf> {
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    // SAFETY: valid out pointers; the process handle is closed once.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let named = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(process);
        named.ok()?;
    }
    Some(String::from_utf16_lossy(&buf[..len as usize]).into())
}

/// The executable name without its extension; `manox` for this program under any name.
fn app_of(h: HWND) -> String {
    let mut pid = 0;
    // SAFETY: a valid out pointer.
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    let Some(path) = program_of(pid) else {
        return String::new();
    };
    if std::env::current_exe().is_ok_and(|own| own == path) {
        return "manox".into();
    }
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The names under "All apps" in the Start menu.
fn installed_apps() -> windows::core::Result<Vec<String>> {
    let mut names = Vec::new();
    // SAFETY: COM calls on the thread that initialised it; each name is freed once after its copy.
    unsafe {
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        let items: IEnumShellItems = folder.BindToHandler(None::<&IBindCtx>, &BHID_EnumItems)?;
        loop {
            let mut next = [None];
            items.Next(&mut next, None)?;
            let [Some(item)] = next else {
                return Ok(names);
            };
            let name = item.GetDisplayName(SIGDN_NORMALDISPLAY)?;
            names.push(name.to_string().unwrap_or_default());
            CoTaskMemFree(Some(name.0.cast()));
        }
    }
}

/// `None` for what a user would not call a window.
fn describe(h: HWND) -> Option<Window> {
    let mut title = [0u16; 512];
    // SAFETY: read-only queries with valid out pointers; a stale handle fails harmlessly.
    let (title, minimized) = unsafe {
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4);
        let style = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        let tool = style & WS_EX_TOOLWINDOW.0 != 0 && style & WS_EX_APPWINDOW.0 == 0;
        if !IsWindowVisible(h).as_bool() || cloaked != 0 || tool {
            return None;
        }
        let n = GetWindowTextW(h, &mut title);
        (
            String::from_utf16_lossy(&title[..n.max(0) as usize]),
            IsIconic(h).as_bool(),
        )
    };
    let class = class_of(h);
    if title.is_empty() || HIDDEN_CLASSES.contains(&class.as_str()) {
        return None;
    }
    // An app that cannot be named cannot be checked either.
    let app = Some(app_of(h)).filter(|a| !a.is_empty())?;
    Some(Window {
        id: h.0 as isize,
        app,
        title,
        minimized,
        // SAFETY: a query without arguments.
        front: unsafe { GetForegroundWindow() } == h,
        browser: class.starts_with("Chrome_WidgetWin") || class == "MozillaWindowClass",
    })
}

unsafe extern "system" fn collect(h: HWND, out: LPARAM) -> BOOL {
    // SAFETY: `out` is the vector passed to EnumWindows below, alive for the call.
    unsafe { (*(out.0 as *mut Vec<HWND>)).push(h) };
    BOOL(1)
}

fn role(kind: UIA_CONTROLTYPE_ID) -> &'static str {
    #[allow(non_upper_case_globals)]
    match kind {
        UIA_ButtonControlTypeId | UIA_SplitButtonControlTypeId => "button",
        UIA_EditControlTypeId => "field",
        UIA_DocumentControlTypeId => "document",
        UIA_HyperlinkControlTypeId => "link",
        UIA_TabItemControlTypeId => "tab",
        UIA_MenuItemControlTypeId => "menuitem",
        UIA_DataItemControlTypeId => "cell",
        UIA_ListItemControlTypeId | UIA_TreeItemControlTypeId => "row",
        UIA_CheckBoxControlTypeId => "checkbox",
        UIA_RadioButtonControlTypeId => "radio",
        UIA_ComboBoxControlTypeId => "combobox",
        UIA_SliderControlTypeId | UIA_SpinnerControlTypeId => "slider",
        UIA_TextControlTypeId => "text",
        UIA_WindowControlTypeId => "window",
        _ => "group",
    }
}

/// Stands for the text of a field that cannot be read. It counts as an address, so that a job with text
/// from the web asks.
const UNREADABLE: &str = "\\\\";

struct Found {
    element: IUIAutomationElement,
    window: isize,
    name: String,
    /// It was inside a dialog when the worker saw it.
    dialog: bool,
}

pub struct WinDesktop {
    uia: IUIAutomation,
    cache: IUIAutomationCacheRequest,
    /// Controls of the last read, by the number the worker sees.
    found: HashMap<u32, Found>,
    last: u32,
}

struct Around {
    dialog: bool,
    terminal: bool,
    /// Address of the outermost document: a page cannot choose what that one says.
    page: Option<String>,
    /// Where the link leads that the control is or lies in.
    link: Option<String>,
    /// The outermost dialog.
    root: Option<IUIAutomationElement>,
    /// Addresses of the documents inside it, from the control outwards.
    frames: Vec<String>,
}

/// What the walk carries down the tree.
#[derive(Clone, Copy)]
struct Above {
    window: isize,
    depth: usize,
    dialog: bool,
}

fn flag(e: &IUIAutomationElement, id: UIA_PROPERTY_ID) -> bool {
    // SAFETY: a cached read on an element of this thread's client.
    unsafe { e.GetCachedPropertyValue(id) }
        .ok()
        .and_then(|v| bool::try_from(&v).ok())
        .unwrap_or(false)
}

fn pattern<T: Interface>(e: &IUIAutomationElement, id: UIA_PATTERN_ID) -> Option<T> {
    // SAFETY: a query on a live element; a failure means "not supported".
    unsafe { e.GetCurrentPatternAs::<T>(id) }.ok()
}

/// The text of a field. Never called for a password field.
fn text_of(e: &IUIAutomationElement) -> Option<String> {
    // SAFETY: read-only pattern calls on a live element.
    unsafe {
        if let Some(p) = pattern::<IUIAutomationValuePattern>(e, UIA_ValuePatternId) {
            return p.CurrentValue().ok().map(|v| v.to_string());
        }
        let p = pattern::<IUIAutomationTextPattern>(e, UIA_TextPatternId)?;
        let range = p.DocumentRange().ok()?;
        range
            .GetText(VALUE_MAX as i32 + 1)
            .ok()
            .map(|t| t.to_string())
    }
}

fn is_edit(h: HWND) -> bool {
    let class = class_of(h).to_lowercase();
    !h.0.is_null() && (class == "edit" || class.starts_with("richedit"))
}

fn multiline(e: &IUIAutomationElement) -> bool {
    // SAFETY: reads on a live element and on its own window.
    unsafe {
        let native = e.CurrentNativeWindowHandle().unwrap_or_default();
        is_edit(native) && GetWindowLongPtrW(native, GWL_STYLE) as u32 & ES_MULTILINE as u32 != 0
            // How browsers tell a text area from a field of one line.
            || e.CurrentAriaProperties()
                .is_ok_and(|p| p.to_string().contains("multiline=true"))
    }
}

impl WinDesktop {
    pub fn new() -> Result<Self, String> {
        // SAFETY: process-wide settings and COM on the one thread that uses this struct.
        unsafe {
            // Fails when a manifest already set it: fine either way.
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            CoInitializeEx(None, COINIT_MULTITHREADED)
                .ok()
                .map_err(err("COM"))?;
            let uia: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)
                .map_err(err("UI Automation"))?;
            if let Ok(limits) = uia.cast::<IUIAutomation2>() {
                let _ = limits.SetConnectionTimeout(CALL_TIMEOUT_MS);
                let _ = limits.SetTransactionTimeout(CALL_TIMEOUT_MS);
            }
            let cache = uia.CreateCacheRequest().map_err(err("cache"))?;
            for id in [
                UIA_ControlTypePropertyId,
                UIA_NamePropertyId,
                UIA_IsEnabledPropertyId,
                UIA_IsPasswordPropertyId,
                UIA_IsOffscreenPropertyId,
                UIA_ClassNamePropertyId,
                UIA_IsInvokePatternAvailablePropertyId,
                UIA_IsDialogPropertyId,
                UIA_WindowIsModalPropertyId,
            ] {
                cache.AddProperty(id).map_err(err("cache"))?;
            }
            cache
                .SetTreeScope(TreeScope_Subtree)
                .map_err(err("cache"))?;
            let view = uia.ControlViewCondition().map_err(err("cache"))?;
            cache.SetTreeFilter(&view).map_err(err("cache"))?;
            Ok(Self {
                uia,
                cache,
                found: HashMap::new(),
                last: 0,
            })
        }
    }

    fn walk(
        &mut self,
        e: &IUIAutomationElement,
        above: Above,
        seen: &mut usize,
        out: &mut Vec<Control>,
    ) {
        *seen += 1;
        // SAFETY: cached reads on an element of this thread's client.
        let (kind, name, class, offscreen, password) = unsafe {
            (
                e.CachedControlType().unwrap_or_default(),
                e.CachedName().map(|s| s.to_string()).unwrap_or_default(),
                e.CachedClassName()
                    .map(|s| s.to_string())
                    .unwrap_or_default(),
                e.CachedIsOffscreen().is_ok_and(|b| b.as_bool()),
                e.CachedIsPassword().map_or(true, |b| b.as_bool()), // unknown: a secret
            )
        };
        let dialog = above.dialog
            || flag(e, UIA_IsDialogPropertyId)
            || flag(e, UIA_WindowIsModalPropertyId)
            || class == "#32770";
        let role = role(kind);
        let name = name.trim();
        let acts = match role {
            "text" | "window" => false,
            "group" => !name.is_empty() && flag(e, UIA_IsInvokePatternAvailablePropertyId),
            _ => true,
        };
        if above.depth > 0 && !offscreen && (acts || role == "text" && !name.is_empty()) {
            let number = acts.then(|| {
                self.last += 1;
                self.found.insert(
                    self.last,
                    Found {
                        element: e.clone(),
                        window: above.window,
                        name: name.into(),
                        dialog,
                    },
                );
                self.last
            });
            let field = matches!(role, "field" | "combobox" | "document");
            out.push(Control {
                number,
                role,
                name: name.into(),
                value: (field && !password).then(|| text_of(e)).flatten(),
                password,
                // SAFETY: as above.
                enabled: unsafe { e.CachedIsEnabled() }.is_ok_and(|b| b.as_bool()),
                dialog,
            });
        }
        // Nothing under a password field is read. Children of an element out of view can be in view.
        if password || above.depth >= DEPTH_MAX {
            return;
        }
        // SAFETY: as above; the list holds cached children.
        let Ok(children) = (unsafe { e.GetCachedChildren() }) else {
            return;
        };
        let count = unsafe { children.Length() }.unwrap_or(0);
        for i in 0..count {
            if *seen >= NODES_MAX {
                return;
            }
            if let Ok(child) = unsafe { children.GetElement(i) } {
                let below = Above {
                    depth: above.depth + 1,
                    dialog,
                    ..above
                };
                self.walk(&child, below, seen, out);
            }
        }
    }

    /// What is around a control now.
    fn around(&self, found: &Found) -> windows::core::Result<Around> {
        let mut around = Around {
            dialog: found.dialog,
            terminal: false,
            page: None,
            link: None,
            root: None,
            frames: Vec::new(),
        };
        let mut e = found.element.clone();
        // SAFETY: reads on live elements of this thread's client, from the control up to its window.
        unsafe {
            let walker = self.uia.ControlViewWalker()?;
            loop {
                let is = |id| {
                    let value = e.GetCurrentPropertyValue(id);
                    value.is_ok_and(|v| bool::try_from(&v).unwrap_or(false))
                };
                let class = e.CurrentClassName()?.to_string().to_lowercase();
                if is(UIA_IsDialogPropertyId)
                    || is(UIA_WindowIsModalPropertyId)
                    || class == "#32770"
                {
                    around.dialog = true;
                    around.root = Some(e.clone());
                }
                // `xterm` draws the terminal of VS Code and most others in web apps.
                around.terminal |= ["xterm", "terminal", "termcontrol", "console"]
                    .iter()
                    .any(|t| class.contains(t));
                let kind = e.CurrentControlType()?;
                // Only the value: the text of a page is its own choice.
                let address = || {
                    let value = pattern::<IUIAutomationValuePattern>(&e, UIA_ValuePatternId)
                        .and_then(|p| p.CurrentValue().ok());
                    Some(value.unwrap_or_default().to_string())
                };
                // A press on something inside a link opens the link.
                if kind == UIA_HyperlinkControlTypeId
                    && around.link.is_none()
                    && around.page.is_none()
                {
                    around.link = address();
                }
                if kind == UIA_DocumentControlTypeId {
                    let outer = address();
                    let inner = std::mem::replace(&mut around.page, outer);
                    around.frames.extend(inner);
                }
                if e.CurrentNativeWindowHandle()? == hwnd(found.window) {
                    return Ok(around);
                }
                // Fails above the desktop: then the control has left its window.
                e = walker.GetParentElement(&e)?;
            }
        }
    }

    fn get(&self, number: u32) -> Result<&Found, String> {
        self.found
            .get(&number)
            .ok_or_else(|| "unknown number: look at the window again".into())
    }

    /// Names and texts of the fields in a dialog, without passwords.
    fn fields(
        &self,
        dialog: &IUIAutomationElement,
    ) -> windows::core::Result<Vec<(String, String)>> {
        // SAFETY: a search below a live element and reads on what it finds.
        unsafe {
            let kind = |id: UIA_CONTROLTYPE_ID| {
                self.uia
                    .CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(id.0))
            };
            let any = self.uia.CreateOrCondition(
                &kind(UIA_EditControlTypeId)?,
                &kind(UIA_ComboBoxControlTypeId)?,
            )?;
            let found = dialog.FindAll(TreeScope_Subtree, &any)?;
            (0..found.Length()?)
                .map(|i| found.GetElement(i))
                .filter(|e| {
                    let secret = |e: &IUIAutomationElement| e.CurrentIsPassword();
                    // Unknown: a secret.
                    e.as_ref()
                        .map_or(true, |e| secret(e).is_ok_and(|b| !b.as_bool()))
                })
                .map(|e| {
                    let e = e?;
                    // A list can be without a text of its own, a field cannot.
                    let field = e.CurrentControlType()? == UIA_EditControlTypeId;
                    let text = text_of(&e).unwrap_or(if field { UNREADABLE } else { "" }.into());
                    Ok((e.CurrentName()?.to_string(), text))
                })
                .collect()
        }
    }

    /// Explorer's own names for the types of the files an action is about: first the file itself, then
    /// what else is selected in the window. An empty one is unknown.
    fn file_types(&self, found: &Found, kind: UIA_CONTROLTYPE_ID) -> Vec<String> {
        // The tree at the side holds folders only.
        if kind == UIA_TreeItemControlTypeId {
            return vec![FOLDER.into()];
        }
        let type_of = |e: &IUIAutomationElement| {
            // SAFETY: a read on a live element.
            unsafe { e.CurrentItemType() }.map_or(String::new(), |t| t.to_string())
        };
        let mut types = Vec::new();
        if matches!(role(kind), "row" | "cell") {
            types.push(type_of(&found.element));
        }
        // SAFETY: a search below the window of this thread's client; errors mean "unknown".
        let selected = unsafe {
            self.uia
                .CreatePropertyCondition(
                    UIA_SelectionItemIsSelectedPropertyId,
                    &VARIANT::from(true),
                )
                .and_then(|c| {
                    let window = self.uia.ElementFromHandle(hwnd(found.window))?;
                    window.FindAll(TreeScope_Descendants, &c)
                })
        };
        let Ok(selected) = selected else {
            types.push(String::new());
            return types;
        };
        // SAFETY: reads on the found elements.
        let others = unsafe {
            (0..selected.Length().unwrap_or(0))
                .filter_map(|i| selected.GetElement(i).ok())
                .filter(|e| {
                    e.CurrentControlType().is_ok_and(|k| {
                        k == UIA_ListItemControlTypeId || k == UIA_DataItemControlTypeId
                    })
                })
                .filter(|e| {
                    let same = self.uia.CompareElements(&found.element, e);
                    !same.is_ok_and(|same| same.as_bool())
                })
                .map(|e| type_of(&e))
        };
        types.extend(others);
        types
    }

    fn scroll_now(&self, number: u32, down: bool) -> Result<(), String> {
        let mut e = self.get(number)?.element.clone();
        let amount = if down {
            ScrollAmount_LargeIncrement
        } else {
            ScrollAmount_LargeDecrement
        };
        // SAFETY: walks up from a live element; pattern calls on live elements.
        unsafe {
            let walker = self.uia.ControlViewWalker().map_err(err("scroll"))?;
            for _ in 0..DEPTH_MAX {
                if let Some(p) = pattern::<IUIAutomationScrollPattern>(&e, UIA_ScrollPatternId)
                    && p.CurrentVerticallyScrollable().is_ok_and(|b| b.as_bool())
                {
                    return p
                        .Scroll(ScrollAmount_NoAmount, amount)
                        .map_err(err("scroll failed"));
                }
                match walker.GetParentElement(&e) {
                    Ok(parent) => e = parent,
                    Err(_) => break,
                }
            }
        }
        Err("nothing to scroll here".into())
    }

    fn press_now(&self, number: u32) -> Result<(), String> {
        let e = &self.get(number)?.element;
        // One way is chosen, and a failure is not tried again another way: it could press twice.
        // SAFETY: pattern calls on a live element.
        let done = unsafe {
            if let Some(p) = pattern::<IUIAutomationInvokePattern>(e, UIA_InvokePatternId) {
                p.Invoke()
            } else if let Some(p) = pattern::<IUIAutomationTogglePattern>(e, UIA_TogglePatternId) {
                p.Toggle()
            } else if let Some(p) =
                pattern::<IUIAutomationSelectionItemPattern>(e, UIA_SelectionItemPatternId)
            {
                p.Select()
            } else if let Some(p) =
                pattern::<IUIAutomationExpandCollapsePattern>(e, UIA_ExpandCollapsePatternId)
            {
                if p.CurrentExpandCollapseState() == Ok(ExpandCollapseState_Expanded) {
                    p.Collapse()
                } else {
                    p.Expand()
                }
            } else if let Some(p) =
                pattern::<IUIAutomationLegacyIAccessiblePattern>(e, UIA_LegacyIAccessiblePatternId)
                    .filter(|p| p.CurrentDefaultAction().is_ok_and(|a| !a.is_empty()))
            {
                p.DoDefaultAction()
            } else {
                return Err("this control cannot be pressed".into());
            }
        };
        match done {
            Err(e) if e.code().0 != UIA_TIMED_OUT => Err(err("press failed")(e)),
            _ => Ok(()),
        }
    }

    fn write_now(&self, number: u32, text: &str, replace: bool) -> Result<(), String> {
        let e = self.get(number)?.element.clone();
        // SAFETY: calls on a live element and on its own window with a NUL-terminated string.
        unsafe {
            let native = e.CurrentNativeWindowHandle().unwrap_or_default();
            // The edit's own message keeps its undo history and tells the app about the change.
            if is_edit(native) {
                if GetWindowLongPtrW(native, GWL_STYLE) as u32 & ES_READONLY as u32 != 0 {
                    return Err("the field is read-only".into());
                }
                let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
                // The worker reads the text back with its next look, so a result is not needed here.
                let send = |msg, w: usize, l: isize| {
                    SendMessageTimeoutW(
                        native,
                        msg,
                        WPARAM(w),
                        LPARAM(l),
                        SMTO_ABORTIFHUNG,
                        CALL_TIMEOUT_MS,
                        None,
                    )
                };
                const EM_SETSEL: u32 = 0xB1;
                const EM_REPLACESEL: u32 = 0xC2;
                if replace {
                    send(EM_SETSEL, 0, -1);
                } else {
                    send(EM_SETSEL, i32::MAX as usize, i32::MAX as isize);
                }
                send(EM_REPLACESEL, 1, wide.as_ptr() as isize);
                return Ok(());
            }
            let p = pattern::<IUIAutomationValuePattern>(&e, UIA_ValuePatternId)
                .ok_or("this control takes no text")?;
            if p.CurrentIsReadOnly().map_or(true, |b| b.as_bool()) {
                return Err("the field is read-only".into());
            }
            let whole = if replace {
                text.into()
            } else {
                let old = p.CurrentValue().map_err(err("the field cannot be read"))?;
                format!("{old}{text}")
            };
            p.SetValue(&BSTR::from(whole.as_str()))
                .map_err(err("typing failed"))
        }
    }

    fn key_now(&self, number: u32, key: Key) -> Result<(), String> {
        let found = self.get(number)?;
        let vk = match key {
            Key::Enter => VK_RETURN,
            Key::Escape => VK_ESCAPE,
            Key::Tab => VK_TAB,
            Key::Backspace => VK_BACK,
            Key::Delete => VK_DELETE,
            Key::Up => VK_UP,
            Key::Down => VK_DOWN,
            Key::Left => VK_LEFT,
            Key::Right => VK_RIGHT,
            Key::Home => VK_HOME,
            Key::End => VK_END,
            Key::PageUp => VK_PRIOR,
            Key::PageDown => VK_NEXT,
        };
        // SAFETY: plain calls; the messages go only to the control's own window.
        unsafe {
            let native = found
                .element
                .CurrentNativeWindowHandle()
                .unwrap_or_default();
            let to = if native.0.is_null() {
                // A control without a window: its app must send the key to it.
                found
                    .element
                    .SetFocus()
                    .map_err(err("the control takes no keys"))?;
                std::thread::sleep(Duration::from_millis(50));
                // A page can pass the focus on, and the key would work on another control.
                let there = self
                    .uia
                    .GetFocusedElement()
                    .and_then(|e| self.uia.CompareElements(&found.element, &e))
                    .is_ok_and(|same| same.as_bool());
                if !there {
                    return Err("the control did not keep the focus; no key was sent".into());
                }
                hwnd(found.window)
            } else {
                native
            };
            let extended = !matches!(key, Key::Enter | Key::Escape | Key::Tab | Key::Backspace);
            let scan = MapVirtualKeyW(vk.0 as u32, MAPVK_VK_TO_VSC) << 16;
            let down = 1 | scan | u32::from(extended) << 24;
            let up = down | 3 << 30;
            for (msg, l) in [(WM_KEYDOWN, down), (WM_KEYUP, up)] {
                PostMessageW(
                    Some(to),
                    msg,
                    WPARAM(vk.0 as usize),
                    LPARAM(l as i32 as isize),
                )
                .map_err(err("the key was not sent"))?;
            }
        }
        Ok(())
    }
}

fn pid_of(h: HWND) -> u32 {
    let mut pid = 0;
    // SAFETY: a valid out pointer; a stale handle leaves 0.
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    pid
}

/// Runs an action on a control of `window`. Some apps come to the front then, and what the user is
/// typing would land there: the window that was in front gets its place back.
fn quietly(window: isize, action: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
    // SAFETY: plain window calls; the threads are detached again right after.
    unsafe {
        let before = GetForegroundWindow();
        let result = action();
        std::thread::sleep(Duration::from_millis(50));
        let now = GetForegroundWindow();
        if !before.0.is_null() && now != before && pid_of(now) == pid_of(hwnd(window)) {
            // Only a thread that shares its input with the front window may move it.
            let (me, front) = (GetCurrentThreadId(), GetWindowThreadProcessId(now, None));
            let shared = AttachThreadInput(me, front, true).as_bool();
            let _ = SetForegroundWindow(before);
            if shared {
                let _ = AttachThreadInput(me, front, false);
            }
        }
        result
    }
}

/// A minimized window has no controls in view and no picture.
fn show(h: HWND) {
    // SAFETY: plain calls on a window handle; a stale one does nothing.
    unsafe {
        if IsIconic(h).as_bool() {
            let _ = ShowWindowAsync(h, SW_SHOWNOACTIVATE);
            std::thread::sleep(Duration::from_millis(400));
        }
    }
}

impl Desktop for WinDesktop {
    fn windows(&mut self) -> Vec<Window> {
        let mut all: Vec<HWND> = Vec::new();
        // SAFETY: the callback only pushes into `all`, which outlives the call.
        let _ = unsafe { EnumWindows(Some(collect), LPARAM(&raw mut all as isize)) };
        all.into_iter().filter_map(describe).collect()
    }

    fn look(&mut self, id: isize) -> Result<Vec<Control>, String> {
        let h = hwnd(id);
        show(h);
        let mut out = Vec::new();
        // A browser builds its page tree only once somebody asks for it.
        for attempt in 0..3 {
            self.found.clear();
            out.clear();
            // SAFETY: a stale handle gives an error.
            let root = unsafe { self.uia.ElementFromHandleBuildCache(h, &self.cache) }
                .map_err(err("the window cannot be read"))?;
            let above = Above {
                window: id,
                depth: 0,
                dialog: false,
            };
            self.walk(&root, above, &mut 0, &mut out);
            let browser = class_of(h).starts_with("Chrome_WidgetWin");
            if !browser || out.len() > 40 || attempt == 2 {
                break;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        Ok(out)
    }

    fn target(&mut self, number: u32) -> Result<Target, String> {
        let found = self.get(number)?;
        let gone = "the control is gone or has changed: look at the window again";
        // SAFETY: reads on an element of this thread's client; a dead element gives errors.
        let (name, password, kind) = unsafe {
            (
                found.element.CurrentName().map_err(|_| gone)?.to_string(),
                found.element.CurrentIsPassword().map_err(|_| gone)?,
                found.element.CurrentControlType().map_err(|_| gone)?,
            )
        };
        if name.trim() != found.name {
            return Err(gone.into());
        }
        let window = describe(hwnd(found.window)).ok_or(gone)?;
        let around = self.around(found).map_err(|_| gone)?;
        let role = role(kind);
        let field = matches!(role, "field" | "combobox" | "document");
        let file_types = if window.app.eq_ignore_ascii_case("explorer") {
            self.file_types(found, kind)
        } else {
            Vec::new()
        };
        let fields = match &around.root {
            Some(root) if around.page.is_none() => self
                .fields(root)
                .unwrap_or_else(|_| vec![(String::new(), UNREADABLE.into())]),
            _ => Vec::new(),
        };
        Ok(Target {
            fields,
            browser: window.browser,
            window,
            file_types,
            role,
            name: found.name.clone(),
            dialog: around.dialog,
            password: password.as_bool(),
            multiline: role == "document" || multiline(&found.element),
            terminal: around.terminal,
            text: (field && !password.as_bool())
                .then(|| text_of(&found.element))
                .flatten()
                .unwrap_or_default(),
            toggle: pattern::<IUIAutomationTogglePattern>(&found.element, UIA_TogglePatternId)
                .is_some(),
            page: around.page,
            link: around.link,
            frames: around.frames,
        })
    }

    fn press(&mut self, number: u32) -> Result<(), String> {
        quietly(self.get(number)?.window, || self.press_now(number))
    }

    fn write(&mut self, number: u32, text: &str, replace: bool) -> Result<(), String> {
        let window = self.get(number)?.window;
        quietly(window, || self.write_now(number, text, replace))
    }

    fn key(&mut self, number: u32, key: Key) -> Result<(), String> {
        quietly(self.get(number)?.window, || self.key_now(number, key))
    }

    fn scroll(&mut self, number: u32, down: bool) -> Result<(), String> {
        quietly(self.get(number)?.window, || self.scroll_now(number, down))
    }

    fn picture(&mut self, id: isize) -> Result<Vec<u8>, String> {
        let h = hwnd(id);
        show(h);
        let (width, height, pixels) = pixels(h)?;
        jpeg(width, height, &pixels)
    }
}

/// The window alone as rows of BGRA, at most `PICTURE_MAX` on the long edge.
fn pixels(h: HWND) -> Result<(i32, i32, Vec<u8>), String> {
    let fail = "no picture of this window";
    // SAFETY: every GDI object made here is released below, on every path after its creation.
    unsafe {
        let mut r = RECT::default();
        GetWindowRect(h, &mut r).map_err(err(fail))?;
        let (w, hgt) = (r.right - r.left, r.bottom - r.top);
        if w <= 0 || hgt <= 0 || IsHungAppWindow(h).as_bool() {
            return Err(fail.into());
        }
        let long = w.max(hgt);
        let fit = |v: i32| {
            if long > PICTURE_MAX {
                v * PICTURE_MAX / long
            } else {
                v
            }
            .max(1)
        };
        let (tw, th) = (fit(w), fit(hgt));
        let screen = GetDC(None);
        let (full, small) = (
            CreateCompatibleDC(Some(screen)),
            CreateCompatibleDC(Some(screen)),
        );
        let (a, b) = (
            CreateCompatibleBitmap(screen, w, hgt),
            CreateCompatibleBitmap(screen, tw, th),
        );
        let (old_a, old_b) = (SelectObject(full, a.into()), SelectObject(small, b.into()));
        let drawn = PrintWindow(h, full, RENDER_FULL).as_bool();
        SetStretchBltMode(small, HALFTONE);
        let scaled = StretchBlt(small, 0, 0, tw, th, Some(full), 0, 0, w, hgt, SRCCOPY).as_bool();
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: tw,
                biHeight: -th, // top row first
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        SelectObject(small, old_b); // GetDIBits wants the bitmap free
        let mut out = vec![0u8; (tw * th * 4) as usize];
        let rows = GetDIBits(
            small,
            b,
            0,
            th as u32,
            Some(out.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        );
        SelectObject(full, old_a);
        let _ = DeleteObject(a.into());
        let _ = DeleteObject(b.into());
        let _ = DeleteDC(full);
        let _ = DeleteDC(small);
        ReleaseDC(None, screen);
        if drawn && scaled && rows == th {
            Ok((tw, th, out))
        } else {
            Err(fail.into())
        }
    }
}

/// The encoder is part of Windows, so none ships with Manox.
fn jpeg(width: i32, height: i32, bgra: &[u8]) -> Result<Vec<u8>, String> {
    let (w, h) = (width as usize, height as usize);
    let stride = (w * 3).next_multiple_of(4);
    let mut rows = vec![0u8; stride * h];
    for (from, to) in bgra.chunks_exact(w * 4).zip(rows.chunks_exact_mut(stride)) {
        for (p, q) in from
            .as_chunks::<4>()
            .0
            .iter()
            .zip(to.as_chunks_mut::<3>().0)
        {
            q.copy_from_slice(&p[..3]);
        }
    }
    let fail = err("picture");
    // SAFETY: every pointer is valid for its call; COM objects are released when they drop.
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
                .map_err(&fail)?;
        let stream = CreateStreamOnHGlobal(HGLOBAL::default(), true).map_err(&fail)?;
        let encoder = factory
            .CreateEncoder(&GUID_ContainerFormatJpeg, std::ptr::null())
            .map_err(&fail)?;
        encoder
            .Initialize(&stream, WICBitmapEncoderNoCache)
            .map_err(&fail)?;
        let mut frame: Option<IWICBitmapFrameEncode> = None;
        let mut options: Option<IPropertyBag2> = None;
        encoder
            .CreateNewFrame(&mut frame, &mut options)
            .map_err(&fail)?;
        let frame = frame.ok_or("picture: no frame")?;
        if let Some(options) = &options {
            let name = PROPBAG2 {
                pstrName: PWSTR(PCWSTR(w!("ImageQuality").as_ptr()).as_ptr() as *mut u16),
                ..Default::default()
            };
            let value = VARIANT {
                Anonymous: VARIANT_0 {
                    Anonymous: ManuallyDrop::new(VARIANT_0_0 {
                        vt: VT_R4,
                        Anonymous: VARIANT_0_0_0 { fltVal: 0.7 },
                        ..Default::default()
                    }),
                },
            };
            options.Write(1, &name, &value).map_err(&fail)?;
        }
        frame.Initialize(options.as_ref()).map_err(&fail)?;
        frame.SetSize(w as u32, h as u32).map_err(&fail)?;
        let mut format: GUID = GUID_WICPixelFormat24bppBGR;
        frame.SetPixelFormat(&mut format).map_err(&fail)?;
        if format != GUID_WICPixelFormat24bppBGR {
            return Err("picture: wrong pixel format".into());
        }
        frame
            .WritePixels(h as u32, stride as u32, &rows)
            .map_err(&fail)?;
        frame.Commit().map_err(&fail)?;
        encoder.Commit().map_err(&fail)?;
        let mut stat = STATSTG::default();
        stream.Stat(&mut stat, STATFLAG_NONAME).map_err(&fail)?;
        stream.Seek(0, STREAM_SEEK_SET, None).map_err(&fail)?;
        let mut out = vec![0u8; stat.cbSize as usize];
        let mut read = 0;
        stream
            .Read(out.as_mut_ptr().cast(), out.len() as u32, Some(&mut read))
            .ok()
            .map_err(&fail)?;
        out.truncate(read as usize);
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hands_read_the_installed_apps() {
        let _desktop = WinDesktop::new().unwrap(); // starts COM
        let start = std::time::Instant::now();
        let apps = installed_apps().unwrap();
        println!("{} apps in {:?}", apps.len(), start.elapsed());
        assert!(!apps.is_empty());
    }
}
