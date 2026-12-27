//! The hands: the worker's only MCP server (`--mcp-hands`, stdio). It runs inside the job's process
//! tree, so cancelling a job stops it at once. It works in the background: no pointer, no focus.
//!
//! This code, not the model, decides which actions need the user's permission, from the live name
//! of the control. It asks the core (`workers/ask.rs`); no answer means no. The question before an
//! address is opened comes from the core itself, with the rule from here.

use std::collections::HashSet;
use std::io::{BufRead, Write};

use base64::Engine;
use serde_json::{Value, json};

use crate::workers::ask::{self, Reply};
use crate::{i18n, launcher, platform};

/// Longest field value shown to the worker, in characters.
pub const VALUE_MAX: usize = 2000;
const NAME_MAX: usize = 160;
/// Controls in one answer.
const LINES_MAX: usize = 400;

/// Windows the worker neither sees nor touches, next to consoles and `launcher`'s refused programs.
const HIDDEN_APPS: &[&str] = &[
    "1password",
    "bitwarden",
    "consent",
    "credentialuibroker",
    "dashlane",
    "keepass",
    "keepassxc",
    "lastpass",
    "manox",
    "manox-cli",
    "protonpass",
    "windowsterminal",
];
/// Windows settings; store apps share the name of their frame.
const SETTINGS_APPS: &[&str] = &["applicationframehost", "control", "systemsettings"];
/// Pages of the web and of apps built on a browser. All others belong to the browser itself.
const PAGE_SCHEMES: &[&str] = &["http", "https", "app", "vscode-file"];
/// Extensions of files that run code when they are opened.
const PROGRAMS: &[&str] = &[
    "app",
    "appinstaller",
    "application",
    "appref-ms",
    "appx",
    "appxbundle",
    "bat",
    "chm",
    "cmd",
    "command",
    "cpl",
    "dmg",
    "docm",
    "exe",
    "gadget",
    "hlp",
    "hta",
    "img",
    "inf",
    "iso",
    "jar",
    "jnlp",
    "js",
    "jse",
    "library-ms",
    "lnk",
    "mpkg",
    "msc",
    "msi",
    "msix",
    "msixbundle",
    "msp",
    "mst",
    "msu",
    "pif",
    "pkg",
    "pptm",
    "ps1",
    "ps1xml",
    "psm1",
    "py",
    "pyw",
    "rdp",
    "reg",
    "scpt",
    "scr",
    "sct",
    "search-ms",
    "settingcontent-ms",
    "url",
    "vbe",
    "vbs",
    "vhd",
    "vhdx",
    "website",
    "workflow",
    "wsc",
    "wsf",
    "wsh",
    "xlam",
    "xll",
    "xlsm",
];
/// Replacing more text than this asks: it can be somebody's draft.
const REPLACE_MAX: usize = 200;
/// The desktop shell: a press there can start any program.
const SHELL_APPS: &[&str] = &[
    "explorer",
    "searchapp",
    "searchhost",
    "shellexperiencehost",
    "startmenuexperiencehost",
];

#[cfg_attr(not(windows), allow(dead_code))] // made by the desktop backends only
#[derive(Debug, Clone)]
pub struct Window {
    pub id: isize,
    /// Executable name without its extension.
    pub app: String,
    pub title: String,
    pub minimized: bool,
}

#[cfg_attr(not(windows), allow(dead_code))] // made by the desktop backends only
pub struct Control {
    /// `None`: text only, nothing to act on.
    pub number: Option<u32>,
    pub role: &'static str,
    pub name: String,
    pub value: Option<String>,
    pub password: bool,
    pub enabled: bool,
    /// Inside a dialog.
    pub dialog: bool,
}

/// A control as it is now, right before an action.
#[cfg_attr(not(windows), allow(dead_code))] // made by the desktop backends only
#[derive(Clone)]
pub struct Target {
    pub window: Window,
    pub role: &'static str,
    pub name: String,
    pub dialog: bool,
    pub password: bool,
    /// What a field holds.
    pub text: String,
    /// Takes several lines. Elsewhere a line break can act like Enter.
    pub multiline: bool,
    /// A command line inside another app, such as a code editor.
    pub terminal: bool,
    /// It switches something on or off.
    pub toggle: bool,
    /// In a window of a browser, or of an app built on one.
    pub browser: bool,
    /// The address of the page around the control, empty if the page does not tell it.
    pub page: Option<String>,
    /// The same for the documents inside that one, from the control outwards.
    pub frames: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Enter,
    Escape,
    Tab,
    Backspace,
    Delete,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
}

/// By the names the worker uses. No space key: it presses buttons without a check of their names.
const KEYS: &[(&str, Key)] = &[
    ("enter", Key::Enter),
    ("escape", Key::Escape),
    ("tab", Key::Tab),
    ("backspace", Key::Backspace),
    ("delete", Key::Delete),
    ("up", Key::Up),
    ("down", Key::Down),
    ("left", Key::Left),
    ("right", Key::Right),
    ("home", Key::Home),
    ("end", Key::End),
    ("pageup", Key::PageUp),
    ("pagedown", Key::PageDown),
];

/// One desktop. Numbers name the controls of the last `look`; older ones are unknown.
pub trait Desktop {
    fn windows(&mut self) -> Vec<Window>;
    fn look(&mut self, window: isize) -> Result<Vec<Control>, String>;
    /// Fails if the control is gone or has another name than the worker saw.
    fn target(&mut self, number: u32) -> Result<Target, String>;
    fn press(&mut self, number: u32) -> Result<(), String>;
    fn write(&mut self, number: u32, text: &str, replace: bool) -> Result<(), String>;
    fn key(&mut self, number: u32, key: Key) -> Result<(), String>;
    fn scroll(&mut self, number: u32, down: bool) -> Result<(), String>;
    /// One window as a JPEG.
    fn picture(&mut self, window: isize) -> Result<Vec<u8>, String>;
}

enum Action<'a> {
    Press,
    Write { replace: bool, text: &'a str },
    Key(Key),
}

fn hidden(app: &str) -> bool {
    let app = app.to_lowercase();
    HIDDEN_APPS.contains(&app.as_str()) || launcher::refused(&app)
}

/// Whether a word of `name` starts with one of `stems`. A stem that ends in `$` is a whole word.
fn mentions(name: &str, stems: &[&str]) -> bool {
    let name = name.to_lowercase();
    name.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .any(|word| {
            stems.iter().any(|s| match s.strip_suffix('$') {
                Some(whole) => word == whole,
                None => word.starts_with(s),
            })
        })
}

/// Whether `name` names a file that runs when it is opened. `com` also ends the names of sites, so it
/// counts only where the caller says so.
fn runs(name: &str, com: bool) -> bool {
    let program = |ext: &str| PROGRAMS.contains(&ext) || com && ext == "com";
    name.to_lowercase()
        .split(|c: char| !c.is_alphanumeric() && !".-".contains(c))
        .flat_map(|word| word.trim_matches('.').split('.').skip(1))
        .any(|ext| program(ext) || ext.split_once('-').is_some_and(|(ext, _)| program(ext)))
}

/// Scheme and host of an address. The host is empty in `file:///`.
fn address(url: &str) -> Option<(&str, &str)> {
    let (scheme, rest) = url.split_once("://")?;
    let plain = |c: char| c.is_ascii_alphanumeric() || "+-.".contains(c);
    let host = rest.find(['/', '?', '#', '\\']).unwrap_or(rest.len());
    (!scheme.is_empty() && scheme.chars().all(plain)).then(|| (scheme, &rest[..host]))
}

/// `scheme://host` of an address. `None` without a host: all local files would be one site.
fn site_of(url: &str) -> Option<&str> {
    let (scheme, host) = address(url)?;
    (!host.is_empty()).then(|| &url[..scheme.len() + 3 + host.len()])
}

/// The host of a web page, for a question.
fn web_host(url: &str) -> Option<String> {
    let (scheme, host) = address(url)?;
    (matches!(scheme, "http" | "https") && !host.is_empty()).then(|| host_end(host))
}

impl Target {
    /// Who gets what is typed here: the site of the page, and of every frame around the control that
    /// has another one, with spaces between. Empty: one of them has no usable address. `None`: no
    /// page.
    fn site(&self) -> Option<String> {
        let page = self.page.as_deref()?;
        let outer = site_of(page);
        let mut around = self.frames.iter().map(String::as_str).chain([page]);
        if !self.browser && around.all(|url| address(url).is_none()) {
            return None; // a document of an ordinary app
        }
        let mut sites = vec![outer.unwrap_or_default()];
        for frame in self.frames.iter().rev() {
            let site = site_of(frame).unwrap_or_default();
            if !sites.contains(&site) {
                sites.push(site);
            }
        }
        Some(if sites.contains(&"") {
            String::new()
        } else {
            sites.join(" ")
        })
    }

    /// The foreign frames a question names: the outermost one, because what is inside it can claim
    /// any address, and the one that gets the text, if its site is another. Also whether there are
    /// further sites.
    fn foreign_frames(&self) -> (Vec<&str>, bool) {
        let page = site_of(self.page.as_deref().unwrap_or_default());
        let foreign = |f: &&String| site_of(f).is_none() || site_of(f) != page;
        let foreign: Vec<&String> = self.frames.iter().rev().filter(foreign).collect();
        let Some(outer) = foreign.first() else {
            return (Vec::new(), false);
        };
        let mut named = vec![outer.as_str()];
        if site_of(&self.frames[0]) != site_of(outer) {
            named.push(&self.frames[0]);
        }
        let more = foreign
            .iter()
            .any(|f| named.iter().all(|n| site_of(n) != site_of(f)));
        (named, more)
    }

    /// Part of the browser itself: its address bar, downloads, suggestions and settings.
    fn in_browser_itself(&self) -> bool {
        let scheme = self.page.as_deref().and_then(|p| p.split_once("://"));
        self.browser && !scheme.is_some_and(|(s, _)| PAGE_SCHEMES.contains(&s))
    }

    /// Where the control is, for a question. A page chooses its own title, but not its address.
    fn place(&self) -> String {
        let page = self.page.as_deref().unwrap_or_default();
        let place = match web_host(page) {
            Some(host) => i18n::on_site(&host),
            None => i18n::in_window(
                &quoted(&self.window.title, 30),
                &quoted(&self.window.app, 20),
            ),
        };
        let (frames, more) = self.foreign_frames();
        if frames.is_empty() || self.site().is_none() {
            return place;
        }
        let hosts: Vec<_> = frames.into_iter().map(web_host).collect();
        place + &i18n::in_frames(&hosts, more)
    }

    /// Whether this is still what the user was asked about.
    fn same(&self, other: &Self) -> bool {
        let key = |t: &Self| (t.window.id, t.role, t.dialog, t.toggle, t.password);
        // `site` is empty as soon as one address has no site, so compare every address too.
        let around = |t: &Self| -> Vec<String> {
            let urls = t.frames.iter().chain(&t.page);
            urls.map(|u| site_of(u).unwrap_or(u).into()).collect()
        };
        key(self) == key(other)
            && self.name == other.name
            && self.text == other.text
            && self.site() == other.site()
            && (self.site().is_none() || around(self) == around(other))
    }
}

struct Question {
    text: String,
    /// A yes covers all further typing on this site.
    site: Option<String>,
}

/// The question for the user, or `None` when the action needs no permission. When in doubt it asks:
/// this list of words is not complete, and a page can name a button as it likes. `sites`: where the
/// user has already allowed typing.
fn question(t: &Target, action: &Action, sites: &HashSet<String>) -> Option<Question> {
    let app = t.window.app.to_lowercase();
    let shell = SHELL_APPS.contains(&app.as_str());
    let own = t.in_browser_itself();
    let place = t.place();
    let site = t.site();
    let settings = SETTINGS_APPS.contains(&app.as_str());
    let text = match action {
        Action::Press => {
            // Opening a list, choosing a tab and entering a field change nothing by themselves.
            let harmless = matches!(t.role, "tab" | "field" | "combobox" | "document");
            // The whole name: "Cancel subscription" is no way out.
            let name = t.name.trim().to_lowercase();
            let leaves = t.dialog && i18n::SAFE_IN_DIALOG.contains(&name.as_str());
            let moves = own && t.role == "tab"
                || t.role == "button"
                    && !t.dialog
                    && !shell
                    && i18n::QUIET_BUTTONS.contains(&name.as_str());
            let switch = (t.toggle || t.role == "checkbox")
                && (settings || t.browser || site.is_some())
                || settings && matches!(t.role, "radio" | "row" | "slider");
            let asks = mentions(&t.name, i18n::RISKY)
                || runs(&t.name, own || site.is_none())
                || switch
                || !harmless
                    && (name.is_empty()
                        || shell
                        || own
                        || t.dialog && matches!(t.role, "button" | "link" | "menuitem"));
            (asks && !leaves && !moves).then(|| i18n::ask_press(&quoted(&t.name, 40), &place))?
        }
        Action::Write { replace, text } => {
            // What is typed into the address bar goes nowhere until Enter or a press, which ask.
            let address = own && t.page.is_none() && mentions(&t.name, i18n::ADDRESS_FIELDS);
            let much = t.role == "document" && !t.text.trim().is_empty()
                || t.text.chars().count() > REPLACE_MAX;
            let lines = text.contains(|c: char| c.is_control() && c != '\t');
            let text = quoted(text, 40);
            if *replace && much && !address {
                i18n::ask_replace(&text, &place)
            } else if lines && !t.multiline {
                i18n::ask_lines(&text, &quoted(&t.name, 30), &place)
            } else if mentions(&t.name, i18n::RISKY_FIELDS)
                // A slider or a list takes text as its new value.
                || !matches!(t.role, "field" | "combobox" | "document")
                || settings && !mentions(&t.name, i18n::SEARCH_FIELDS)
            {
                i18n::ask_write(&text, &quoted(&t.name, 30), &place)
            } else {
                // A page can read a field while it is filled in, before anything is sent.
                let site = site.filter(|s| !sites.contains(s))?;
                // A yes is remembered only if the question names every frame of another site.
                let (frames, more) = t.foreign_frames();
                if site.is_empty() || more || frames.iter().any(|f| web_host(f).is_none()) {
                    i18n::ask_write(&text, &quoted(&t.name, 30), &place)
                } else {
                    let text = i18n::ask_site(&text, &place);
                    let site = Some(site);
                    return Some(Question { text, site });
                }
            }
        }
        Action::Key(Key::Enter) => {
            let searches = matches!(t.role, "field" | "combobox")
                && mentions(&t.name, i18n::SEARCH_FIELDS)
                && !mentions(&t.name, i18n::ADDRESS_FIELDS)
                && !mentions(&t.name, i18n::RISKY);
            let typed = if t.role == "document" { "" } else { &t.text };
            (shell || own || t.dialog || !searches)
                .then(|| i18n::ask_key("Enter", &quoted(typed, 40), &place))?
        }
        Action::Key(key) => {
            // An arrow key chooses the next value at once.
            let chooses = settings
                && matches!(t.role, "radio" | "row" | "combobox" | "slider")
                && !matches!(key, Key::Tab | Key::Escape);
            let name = KEYS.iter().find(|(_, k)| k == key).map_or("", |(n, _)| n);
            (chooses || *key == Key::Delete).then(|| i18n::ask_key(name, "", &place))?
        }
    };
    Some(Question { text, site: None })
}

/// Whether a web address could carry text from the user's windows: all but a short bare domain and a
/// plain search, which goes to the search engine only: known host, path and parameter, and nothing
/// else. `!name` in a search and Google's `btnI` lead to other sites.
fn carries_data(target: &str) -> bool {
    const SEARCHES: &[&str] = &[
        "google.com/search?q=",
        "google.de/search?q=",
        "google.ru/search?q=",
        "bing.com/search?q=",
        "ya.ru/search?text=",
        "ya.ru/search/?text=",
        "yandex.ru/search?text=",
        "yandex.ru/search/?text=",
        "youtube.com/results?search_query=",
    ];
    let Some((_, address)) = target.split_once("://") else {
        return false; // an app name
    };
    let address = address.strip_prefix("www.").unwrap_or(address);
    let search = SEARCHES
        .iter()
        .find_map(|s| address.strip_prefix(s))
        .is_some_and(|query| {
            query
                .chars()
                .all(|c| c.is_alphanumeric() || "+-_.~%".contains(c))
        })
        && !address.contains("%21");
    let host = address.strip_suffix('/').unwrap_or(address);
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '.';
    let bare = host.len() <= 30 && host.chars().all(plain) && host.matches('.').count() == 1;
    !search && !bare
}

/// The question before an address is opened. The core asks it (`workers/ask.rs`): the address it opens
/// is then the one the user read. The host stands alone: a long address must not hide it.
/// `launcher::allowed` has checked its form.
pub fn question_open(target: &str) -> Option<String> {
    if !carries_data(target) {
        return None;
    }
    let site = site_of(target).unwrap_or_default();
    let host = site.rsplit('/').next().unwrap_or_default();
    Some(i18n::ask_open(&host_end(host), &quoted(target, 70)))
}

/// One line of at most `max` characters.
fn clip(text: &str, max: usize) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= max {
        return line;
    }
    line.chars().take(max - 1).chain(['…']).collect()
}

/// Foreign text for a question: it can neither close the quotes around it nor hide or turn around
/// what follows.
fn quoted(text: &str, max: usize) -> String {
    let safe = |c: char| match c {
        '«' | '»' | '"' | '“' | '”' | '„' | '‟' | '‹' | '›' => None,
        '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' => {
            None
        }
        '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{e0000}'..='\u{e007f}' => None,
        c if c.is_control() && !c.is_whitespace() => None,
        c => Some(c),
    };
    clip(&text.chars().filter_map(safe).collect::<String>(), max)
}

/// The end of a host name tells whose it is.
fn host_end(host: &str) -> String {
    let host = quoted(host, usize::MAX);
    match host.chars().count() {
        0..=40 => host,
        n => ['…'].into_iter().chain(host.chars().skip(n - 39)).collect(),
    }
}

fn list(windows: &[Window]) -> String {
    let lines: Vec<String> = windows
        .iter()
        .map(|w| {
            let state = if w.minimized { ", minimized" } else { "" };
            format!(
                "window {} {:?} ({}{state})",
                w.id,
                clip(&w.title, NAME_MAX),
                w.app
            )
        })
        .collect();
    if lines.is_empty() {
        "no windows".into()
    } else {
        lines.join("\n")
    }
}

fn describe(controls: &[Control]) -> String {
    let mut out = String::new();
    for c in controls.iter().take(LINES_MAX) {
        let number = c.number.map(|n| format!("[{n}] ")).unwrap_or_default();
        out += &format!("{number}{} {:?}", c.role, clip(&c.name, NAME_MAX));
        if c.password {
            out += " (password: the user types it)";
        }
        if let Some(value) = c.value.as_deref().filter(|v| !v.is_empty()) {
            let shown: String = value.chars().take(VALUE_MAX).collect();
            let more = if shown.len() < value.len() { "…" } else { "" };
            out += &format!(" = {shown:?}{more}");
        }
        if !c.enabled {
            out += " (disabled)";
        }
        if c.dialog {
            out += " (dialog)";
        }
        out.push('\n');
    }
    if controls.len() > LINES_MAX {
        out += "(more controls below: scroll)\n";
    }
    if out.is_empty() {
        out = "nothing readable here: try picture".into();
    }
    out
}

struct Hands<D, A, O> {
    desktop: Result<D, String>,
    ask: A,
    open: O,
    /// Asks the core for an earlier no in this job: these hands can have been started anew.
    may_act: fn() -> Reply,
    /// The user said no, or did not answer: this job may only look from now on.
    declined: bool,
    /// Sites where the user allowed typing.
    sites: HashSet<String>,
}

/// What a tool returns: MCP content, or an error for the worker.
type Answer = Result<Value, String>;

fn text(t: impl Into<String>) -> Value {
    json!({ "type": "text", "text": t.into() })
}

impl<D: Desktop, A: FnMut(&str) -> Reply, O: FnMut(&str) -> Reply> Hands<D, A, O> {
    fn desktop(&mut self) -> Result<&mut D, String> {
        self.desktop.as_mut().map_err(|e| e.clone())
    }

    fn windows(&mut self) -> Result<Vec<Window>, String> {
        let mut all = self.desktop()?.windows();
        all.retain(|w| !hidden(&w.app));
        Ok(all)
    }

    /// The window named by the worker, if it may see it.
    fn window(&mut self, args: &Value) -> Result<isize, String> {
        let id = args["window"].as_i64().unwrap_or_default() as isize;
        self.windows()?
            .iter()
            .any(|w| w.id == id)
            .then_some(id)
            .ok_or_else(|| "no such window: call windows".into())
    }

    /// Only a yes goes on. Without an answer nothing happens either, but that is no refusal.
    fn allowed(&mut self, reply: Reply) -> Result<(), String> {
        match reply {
            Reply::Yes => Ok(()),
            Reply::No => {
                self.declined = true;
                Err(DECLINED.into())
            }
            _ => Err(LOST.into()),
        }
    }

    fn act(&mut self, args: &Value, action: &Action) -> Answer {
        let number = args["control"]
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .ok_or("control must be a number from look")?;
        let before = self.windows()?;
        let target = self.desktop()?.target(number)?;
        if hidden(&target.window.app) {
            return Err("refused: not in this app".into());
        }
        if target.password {
            return Err("refused: only the user fills in a password".into());
        }
        let types = !matches!(action, Action::Press);
        if types && (target.terminal || mentions(&target.name, i18n::TERMINALS)) {
            return Err("refused: not in a terminal".into());
        }
        if let Some(question) = question(&target, action, &self.sites) {
            let reply = (self.ask)(&question.text);
            self.allowed(reply)?;
            // The permission is for the control the user read about, not for what it became since.
            let now = self.desktop()?.target(number)?;
            if !now.same(&target) {
                return Err("the control has changed: look at the window again".into());
            }
            self.sites.extend(question.site);
        }
        let desktop = self.desktop()?;
        match action {
            Action::Press => desktop.press(number)?,
            Action::Write { text, replace } => desktop.write(number, text, *replace)?,
            Action::Key(key) => desktop.key(number, *key)?,
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
        let after = self.windows()?;
        let opened: Vec<Window> = after
            .iter()
            .filter(|w| !before.iter().any(|b| b.id == w.id))
            .cloned()
            .collect();
        let mut done = String::from("sent; look to see the effect");
        if !opened.is_empty() {
            done += &format!("\nnew:\n{}", list(&opened));
        }
        if !after.iter().any(|w| w.id == target.window.id) {
            done += "\nthe window has closed";
        }
        Ok(text(done))
    }

    fn call(&mut self, name: &str, args: &Value) -> Answer {
        let looks = matches!(name, "windows" | "look" | "picture" | "scroll");
        if !looks {
            let reply = if self.declined {
                Reply::No
            } else {
                (self.may_act)()
            };
            self.allowed(reply)?;
        }
        match name {
            "open_app" => {
                let target = args["target"].as_str().unwrap_or_default();
                if !launcher::allowed(target) {
                    return Err("refused: only an ordinary app name or an http(s) address \
                         (its host in ASCII, as xn--)"
                        .into());
                }
                match (self.open)(target) {
                    Reply::Late => Err(LATE.into()),
                    Reply::Failed => Err("not found".into()),
                    reply => {
                        self.allowed(reply)?;
                        Ok(text("started; call windows"))
                    }
                }
            }
            "windows" => Ok(text(list(&self.windows()?))),
            "look" => {
                let id = self.window(args)?;
                Ok(text(describe(&self.desktop()?.look(id)?)))
            }
            "picture" => {
                let id = self.window(args)?;
                let jpeg = self.desktop()?.picture(id)?;
                let data = base64::engine::general_purpose::STANDARD.encode(jpeg);
                Ok(json!({ "type": "image", "data": data, "mimeType": "image/jpeg" }))
            }
            "press" => self.act(args, &Action::Press),
            "write" => {
                let text = args["text"].as_str().ok_or("text is missing")?;
                let replace = args["replace"] == true;
                self.act(args, &Action::Write { text, replace })
            }
            "key" => {
                let key = args["key"].as_str().unwrap_or_default();
                let (_, key) = KEYS
                    .iter()
                    .find(|(n, _)| *n == key)
                    .ok_or("no such key; shortcuts are not possible in the background")?;
                self.act(args, &Action::Key(*key))
            }
            "scroll" => {
                let number = args["control"].as_u64().unwrap_or_default() as u32;
                let down = args["direction"] != "up";
                self.desktop()?.scroll(number, down)?;
                Ok(text("scrolled; look again"))
            }
            _ => Err("no such tool".into()),
        }
    }

    /// `None` for notifications, which get no answer.
    fn answer(&mut self, request: &Value) -> Option<Value> {
        let id = request.get("id")?;
        let params = &request["params"];
        let result = match request["method"].as_str()? {
            "initialize" => json!({
                "protocolVersion": params["protocolVersion"],
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "manox", "version": env!("CARGO_PKG_VERSION") },
            }),
            "ping" => json!({}),
            "tools/list" => json!({ "tools": tools() }),
            "tools/call" => {
                let name = params["name"].as_str().unwrap_or_default();
                match self.call(name, &params["arguments"]) {
                    Ok(content) => json!({ "content": [content], "isError": false }),
                    Err(e) => json!({ "content": [text(e)], "isError": true }),
                }
            }
            _ => {
                return Some(json!({
                    "jsonrpc": "2.0", "id": id,
                    "error": { "code": -32601, "message": "method not found" },
                }));
            }
        };
        Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
    }
}

const DECLINED: &str =
    "the user did not allow this. Do nothing more, finish and say what was not done";

const LOST: &str = "Manox itself could not be reached. The user has not refused anything. \
     Do nothing more, finish and say that Manox had an error and what was not done";

const LATE: &str = "it did not report its start in time and may still appear. Do not open it again: \
     call windows, and if it is not there, finish and say so";

fn tools() -> Value {
    let tool = |name: &str, about: &str, properties: Value| {
        let mut required: Vec<&String> = properties.as_object().unwrap().keys().collect();
        required.retain(|k| *k != "replace");
        json!({
            "name": name,
            "description": about,
            "inputSchema": {
                "type": "object",
                "properties": properties,
                "required": required,
                "additionalProperties": false,
            },
        })
    };
    let window = json!({ "type": "integer", "description": "Window number from windows" });
    let control = json!({ "type": "integer", "description": "Control number from the last look" });
    let keys: Vec<&str> = KEYS.iter().map(|(n, _)| *n).collect();
    json!([
        tool(
            "open_app",
            "Start an app by its executable name (notepad, chrome, calc) or open an http(s) page in the default browser. No paths, no arguments, no shells or system tools.",
            json!({ "target": { "type": "string" } })
        ),
        tool(
            "windows",
            "List the open windows, topmost first.",
            json!({})
        ),
        tool(
            "look",
            "Read a window: its texts and its controls with numbers. Every look gives new numbers and ends the old ones.",
            json!({ "window": window })
        ),
        tool(
            "picture",
            "See a window as an image. Only when look does not tell enough.",
            json!({ "window": window })
        ),
        tool(
            "press",
            "Press a button, link, menu item, tab, checkbox or row. It works in the background.",
            json!({ "control": control })
        ),
        tool(
            "write",
            "Put text into a field or document, at its end, or instead of all its text with replace. Line breaks are fine.",
            json!({ "control": control, "text": { "type": "string" }, "replace": { "type": "boolean" } })
        ),
        tool(
            "key",
            "Send one key to a control. No shortcuts.",
            json!({ "control": control, "key": { "type": "string", "enum": keys } })
        ),
        tool(
            "scroll",
            "Scroll the area around a control by about a page.",
            json!({ "control": control, "direction": { "type": "string", "enum": ["up", "down"] } })
        ),
    ])
}

pub fn serve() {
    let mut hands = Hands {
        desktop: platform::desktop(),
        ask: ask::ask,
        open: ask::open,
        may_act: ask::may_act,
        declined: false,
        sites: HashSet::new(),
    };
    let mut stdout = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { return };
        let Ok(request) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if let Some(reply) = hands.answer(&request)
            && writeln!(stdout, "{reply}")
                .and_then(|()| stdout.flush())
                .is_err()
        {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(role: &'static str, name: &str) -> Target {
        Target {
            window: Window {
                id: 1,
                app: "chrome".into(),
                title: "Page".into(),
                minimized: false,
            },
            role,
            name: name.into(),
            dialog: false,
            password: false,
            text: String::new(),
            multiline: false,
            terminal: false,
            toggle: false,
            browser: true,
            page: Some("https://shop.example/cart?id=1".into()),
            frames: Vec::new(),
        }
    }

    fn asks(t: &Target, action: Action) -> bool {
        let sites = HashSet::from(["https://shop.example".to_string()]);
        question(t, &action, &sites).is_some()
    }

    #[test]
    fn hands_ask_before_risky_presses() {
        for name in [
            "Delete",
            "Send now",
            "Buy",
            "Pay 20 EUR",
            "Yes, remove",
            "Don't save",
            "Install",
            "",
        ] {
            assert!(asks(&target("button", name), Action::Press), "{name}");
        }
        for word in i18n::RISKY {
            let name = word.trim_end_matches('$').to_uppercase();
            assert!(asks(&target("menuitem", &name), Action::Press), "{name}");
        }
        for name in [
            "New tab",
            "Add new tab",
            "Bold",
            "Player",
            "Senior",
            "Address",
        ] {
            assert!(!asks(&target("button", name), Action::Press), "{name}");
        }
        assert!(!asks(&target("tab", ""), Action::Press));
        // In a dialog everything but leaving it asks.
        let mut t = target("button", "Continue");
        t.dialog = true;
        assert!(asks(&t, Action::Press));
        t.name = "Cancel".into();
        assert!(!asks(&t, Action::Press));
        for name in ["Cancel subscription", "Buy now, cancel anytime"] {
            t.name = name.into();
            assert!(asks(&t, Action::Press), "{name}");
        }
        // In the shell a press can start a program.
        let mut t = target("row", "setup");
        assert!(!asks(&t, Action::Press));
        t.window.app = "Explorer".into();
        assert!(asks(&t, Action::Press));
    }

    #[test]
    fn hands_ask_before_risky_keys_and_text() {
        let field = target("field", "Message");
        assert!(asks(&field, Action::Key(Key::Enter)));
        assert!(asks(&field, Action::Key(Key::Delete)));
        assert!(!asks(&field, Action::Key(Key::Down)));
        let mut search = target("field", "Search");
        assert!(!asks(&search, Action::Key(Key::Enter)));
        for (role, name) in [
            ("button", "Delete search history"),
            ("field", "Delete search history"),
            ("document", "Search"),
        ] {
            assert!(
                asks(&target(role, name), Action::Key(Key::Enter)),
                "{role} {name}"
            );
        }
        search.name = "Address and search bar".into();
        assert!(asks(&search, Action::Key(Key::Enter)), "opens file: too");
        search.name = "Search".into();
        search.window.app = "SearchHost".into();
        assert!(asks(&search, Action::Key(Key::Enter)));
        let write = |replace| Action::Write { text: "x", replace };
        assert!(!asks(&field, write(true)));
        assert!(asks(&target("field", "Card number"), write(false)));
        let mut page = target("document", "Text");
        assert!(!asks(&page, write(true)), "an empty document");
        page.text = "x".into();
        assert!(asks(&page, write(true)));
        assert!(!asks(&page, write(false)));
        // A long text in a field can be a draft.
        let mut draft = target("field", "Message");
        draft.text = "x".repeat(REPLACE_MAX);
        assert!(!asks(&draft, write(true)));
        draft.text.push('x');
        assert!(asks(&draft, write(true)) && !asks(&draft, write(false)));
    }

    #[test]
    fn hands_ask_before_a_line_break_outside_text_fields() {
        let write = |text| Action::Write {
            text,
            replace: false,
        };
        let mut t = target("field", "Name");
        assert!(!asks(&t, write("a\tb")));
        for text in ["a\n", "a\rb", "\u{3}"] {
            assert!(asks(&t, write(text)), "{text:?}");
        }
        t.multiline = true;
        assert!(!asks(&t, write("a\nb")));
    }

    /// Like the windows of real terminals, whatever the user would say.
    #[test]
    fn hands_do_not_type_into_a_terminal() {
        let mut h = hands(true);
        for (name, terminal) in [("Name", true), ("Terminal 1, bash", false)] {
            h.desktop.as_mut().unwrap().field = (name, terminal);
            let write = json!({ "control": 3, "text": "a" });
            assert!(h.call("write", &write).unwrap_err().contains("terminal"));
            let key = json!({ "control": 3, "key": "enter" });
            assert!(h.call("key", &key).unwrap_err().contains("terminal"));
        }
        assert!(h.desktop.as_ref().unwrap().log.is_empty());
    }

    #[test]
    fn hands_ask_before_starting_a_file() {
        for name in [
            "Open",
            "Öffnen",
            "Launch",
            "setup.exe",
            "Invoice.PDF.js 12 KB",
            "«tool.MSI»",
            "app.appref-ms",
            "setup.exe-12MB",
            "setup.exe-v1.2",
            "macro.docm",
        ] {
            assert!(asks(&target("link", name), Action::Press), "{name}");
        }
        let mut t = target("row", "");
        (t.browser, t.page) = (false, None);
        for (name, asked) in [
            ("tool.com 12 KB", true),
            ("«tool.com»", true),
            ("a.txt", false),
        ] {
            t.name = name.into();
            assert_eq!(asks(&t, Action::Press), asked, "{name}");
        }
        for name in ["report.pdf", "example.com", "exe", "v1.2"] {
            assert!(!asks(&target("link", name), Action::Press), "{name}");
        }
    }

    #[test]
    fn hands_ask_in_the_browser_itself() {
        for page in [
            None,
            Some(""),
            Some("about:blank"),
            Some("edge://downloads/all"),
            Some("file:///C:/x"),
        ] {
            let at = |role, name| {
                let mut t = target(role, name);
                t.page = page.map(Into::into);
                t
            };
            // A download, a suggestion of the address bar.
            assert!(asks(&at("row", "report"), Action::Press), "{page:?}");
            assert!(asks(&at("button", "Show in folder"), Action::Press));
            assert!(asks(&at("field", "Search"), Action::Key(Key::Enter)));
            for (role, name) in [("button", "Back"), ("tab", "Open source")] {
                assert!(!asks(&at(role, name), Action::Press), "{page:?} {name}");
            }
        }
        let mut bar = target("field", "Address and search bar");
        bar.page = None;
        bar.text = "x".repeat(REPLACE_MAX + 1);
        let write = Action::Write {
            text: "x",
            replace: true,
        };
        assert!(!asks(&bar, write));
        assert!(asks(&bar, Action::Key(Key::Enter)));
    }

    #[test]
    fn hands_ask_before_a_switch_in_settings_and_pages() {
        let mut t = target("checkbox", "Dark mode");
        assert!(asks(&t, Action::Press));
        t.role = "button";
        assert!(!asks(&t, Action::Press));
        t.toggle = true;
        assert!(asks(&t, Action::Press));
        (t.browser, t.page) = (false, None);
        assert!(!asks(&t, Action::Press), "Bold in an editor");
        t.window.app = "SystemSettings".into();
        assert!(asks(&t, Action::Press));
        t.toggle = false;
        for role in ["radio", "row", "slider"] {
            t.role = role;
            assert!(asks(&t, Action::Press) && asks(&t, Action::Key(Key::Down)));
            assert!(!asks(&t, Action::Key(Key::Tab)));
        }
        let write = || Action::Write {
            text: "5",
            replace: false,
        };
        for role in ["slider", "combobox", "field"] {
            t.role = role;
            assert!(asks(&t, write()), "{role}");
        }
        t.name = "Find a setting".into();
        assert!(!asks(&t, write()));
        t.role = "slider";
        t.window.app = "player".into();
        assert!(asks(&t, write()));
    }

    #[test]
    fn hands_ask_for_a_frame_of_another_site() {
        let write = Action::Write {
            text: "x",
            replace: false,
        };
        let mut sites = HashSet::from(["https://shop.example".to_string()]);
        let mut t = target("field", "Search");
        t.frames = vec!["https://shop.example/chat".into()];
        assert!(question(&t, &write, &sites).is_none());
        t.frames = vec!["https://evil.example/".into()];
        let q = question(&t, &write, &sites).unwrap();
        assert!(q.text.contains("shop.example") && q.text.contains("evil.example"));
        sites.extend(q.site);
        assert!(question(&t, &write, &sites).is_none());
        // The yes for the frame is none for its site alone, and the other way round.
        (t.page, t.frames) = (t.frames.pop(), Vec::new());
        assert!(question(&t, &write, &sites).is_some());
        // A frame without an address asks every time.
        t = target("field", "Search");
        // Inside a foreign frame a document can claim to be the page.
        t.page = Some("https://shop.example/".into());
        t.frames = ["https://shop.example/", "https://bad.example/"]
            .map(Into::into)
            .into();
        let q = question(&t, &write, &sites).unwrap();
        assert!(q.text.contains("bad.example"), "{}", q.text);
        t = target("field", "Search");
        t.frames = vec![String::new()];
        assert_ne!(t.place(), target("field", "Search").place(), "it is named");
        let q = question(&t, &write, &sites).unwrap();
        assert!(q.site.is_none() && q.text.contains("Search"), "{}", q.text);
        // A page inside a native document.
        (t.browser, t.page) = (false, Some("Text".into()));
        assert!(question(&t, &write, &sites).is_none());
        t.frames = vec!["https://evil.example/".into()];
        assert!(question(&t, &write, &sites).is_some());
    }

    #[test]
    fn hands_name_the_frame_that_gets_the_text() {
        let write = Action::Write {
            text: "x",
            replace: false,
        };
        let sites = HashSet::from(["https://shop.example".to_string()]);
        // From the outermost frame to the one with the field.
        let ask = |frames: &[&str]| {
            let mut t = target("field", "Search");
            t.frames = frames.iter().rev().map(|f| (*f).into()).collect();
            question(&t, &write, &sites).unwrap()
        };
        let [b, c, d] = ["b", "c", "d"].map(|n| format!("https://{n}.example/"));
        let shop = "https://shop.example/";
        let host = |n: &str| Some(format!("{n}.example"));
        // A site that is not named, and so not remembered.
        for (frames, named, more) in [
            (vec![&*b], vec![host("b")], false),
            (vec![&b, &b], vec![host("b")], false),
            (vec![&b, &c], vec![host("b"), host("c")], false),
            (vec![shop, &b, &c], vec![host("b"), host("c")], false),
            (vec![&b, shop], vec![host("b"), host("shop")], false),
            (vec![&b, &c, &d], vec![host("b"), host("d")], true),
            (vec![&b, &c, &b], vec![host("b")], true),
        ] {
            let q = ask(&frames);
            let place = i18n::in_frames(&named, more);
            assert!(q.text.contains(&place), "{frames:?}: {}", q.text);
            assert_eq!(q.site.is_none(), more, "{frames:?}");
        }
        let q = ask(&[&b, "about:blank"]);
        let place = i18n::in_frames(&[host("b"), None], false);
        assert!(q.text.contains(&place) && q.site.is_none(), "{}", q.text);
        // It has a site, but the question cannot name it.
        assert!(ask(&["chrome-extension://abc/x.html"]).site.is_none());
    }

    #[test]
    fn hands_notice_a_changed_frame_around_a_local_page() {
        let at = |frames: &[&str]| {
            let mut t = target("field", "Search");
            t.frames = frames.iter().map(|f| (*f).into()).collect();
            t
        };
        let asked = at(&["file:///a"]);
        assert!(asked.same(&at(&["file:///a"])));
        assert!(!asked.same(&at(&["file:///a", "https://evil.example/"])));
        assert!(!asked.same(&at(&["file:///b"])));
    }

    #[test]
    fn hands_ask_every_time_on_a_local_page() {
        let write = Action::Write {
            text: "x",
            replace: false,
        };
        let sites = HashSet::from(["file://".to_string()]);
        let mut t = target("field", "Search");
        // The second is a web view inside an app.
        for browser in [true, false] {
            t.browser = browser;
            for page in ["file:///C:/a.html", "https:///x"] {
                (t.page, t.frames) = (Some(page.into()), Vec::new());
                assert_eq!(question(&t, &write, &sites).unwrap().site, None, "{page}");
                t.frames = vec![page.into()];
                t.page = Some("https://shop.example/".into());
                assert_eq!(question(&t, &write, &sites).unwrap().site, None, "{page}");
            }
        }
    }

    #[test]
    fn hands_ask_once_before_typing_on_a_site() {
        let mut sites = HashSet::new();
        let write = Action::Write {
            text: "x",
            replace: false,
        };
        let mut t = target("field", "Search");
        let q = question(&t, &write, &sites).unwrap();
        assert!(q.text.contains("shop.example"), "{}", q.text);
        sites.extend(q.site);
        assert!(question(&t, &write, &sites).is_none());
        for other in [
            "https://other.example/",
            "http://shop.example/",
            "https://shop.example.evil.example/",
            "https://shop.example@evil.example/",
            "https://evil.example?https://shop.example/",
        ] {
            t.page = Some(other.into());
            assert!(question(&t, &write, &sites).is_some(), "{other}");
        }
        // A page without an address is never remembered.
        t.page = Some("shop.example".into());
        assert_eq!(question(&t, &write, &sites).unwrap().site, None);
        // Text in an editor is no page.
        t.browser = false;
        assert!(question(&t, &write, &sites).is_none());
        // A web view inside an app is one.
        t.page = Some("https://web.example/".into());
        assert!(question(&t, &write, &sites).is_some());
    }

    #[test]
    fn hands_question_cannot_be_forged() {
        assert_eq!(
            quoted("a» in\u{202e} «b\"\u{0}\n\tc\u{200b}", 40),
            "a in b c"
        );
        assert_eq!(quoted("éüöäß", 3), "éü…");
        let long = format!("https://{}.evil.example/", "a".repeat(80));
        let mut t = target("button", "Delete");
        t.page = Some(long);
        let q = question(&t, &Action::Press, &HashSet::new()).unwrap();
        assert!(q.text.contains("evil.example?"), "{}", q.text);
        t.page = None;
        assert!(t.place().contains("chrome"), "the program is named");
    }

    #[test]
    fn hands_ask_before_an_address_with_data() {
        for quiet in [
            "notepad",
            "https://ya.ru",
            "https://www.wikipedia.org/",
            "https://www.google.com/search?q=weather+hamburg",
            "https://ya.ru/search/?text=weather",
        ] {
            assert!(!carries_data(quiet), "{quiet}");
        }
        let long = format!("https://{}.evil.example/", "a".repeat(60));
        for asks in [
            "https://evil.example/?q=text",
            "https://evil.example/#text",
            "https://evil.example/text",
            "https://text.evil.example",
            "https://google.com@evil.example/",
            "https://google.com/url?q=https://evil.example/",
            "https://duckduckgo.com/?q=text",
            "https://www.bing.com/search?q=!evil+text",
            "https://www.bing.com/search?q=%21evil+text",
            "https://www.google.com/search?btnI=1&q=text",
            "https://www.google.com/search?q=text#x",
            "https://www.google.com/searchbyimage?q=text",
            "https://www.google.com/search?q=text&btnI=1",
            "https://google.com.evil.example/search?q=text",
            &long,
        ] {
            assert!(carries_data(asks), "{asks}");
        }
        let long = format!("https://google.com-{}.evil.example/x", "a".repeat(90));
        assert!(question_open(&long).unwrap().contains(".evil.example?"));
        assert!(question_open("https://ya.ru").is_none());
        let mut h = hands(false);
        let open = json!({ "target": "https://evil.example/?q=text" });
        assert_eq!(h.call("open_app", &open).unwrap_err(), DECLINED);
        assert!(h.declined);
        // The core has asked by then; a slow start is no reason to try again.
        let mut h = hands(true);
        let slow = json!({ "target": "slow" });
        assert_eq!(h.call("open_app", &slow).unwrap_err(), LATE);
        assert!(!h.declined);
    }

    /// One window per app; control 1 is a "Delete" button, 2 a password, 3 a field.
    #[derive(Default)]
    struct Fake {
        log: Vec<String>,
        renamed: bool,
        other_role: bool,
        /// Name of control 3, and whether it is a terminal.
        field: (&'static str, bool),
    }

    impl Desktop for Fake {
        fn windows(&mut self) -> Vec<Window> {
            ["chrome", "manox", "WindowsTerminal", "KeePassXC", "cmd"]
                .iter()
                .zip(1..)
                .map(|(app, id)| Window {
                    id,
                    app: (*app).into(),
                    title: "t".into(),
                    minimized: false,
                })
                .collect()
        }
        fn look(&mut self, _: isize) -> Result<Vec<Control>, String> {
            Ok(vec![Control {
                number: Some(1),
                role: "button",
                name: "Delete".into(),
                value: None,
                password: false,
                enabled: true,
                dialog: false,
            }])
        }
        fn target(&mut self, number: u32) -> Result<Target, String> {
            // Another button takes the place while the question is open.
            let renamed = std::mem::take(&mut self.renamed);
            let mut t = target(
                if number == 3 { "field" } else { "button" },
                if number == 3 { self.field.0 } else { "Delete" },
            );
            t.terminal = number == 3 && self.field.1;
            t.password = number == 2;
            if renamed {
                t.name = "Delete all".into();
            }
            t.role = if std::mem::take(&mut self.other_role) {
                "link"
            } else {
                t.role
            };
            Ok(t)
        }
        fn press(&mut self, n: u32) -> Result<(), String> {
            self.log.push(format!("press {n}"));
            Ok(())
        }
        fn write(&mut self, n: u32, text: &str, _: bool) -> Result<(), String> {
            self.log.push(format!("write {n} {text}"));
            Ok(())
        }
        fn key(&mut self, _: u32, _: Key) -> Result<(), String> {
            Ok(())
        }
        fn scroll(&mut self, _: u32, _: bool) -> Result<(), String> {
            Ok(())
        }
        fn picture(&mut self, _: isize) -> Result<Vec<u8>, String> {
            Ok(vec![1])
        }
    }

    fn hands(allow: bool) -> Hands<Fake, impl FnMut(&str) -> Reply, impl FnMut(&str) -> Reply> {
        Hands {
            desktop: Ok(Fake::default()),
            ask: move |_: &str| if allow { Reply::Yes } else { Reply::No },
            open: move |t: &str| match t {
                "notepad" => Reply::Yes,
                "slow" => Reply::Late,
                _ if carries_data(t) && allow => Reply::Yes,
                _ if carries_data(t) => Reply::No,
                _ => Reply::Failed,
            },
            may_act: || Reply::Yes,
            declined: false,
            sites: HashSet::from(["https://shop.example".into()]),
        }
    }

    #[test]
    fn hands_do_only_what_the_user_allows() {
        let press = json!({ "control": 1 });
        let mut h = hands(true);
        assert!(h.call("press", &press).is_ok());
        assert_eq!(h.desktop.as_ref().unwrap().log, ["press 1"]);
        // A changed control is not the one the user allowed.
        h.desktop.as_mut().unwrap().renamed = true;
        assert!(h.call("press", &press).is_err());
        h.desktop.as_mut().unwrap().other_role = true;
        assert!(h.call("press", &press).is_err());
        assert!(h.call("press", &json!({ "control": 2 })).is_err());
        assert_eq!(h.desktop.as_ref().unwrap().log.len(), 1);

        let mut h = hands(false);
        let write = json!({ "control": 3, "text": "a" });
        assert!(h.call("write", &write).is_ok());
        assert_eq!(h.call("press", &press).unwrap_err(), DECLINED);
        // After a no the job may only look.
        assert_eq!(h.call("write", &write).unwrap_err(), DECLINED);
        let open = json!({ "target": "notepad" });
        assert_eq!(h.call("open_app", &open).unwrap_err(), DECLINED);
        assert!(h.call("look", &json!({ "window": 1 })).is_ok());
        assert_eq!(h.desktop.as_ref().unwrap().log, ["write 3 a"]);
    }

    #[test]
    fn hands_do_nothing_without_a_yes_of_the_core() {
        let write = json!({ "control": 3, "text": "a" });
        let open = json!({ "target": "notepad" });
        // Hands started anew after a no only look; a lost connection stops them too, but is no no.
        let replies: [(fn() -> Reply, _, _); 2] = [
            (|| Reply::No, DECLINED, true),
            (|| Reply::Lost, LOST, false),
        ];
        for (may_act, error, declined) in replies {
            let mut h = hands(true);
            h.may_act = may_act;
            assert_eq!(h.call("write", &write).unwrap_err(), error);
            assert_eq!(h.call("open_app", &open).unwrap_err(), error);
            assert_eq!(h.declined, declined);
            assert!(h.call("look", &json!({ "window": 1 })).is_ok());
            assert!(h.desktop.as_ref().unwrap().log.is_empty());
        }
        // The connection breaks at the question, or at the start.
        let mut h = Hands {
            desktop: Ok(Fake::default()),
            ask: |_: &str| Reply::Lost,
            open: |_: &str| Reply::Lost,
            may_act: || Reply::Yes,
            declined: false,
            sites: HashSet::new(),
        };
        assert_eq!(h.call("press", &json!({ "control": 1 })).unwrap_err(), LOST);
        assert_eq!(h.call("open_app", &open).unwrap_err(), LOST);
        assert!(!h.declined && h.desktop.as_ref().unwrap().log.is_empty());
    }

    #[test]
    fn hands_hide_private_windows() {
        let mut h = hands(true);
        let list = h.call("windows", &json!({})).unwrap()["text"].to_string();
        assert!(
            list.contains("chrome") && !list.contains("window 2"),
            "{list}"
        );
        assert_eq!(h.windows().unwrap().len(), 1);
        for id in 2..=6 {
            for tool in ["look", "picture"] {
                assert!(h.call(tool, &json!({ "window": id })).is_err());
            }
        }
    }

    #[test]
    fn hands_answer_mcp() {
        let mut h = hands(true);
        assert!(
            h.answer(&json!({"method": "notifications/initialized"}))
                .is_none()
        );
        let list = h.answer(&json!({"id": 1, "method": "tools/list"})).unwrap();
        assert_eq!(list["result"]["tools"][0]["name"], "open_app");
        let mut open = |target: &str| {
            h.answer(&json!({"id": 2, "method": "tools/call", "params":
                {"name": "open_app", "arguments": {"target": target}}}))
                .unwrap()["result"]
                .clone()
        };
        assert_eq!(open("notepad")["isError"], false);
        assert_eq!(open("nothere")["content"][0]["text"], "not found");
        assert_eq!(open("C:\\x.exe")["isError"], true);
        assert!(h.answer(&json!({"id": 3, "method": "nope"})).unwrap()["error"].is_object());
    }
}
