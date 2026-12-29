//! The hands: the worker's only MCP server (`--mcp-hands`, stdio). It runs inside the job's process
//! tree, so cancelling a job stops it at once. It works in the background: no pointer, no focus.
//!
//! This code, not the model, decides which actions need the user's permission, from the live name
//! of the control. It asks the core (`workers/ask.rs`); no answer means no. The question before an
//! address is opened comes from the core itself, with the rule from here.

use std::collections::VecDeque;
use std::io::{BufRead, Write};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};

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
const SETTINGS_APPS: &[&str] = &["applicationframehost", "sechealthui", "systemsettings"];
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
/// Extensions of files that a browser shows as a page. Shortcuts to pages are in `PROGRAMS`.
const PAGES: &[&str] = &[
    "htm", "html", "mht", "mhtml", "shtml", "svg", "svgz", "webloc", "xht", "xhtml", "xml", "xsl",
];
/// Browsers by their program. A page can also open in another one; its window then counts as unrelated.
const BROWSERS: &[&str] = &[
    "arc",
    "brave",
    "browser", // Yandex
    "chrome",
    "chromium",
    "firefox",
    "librewolf",
    "msedge",
    "opera",
    "vivaldi",
    "waterfox",
    "zen",
];
/// How long `open_app` waits for a window, and how often it looks.
const WAIT: Duration = Duration::from_secs(3);
const POLL: Duration = Duration::from_millis(100);
/// The windows of the app have not changed for this long: a splash screen would have closed.
const SETTLED: Duration = Duration::from_millis(500);
/// What Explorer calls a folder.
#[cfg_attr(not(windows), allow(dead_code))] // told by the Windows backend only
pub const FOLDER: &str = "File folder";
/// Replacing more text than this asks: it can be somebody's draft.
const REPLACE_MAX: usize = 200;
/// The desktop shell: it can start any program.
const EXPLORER: &str = "explorer";
const SHELL_APPS: &[&str] = &[
    "explorer",
    "searchapp",
    "searchhost",
    "shellexperiencehost",
    "startmenuexperiencehost",
];

#[cfg_attr(not(windows), allow(dead_code))] // made by the desktop backends only
#[derive(Debug, Clone, PartialEq)]
pub struct Window {
    pub id: isize,
    /// Executable name without its extension.
    pub app: String,
    pub title: String,
    pub minimized: bool,
    /// The user works in it.
    pub front: bool,
    /// Of a browser, or of an app built on one.
    pub browser: bool,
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
    /// Where the link leads that the control is or lies in. Empty: it does not tell.
    pub link: Option<String>,
    /// Names and texts of the fields in the dialog around the control, itself included.
    pub fields: Vec<(String, String)>,
    /// In Explorer: the types of the file, or of the selected ones, as it names them. Empty: unknown.
    pub file_types: Vec<String>,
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

/// With its `%` codes read, also codes of codes, so that they hide no word. `None`: too many layers.
fn decoded(url: &str) -> Option<String> {
    let mut url = url.to_string();
    for _ in 0..4 {
        let next = decoded_once(&url);
        if next == url {
            return Some(url);
        }
        url = next;
    }
    None
}

fn decoded_once(url: &str) -> String {
    let mut out = Vec::new();
    let mut rest = url.as_bytes();
    while let [first, tail @ ..] = rest {
        let code = match tail {
            [a, b, ..] if *first == b'%' => (*a as char)
                .to_digit(16)
                .zip((*b as char).to_digit(16))
                .map(|(a, b)| (a * 16 + b) as u8),
            _ => None,
        };
        out.push(code.unwrap_or(*first));
        rest = if code.is_some() { &tail[2..] } else { tail };
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The words of a name or of a part of an address.
fn words(text: &str) -> Vec<&str> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect()
}

/// Whether the whole `name` is one of `names`, whatever its punctuation.
fn is_one_of(name: &str, names: &[&str]) -> bool {
    names.contains(&words(&name.to_lowercase()).join(" ").as_str())
}

/// What an address says behind its host: parts of the path and the fragment, names and values of the
/// parameters, but not the words of a search. `None`: it cannot be read.
fn parts(url: &str) -> Option<Vec<String>> {
    let rest = site_of(url).map_or(url, |site| &url[site.len()..]);
    let mut parts = Vec::new();
    for part in rest.split(['/', '?', '#', '&']) {
        let (name, value) = part.split_once('=').unwrap_or((part, ""));
        if !value.is_empty() && i18n::SEARCH_PARAMETERS.contains(&name) {
            continue;
        }
        for text in [decoded(name)?, decoded(value)?] {
            let inner = text.split(['/', '\\', '?', '#', '&', '=']);
            parts.extend(inner.filter(|p| !p.is_empty()).map(String::from));
        }
    }
    Some(parts)
}

/// Whether `test` holds for a part of an address, or if it cannot be read.
fn address_has(url: &str, test: impl Fn(&str) -> bool) -> bool {
    parts(url).is_none_or(|parts| parts.iter().any(|p| test(p)))
}

/// `/log-out.php` without its ending.
fn stem(part: &str) -> &str {
    part.split('.').next().unwrap_or_default()
}

/// Opening the address does something, such as `/delete?id=1` or `?action=logout`.
fn acts(url: &str) -> bool {
    address_has(url, |part| {
        let words = words(stem(part));
        if words.len() > 3 {
            return false; // the title of an article
        }
        let whole = words.concat().to_lowercase();
        // `delete-my-account`, `accountDelete`
        let pieces: Vec<String> = words.iter().flat_map(|w| pieces(w)).collect();
        i18n::LONE_ACTIONS.contains(&whole.as_str())
            || i18n::ADDRESS_ACTIONS.contains(&whole.as_str())
            || [pieces.first(), pieces.last()]
                .into_iter()
                .flatten()
                .any(|p| i18n::ADDRESS_ACTIONS.contains(&p.to_lowercase().as_str()))
    })
}

/// The words of `accountDelete`.
fn pieces(word: &str) -> Vec<String> {
    let mut pieces = vec![String::new()];
    let mut small = false;
    for c in word.chars() {
        if small && c.is_uppercase() {
            pieces.push(String::new());
        }
        pieces.last_mut().unwrap().push(c);
        small = c.is_lowercase();
    }
    pieces
}

/// The address of a checkout or a payment.
fn pays(url: &str) -> bool {
    address_has(url, |part| {
        contains(part, i18n::CHECKOUTS) || i18n::PAY_PAGES.contains(&&*stem(part).to_lowercase())
    })
}

fn contains(part: &str, texts: &[&str]) -> bool {
    let part = part.to_lowercase();
    texts.iter().any(|t| part.contains(t))
}

/// The address of a sign-in or of a payment service. There even "Continue" finishes something.
fn signs(url: &str) -> bool {
    let host = address(url).map_or("", |(_, host)| host).to_lowercase();
    contains(&host, i18n::PAYMENT_HOSTS)
        || i18n::SIGN_IN_HOSTS.iter().any(|h| host.starts_with(h))
        || host
            .split('.')
            .any(|label| i18n::PAY_PAGES.contains(&label))
        || address_has(url, |p| {
            i18n::SIGN_IN_PAGES.contains(&&*stem(p).to_lowercase())
        })
}

/// The address tells of a page that gives others access.
fn gives_access(url: &str) -> bool {
    address_has(url, |p| i18n::ACCESS_PAGES.contains(&&*p.to_lowercase()))
}

/// Whether `name` names a file that runs when it is opened. On the web `com` ends the names of sites,
/// and a browser only shows a script: `vue.js` is no program there.
fn runs(name: &str, web: bool) -> bool {
    let program = |ext: &str| match ext {
        "app" | "com" | "js" | "py" | "url" => !web,
        _ => PROGRAMS.contains(&ext),
    };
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
fn site_of(url: &str) -> Option<String> {
    let (scheme, host) = address(url)?;
    // Browsers ignore the case. The length stays the same.
    (!host.is_empty()).then(|| url[..scheme.len() + 3 + host.len()].to_ascii_lowercase())
}

/// The host of a web page, for a question.
fn web_host(url: &str) -> Option<String> {
    let (scheme, host) = address(url)?;
    (matches!(scheme, "http" | "https") && !host.is_empty()).then(|| host_end(host))
}

impl Target {
    /// In a page, not in a document of an ordinary app.
    fn in_page(&self) -> bool {
        self.browser || self.addresses().any(|url| address(url).is_some())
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

    /// The same, but not a local page, which has no address of its own either.
    fn in_bars(&self) -> bool {
        let local = |p: &str| p.starts_with("file:");
        self.in_browser_itself() && !self.page.as_deref().is_some_and(local)
    }

    /// The page around the control and the documents inside it.
    fn addresses(&self) -> impl Iterator<Item = &str> {
        self.frames.iter().chain(&self.page).map(String::as_str)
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
        if frames.is_empty() || !self.in_page() {
            return place;
        }
        let hosts: Vec<_> = frames.into_iter().map(web_host).collect();
        place + &i18n::in_frames(&hosts, more)
    }

    /// Whether this is still what the user was asked about.
    fn same(&self, other: &Self) -> bool {
        let key = |t: &Self| (t.window.id, t.role, t.dialog, t.toggle, t.password);
        let around = |t: &Self| -> Vec<String> {
            t.addresses()
                .map(|u| site_of(u).unwrap_or(u.into()))
                .collect()
        };
        key(self) == key(other)
            && self.name == other.name
            && self.file_types == other.file_types
            && self.link == other.link
            && self.fields == other.fields
            && self.text == other.text
            && self.in_page() == other.in_page()
            && (!self.in_page() || around(self) == around(other))
    }
}

/// The question for the user, or `None` when the action needs no permission. Ordinary actions need
/// none, also with an unknown name. It asks before what is hard to undo: money, sending, deleting,
/// terms, access, programs, the security of Windows, replacing a long text.
fn question(t: &Target, action: &Action) -> Option<String> {
    let app = t.window.app.to_lowercase();
    let shell = SHELL_APPS.contains(&app.as_str());
    let own = t.in_browser_itself();
    let web = !own && t.page.as_deref().and_then(web_host).is_some();
    let place = t.place();
    let field = matches!(t.role, "field" | "combobox" | "document");
    // Explorer also shows the control panel and the dialogs for the access to a file. Its folders have
    // titles of their own, such as "Quick access".
    let panel = app == EXPLORER;
    let secure_title = if panel && !t.dialog {
        mentions(&t.window.title, i18n::PANEL_TITLES)
    } else {
        mentions(&t.window.title, i18n::SECURITY)
            || panel && mentions(&t.window.title, i18n::ACCESS_TITLES)
    };
    let security = (SETTINGS_APPS.contains(&app.as_str()) || panel)
        && (t.toggle
            || matches!(
                t.role,
                "checkbox" | "button" | "radio" | "slider" | "combobox"
            ))
        && !is_one_of(&t.name, i18n::QUIET)
        && (mentions(&t.name, i18n::SECURITY) || secure_title);
    let last_page = !own && t.addresses().any(|url| pays(url) || signs(url));
    let access_page = t.addresses().any(gives_access);
    // Enter sends a message or a subscription, and at a checkout, a sign-in or on a page that gives
    // access the whole form.
    let sends = || {
        let searches = mentions(&t.name, i18n::SEARCH_FIELDS);
        shell
            || mentions(&t.name, i18n::MESSAGE_FIELDS)
            || t.browser
                && !searches
                && (t.multiline || t.role == "document" || mentions(&t.name, i18n::SENSITIVE))
            || last_page
            // "Search or invite by email" is more than a search.
            || access_page
                && (!searches
                    || mentions(&t.name, i18n::RISKY)
                    || mentions(&t.name, i18n::CHANGES))
            || own && opens_with_consequences(&t.text)
    };
    let ask_key = |name: &str| {
        let typed = if t.role == "document" { "" } else { &t.text };
        i18n::ask_key(name, &quoted(typed, 40), &place)
    };
    match action {
        Action::Press => (security || press_asks(t, shell, own, web))
            .then(|| i18n::ask_press(&quoted(&t.name, 40), &place)),
        Action::Write { replace, text } => {
            let lines = text.contains(|c: char| c.is_control() && c != '\t');
            let text = quoted(text, 40);
            let name = quoted(&t.name, 30);
            if *replace && !own && t.text.chars().count() > REPLACE_MAX {
                Some(i18n::ask_replace(&text, &place))
            // In the address bar the new text is not there yet, so it cannot be judged.
            } else if lines && !t.multiline && (own || sends()) {
                Some(i18n::ask_lines(&text, &name, &place))
            } else {
                (security || mentions(&t.name, i18n::RISKY_FIELDS))
                    .then(|| i18n::ask_write(&text, &name, &place))
            }
        }
        // In a list of the shell it starts what is selected.
        Action::Key(Key::Enter) if shell && !field && !matches!(t.role, "row" | "cell") => {
            Some(ask_key("Enter"))
        }
        // On a button it is a press, on a file it opens all that are selected.
        Action::Key(Key::Enter) if !field => {
            let others = t.file_types.iter().skip(1).any(|kind| file_runs(kind, ""));
            // A press only switches these, but Enter can submit the form around them.
            let submits = (last_page || access_page)
                && (t.toggle || matches!(t.role, "checkbox" | "radio" | "slider"));
            (security || others || submits || press_asks(t, shell, own, web))
                .then(|| ask_key("Enter"))
        }
        Action::Key(Key::Enter) => sends().then(|| ask_key("Enter")),
        Action::Key(key) => {
            // An arrow key chooses the next value at once, also who gets access. Delete removes a file
            // or a mail.
            let access = matches!(t.role, "combobox" | "radio" | "slider")
                && !mentions(&t.name, i18n::SEARCH_FIELDS)
                && ([&t.name, &t.text]
                    .iter()
                    .any(|n| mentions(n, i18n::SENSITIVE))
                    || access_page);
            let asks = (security || access) && !matches!(key, Key::Tab | Key::Escape)
                || *key == Key::Delete && !field;
            let name = KEYS.iter().find(|(_, k)| k == key).map_or("", |(n, _)| n);
            asks.then(|| ask_key(name))
        }
    }
}

/// See `question`. `own`: in the browser itself, `web`: on a web page.
fn press_asks(t: &Target, shell: bool, own: bool, web: bool) -> bool {
    let item = matches!(t.role, "link" | "row" | "cell");
    let explorer = t.window.app.eq_ignore_ascii_case(EXPLORER);
    if explorer && item {
        // The name of a file says nothing about what it does: a program can be called "Cancel". A
        // link there has no type of its own.
        let kind = t.file_types.first().map_or("", String::as_str);
        return t.role == "link" || file_runs(kind, &t.name);
    }
    // Opening a list, choosing a tab and entering a field change nothing by themselves.
    if matches!(t.role, "tab" | "field" | "combobox" | "document")
        || is_one_of(&t.name, i18n::QUIET)
    {
        return false;
    }
    let name = t.name.to_lowercase();
    let app = t.window.app.to_lowercase();
    let signs_in = t.addresses().any(signs);
    let last_page = signs_in || t.addresses().any(pays);
    let access_page = t.addresses().any(gives_access);
    if web
        && (is_one_of(&name, i18n::FROM_BASKET)
            || !last_page
                && (!access_page && is_one_of(&name, i18n::COOKIES)
                    || is_one_of(&name, i18n::FROM_BASKET_OR_TRASH) && shows_basket(t)))
    {
        return false;
    }
    // A long link is the title of an article or a product.
    let title = item && !last_page && words(&name).len() > 5;
    let has = |stems: &[&str]| !title && mentions(&name, stems);
    let first = |stems: &[&str]| !title && words(&name).first().is_some_and(|w| stems.contains(w));
    let switch = t.toggle || t.role == "checkbox";
    let changes = switch || has(i18n::CHANGES) || has(i18n::OPENS) && !has(i18n::PLACES_TO_LOOK);
    let store = app.starts_with("winstore") || t.window.title == "Microsoft Store";
    // Opens what is selected, also a program.
    let opens_files = explorer
        && has(i18n::OPEN)
        && (t.file_types.is_empty() || t.file_types.iter().any(|kind| file_runs(kind, "")));
    let starts = runs(&name, web)
        || shell && (launcher::refused(&name) || has(i18n::TERMINALS) || has(i18n::FORMATS))
        || opens_files
        || store && has(i18n::GETS)
        // The name of a download is not on its button.
        || own
            && (has(i18n::FILES)
                || t.page.as_deref().is_some_and(|p| p.contains("://downloads")));
    starts
        || has(i18n::RISKY)
        || first(i18n::RISKY_FIRST)
        || is_one_of(&name, i18n::RISKY_NAMES)
        || !web && is_one_of(&name, i18n::TO_TRASH)
        || has(i18n::CLEARS) && !has(i18n::FILTERS) && !(web && has(i18n::BASKETS))
        // It publishes, but in a mail it only opens a draft.
        || web && has(i18n::REPLIES) && !t.page.as_deref().is_some_and(is_mail)
        || has(i18n::NOT) && has(i18n::SAVES)
        // On the web a bare "Accept" is about cookies.
        || has(i18n::AGREES) && (!web || has(i18n::SENSITIVE))
        // It can overwrite or drop a file.
        || t.dialog && !t.browser && is_one_of(&name, i18n::ANSWERS)
        || changes && has(i18n::SENSITIVE)
        || changes && access_page
        // At a checkout or a sign-in a name that tells nothing can be the last step.
        || last_page && {
            let onward = has(i18n::ONWARD);
            // "Use this card and place order"
            let orders = has(&["place$"])
                || words(&name)
                    .last()
                    .is_some_and(|w| i18n::RISKY_FIRST.contains(w));
            let saves = is_one_of(&name, i18n::STEPS)
                || matches!(name.trim(), "+" | "-" | "−" | "–");
            let chooses = switch
                || t.role == "radio"
                || !orders && (onward || has(i18n::SELECTS) || saves && !signs_in);
            onward && signs_in || name.trim().is_empty() || !item && !chooses
        }
}

/// Whether opening a file can run code, by the type Explorer tells: an unknown one can. Without a type
/// by its name: Explorer can hide the ending of a program, so a name without one asks. The end of
/// "Setup 120.0" is none.
fn file_runs(kind: &str, name: &str) -> bool {
    if runs(name, false) {
        return true;
    }
    if !kind.trim().is_empty() {
        return !is_one_of(kind, i18n::DISKS)
            && (mentions(kind, i18n::PROGRAM_TYPES) || !mentions(kind, i18n::QUIET_TYPES));
    }
    let document = name.rsplit_once('.').is_some_and(|(_, end)| {
        (1..=5).contains(&end.len())
            && end.chars().all(char::is_alphanumeric)
            && end.contains(char::is_alphabetic)
    });
    !document
}

/// Whether the path of the document with the control is that of a basket, and not of a trash. Not so if
/// it cannot be read.
fn shows_basket(t: &Target) -> bool {
    let url = t.frames.first().or(t.page.as_ref());
    url.and_then(|url| parts(url.split(['?', '#']).next()?))
        .is_some_and(|parts| {
            parts
                .iter()
                .any(|p| i18n::BASKET_PAGES.contains(&&*stem(p).to_lowercase()))
                && !parts.iter().any(|p| contains(p, i18n::TRASH_PAGES))
        })
}

/// A site for mail: there "Reply" only opens a draft, elsewhere it can publish.
fn is_mail(url: &str) -> bool {
    let host = address(url).map_or("", |(_, host)| host).to_lowercase();
    i18n::MAIL_HOSTS.iter().any(|h| host.starts_with(h))
}

/// Whether opening the address does by itself what asks as a press: deleting, sending, a download.
fn address_asks(url: &str) -> bool {
    acts(url) || address_has(url, |part| runs(part, true))
}

/// The same for the text of an address bar.
fn opens_with_consequences(text: &str) -> bool {
    // Browsers ignore the case of the scheme.
    let (scheme, rest) = text.trim().split_once(':').unwrap_or(("", text.trim()));
    let web = ["http", "https"]
        .iter()
        .any(|s| scheme.eq_ignore_ascii_case(s));
    // `file:`, `ms-settings:` or `C:\`, but neither `localhost:80` nor "rust: traits".
    let other = !web
        && !scheme.is_empty()
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
        && (i18n::SCRIPT_SCHEMES.contains(&scheme.to_lowercase().as_str())
            || !rest.starts_with(|c: char| c.is_whitespace() || c.is_ascii_digit()));
    let url = if web {
        format!("https://{}", rest.trim_start_matches(['/', '\\']))
    } else {
        format!("https://{}", text.trim())
    };
    // With a space in the host it is a search.
    let search = address(&url).is_none_or(|(_, host)| host.contains(' '));
    other || text.trim().starts_with('\\') || !search && address_asks(&url)
}

/// The question before an address is opened. The core asks it (`workers/ask.rs`): the address it opens
/// is then the one the user read. The host stands alone: a long address must not hide it.
/// `launcher::allowed` has checked its form. `unnamed`: whether the user must be asked about a host.
pub fn question_open(target: &str, unnamed: impl Fn(&str) -> bool) -> Option<String> {
    let (_, host) = address(target)?; // else an app name
    (unnamed(host) || address_asks(target))
        .then(|| i18n::ask_open(&host_end(without_port(host)), &quoted(target, 70)))
}

/// A port can be as long as one likes and would push the host out of the question.
fn without_port(host: &str) -> &str {
    match host.find(']') {
        Some(end) => &host[..=end],
        None => host.split(':').next().unwrap_or_default(),
    }
}

/// Where the text of a link or a field leads.
enum Leads {
    /// `host` without its port.
    Site { host: String, url: String },
    /// An address that `launcher::allowed` refuses: browsers can read its host in another way.
    Refused,
    /// Several words, a search, another scheme, a network path or several addresses.
    Unknown,
}

fn leads(text: &str) -> Leads {
    let text = text.trim();
    let (web, rest) = match text.split_once(':') {
        Some((s, rest)) if s.eq_ignore_ascii_case("http") || s.eq_ignore_ascii_case("https") => {
            (true, rest.trim_start_matches(['/', '\\']))
        }
        _ => (false, text),
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let name = without_port(host);
    let port = host[name.len()..].trim_start_matches(':');
    let number = port.chars().all(|c| c.is_ascii_digit());
    if !web {
        // `view-source:` or `C:\`, but not `user:password@host`.
        let scheme = !number && !host.contains('@');
        let plain = !host.contains(['.', '@']) || host.contains(char::is_whitespace);
        if scheme || plain || host.starts_with(['\\', '"']) {
            return Leads::Unknown;
        }
    }
    if rest.contains(char::is_whitespace) {
        return Leads::Unknown;
    }
    let url = format!("https://{rest}");
    if !number || !launcher::allowed(&url) {
        return Leads::Refused;
    }
    let host = name.to_string();
    Leads::Site { host, url }
}

/// The question about a text in the address bar that is no site. It shows only words in which nothing
/// looks like a host.
fn ask_typed(text: &str, place: &str) -> String {
    let text = text.replace(invisible, "");
    let text = text.trim();
    let (scheme, rest) = text.split_once(':').unwrap_or_default();
    let plain = |c: char| c.is_ascii_alphanumeric() || "+-".contains(c);
    // Not "localhost:80".
    let open = !rest.is_empty() && !rest.starts_with(|c: char| c.is_whitespace() || c.is_numeric());
    let scheme = (open && !scheme.is_empty() && scheme.chars().all(plain)).then_some(scheme);
    // The drive of a path.
    let file = |s: &str| s.len() == 1 || s.eq_ignore_ascii_case("file");
    if text.starts_with("\\\\") || scheme.is_some_and(file) {
        return i18n::ask_file(place);
    }
    if let Some(scheme) = scheme {
        return i18n::ask_scheme(&quoted(scheme, 20), place);
    }
    let letters: Vec<char> = text.chars().collect();
    let dotted = letters.windows(3).any(|w| {
        w[0].is_alphanumeric()
            && ".\u{b7}\u{2024}\u{3002}\u{fe52}\u{ff0e}\u{ff61}".contains(w[1])
            && w[2].is_alphabetic()
    });
    let host = dotted || text.contains('@') || !ask::hosts(text).is_empty();
    let first = text.split_whitespace().next().unwrap_or_default();
    // A browser can take a single word for a computer: "localhost", "2130706433".
    let word = first.chars().all(char::is_alphanumeric)
        && first.starts_with(char::is_alphabetic)
        && !first.eq_ignore_ascii_case("localhost");
    let words = first.len() < text.len() && !first.trim_end_matches(':').contains(['/', '\\', ':']);
    if !host && (word || words) {
        i18n::ask_search(&quoted(text, 70), place)
    } else {
        i18n::ask_unchecked(place)
    }
}

/// In any program: a file dialog opens an address too.
fn holds_address(text: &str) -> bool {
    let text = text
        .replace(invisible, "")
        .replace('/', "\\")
        .to_lowercase();
    let starts = ["\\\\", "http:", "https:", "file:", "ftp:"];
    text.contains(":\\\\")
        || text
            .split(|c: char| c.is_whitespace() || "\"'<>|;,".contains(c))
            .any(|word| starts.iter().any(|s| word.starts_with(s)))
}

/// What a field holds after a write.
fn written(t: &Target, text: &str, replace: bool) -> String {
    let before = if replace { "" } else { &t.text };
    format!("{before}{text}")
}

/// Whether a field outside of a page holds an address. A host alone, or in front of a `\`, counts only
/// where the name of the field speaks of an address: "a.docx" and "my.folder\a.docx" look the same.
fn names_site(field: &str, text: &str) -> bool {
    let site = |host: &str| ask::site(host).is_some();
    let named = mentions(field, i18n::ADDRESS_FIELDS);
    text.replace(invisible, "")
        .to_lowercase()
        .split(|c: char| c.is_whitespace() || "\"'<>|;,".contains(c))
        .any(|word| {
            let host = word.split(['/', '\\']).next().unwrap_or_default();
            let path = word[host.len()..].starts_with('/');
            site(host) && (path || named || word.starts_with("www."))
        })
}

/// Whether the file is shown by a browser as a page, by the type Explorer tells or its name.
fn is_page(kind: &str, name: &str) -> bool {
    let end = name.trim().rsplit_once('.').map(|(_, end)| end);
    // "Office Open XML Document" is a text.
    let xml = mentions(kind, &["xml"]) && !mentions(kind, &["open$"]);
    end.is_some_and(|end| PAGES.contains(&&*end.to_lowercase()))
        || xml
        || mentions(kind, i18n::PAGE_TYPES)
}

/// How the question about a site goes together with the one of `question`.
#[derive(Debug, PartialEq)]
enum Beside {
    Instead,
    Also,
    /// Only if there is no other: that one names the control too.
    Alone,
}

/// What an action opens in a job with text from the web.
enum Opening {
    /// An empty host cannot be told.
    Asks {
        host: String,
        question: String,
        beside: Beside,
    },
    Refused,
}

/// `None`: it opens nothing, as far as the hands can see: a button of a page can lead anywhere.
fn opens(t: &Target, action: &Action) -> Option<Opening> {
    let (place, name) = (t.place(), quoted(&t.name, 40));
    let unknown = |question, beside| Opening::Asks {
        host: String::new(),
        question,
        beside,
    };
    let site = |host: String, url: &str, beside| Opening::Asks {
        question: i18n::ask_open(&host_end(&host), &quoted(url, 70)),
        host,
        beside,
    };
    // The text itself is not shown: its beginning can look like another site.
    let unchecked = |beside| unknown(i18n::ask_unchecked(&place), beside);
    let outside = !t.in_page();
    let address =
        |(name, text): &(String, String)| holds_address(text) || outside && names_site(name, text);
    // Enter can also send the text, so another question stays. A second `//` can begin another address.
    let field_leads = |text: &str| match leads(text) {
        Leads::Site { host, url } if url.replace('\\', "/").matches("//").count() == 1 => {
            site(host, &url, Beside::Also)
        }
        Leads::Refused if outside => Opening::Refused,
        _ => unchecked(Beside::Also),
    };
    let entry = matches!(t.role, "field" | "combobox");
    let enter = match action {
        // A button next to the field can open it.
        Action::Write { text, replace } => {
            let value = (t.name.clone(), written(t, text, *replace));
            return (outside && !t.multiline && address(&value)).then(|| field_leads(&value.1));
        }
        Action::Press if entry => return None,
        Action::Press => false,
        Action::Key(Key::Enter) => true,
        Action::Key(_) => return None,
    };
    if entry && t.in_bars() {
        return Some(match leads(&t.text) {
            Leads::Site { host, url } => site(host, &url, Beside::Instead),
            Leads::Refused => Opening::Refused,
            Leads::Unknown => unknown(ask_typed(&t.text, &place), Beside::Instead),
        });
    }
    // Keys can have changed the fields since they were written.
    let mut addresses: Vec<&str> = Vec::new();
    let own = (t.name.clone(), t.text.clone());
    if entry && !t.multiline && address(&own) {
        addresses.push(&t.text);
    }
    let picks = ["tab", "checkbox", "radio", "slider"];
    let closes = !entry && is_one_of(&t.name, i18n::QUIET);
    if !closes && (enter || !picks.contains(&t.role) && !matches!(t.role, "row" | "cell")) {
        addresses.extend(t.fields.iter().filter(|f| address(f)).map(|f| &*f.1));
    }
    // A list and the field in it have the same text.
    addresses.dedup();
    match addresses[..] {
        [] if entry => return None,
        [] => {}
        [text] => return Some(field_leads(text)),
        _ => return Some(unchecked(Beside::Also)),
    }
    if let Some(link) = &t.link {
        return Some(match leads(link) {
            Leads::Site { host, url } => site(host, &url, Beside::Also),
            _ => unknown(i18n::ask_link(&name, &place), Beside::Alone),
        });
    }
    if t.window.app.eq_ignore_ascii_case(EXPLORER) {
        let item = matches!(t.role, "row" | "cell");
        let kind = t.file_types.first().map_or("", String::as_str);
        // Enter and "Open" open all that are selected.
        let all = enter || !item && mentions(&t.name, i18n::OPEN);
        let page = item && is_page(kind, &t.name)
            || all && t.file_types.iter().any(|kind| is_page(kind, ""));
        return page.then(|| unknown(i18n::ask_page(&name, &place), Beside::Alone));
    }
    // A bookmark, a suggestion or "Home" does not tell its address.
    let stays = picks.contains(&t.role)
        || matches!(t.role, "document" | "window")
        || is_one_of(&t.name, i18n::QUIET)
        || is_one_of(&t.name, i18n::NEW_TAB);
    (t.in_bars() && !stays).then(|| unknown(i18n::ask_press(&name, &place), Beside::Alone))
}

/// One line of at most `max` characters.
fn clip(text: &str, max: usize) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= max {
        return line;
    }
    line.chars().take(max - 1).chain(['…']).collect()
}

/// Characters that cannot be seen, hide text or turn its direction around.
pub fn invisible(c: char) -> bool {
    matches!(c, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}')
        || matches!(c, '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{e0000}'..='\u{e007f}')
        || c.is_control() && !c.is_whitespace()
}

/// Foreign text for a question: it can neither close the quotes around it nor hide or turn around
/// what follows.
fn quoted(text: &str, max: usize) -> String {
    let safe = |c: char| match c {
        '«' | '»' | '"' | '“' | '”' | '„' | '‟' | '‹' | '›' => None,
        c if invisible(c) => None,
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

/// The windows that have opened or changed since a start of `target`: those of the started app, and
/// the others. Those can be right too: the window of `calc` belongs to `applicationframehost`.
fn changed(before: &[Window], now: &[Window], target: &str) -> (Vec<Window>, Vec<Window>) {
    let page = target.contains("://");
    let app = launcher::app_name(target);
    let own = |w: &Window| {
        let name = w.app.to_lowercase();
        if page {
            BROWSERS.contains(&name.as_str())
        } else {
            name == app
        }
    };
    let found = now
        .iter()
        .filter(|w| match before.iter().find(|b| b.id == w.id) {
            None => true,
            Some(b) => {
                w.front && !b.front
                || b.minimized && !w.minimized
                // A new tab. Other apps change their titles all the time.
                || w.title != b.title && (own(w) || page && w.browser)
            }
        });
    found.cloned().partition(own)
}

/// A start whose window is still awaited.
struct Wait {
    target: String,
    /// The windows before the start. `None`: they cannot be listed here.
    before: Option<Vec<Window>>,
    /// The new or changed windows of the started app.
    found: Vec<Window>,
    /// When `found` last changed.
    since: Instant,
    end: Instant,
}

struct Hands<D, A, O> {
    desktop: Result<D, String>,
    ask: A,
    open: O,
    /// Asks the core for an earlier no in this job: these hands can have been started anew.
    may_act: fn() -> Reply,
    /// Asks the core whether the user must be asked before this host: `Yes` or `Ask`.
    site: fn(&str) -> Reply,
    /// Tells the core that the user has allowed a whole action on this host.
    allow: fn(&str) -> Reply,
    /// The user said no, or did not answer: this job may only look from now on.
    declined: bool,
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
        if let Action::Write { text, replace } = action
            && text.contains(|c: char| c.is_control() && c != '\t')
            && !target.multiline
            && (target.in_bars() || {
                let value = written(&target, text, *replace);
                holds_address(&value) || !target.in_page() && names_site(&target.name, &value)
            })
        {
            // The line break can act like Enter, and nobody has seen the address yet.
            match (self.site)("") {
                Reply::Ask => return Err(NO_LINES.into()),
                reply => self.allowed(reply)?,
            }
        }
        let mut questions = Vec::from_iter(question(&target, action));
        let mut asked_host = String::new();
        match opens(&target, action) {
            None => {}
            Some(Opening::Refused) => match (self.site)("") {
                Reply::Ask => return Err(NOT_PLAIN.into()),
                reply => self.allowed(reply)?,
            },
            Some(Opening::Asks {
                host,
                question,
                beside,
            }) => match (self.site)(&host) {
                Reply::Ask if beside == Beside::Alone && !questions.is_empty() => {}
                Reply::Ask => {
                    if beside == Beside::Instead {
                        questions.clear();
                    }
                    questions.insert(0, question);
                    asked_host = host;
                }
                reply => self.allowed(reply)?,
            },
        }
        for question in &questions {
            let reply = (self.ask)(question);
            self.allowed(reply)?;
        }
        if !questions.is_empty() {
            // The permission is for the control the user read about, not for what it became since.
            if !self.desktop()?.target(number)?.same(&target) {
                return Err("the control has changed: look at the window again".into());
            }
        }
        if !asked_host.is_empty() {
            // Without an answer it only asks again.
            let _ = (self.allow)(&asked_host);
        }
        let desktop = self.desktop()?;
        match action {
            Action::Press => desktop.press(number)?,
            Action::Write { text, replace } => desktop.write(number, text, *replace)?,
            Action::Key(key) => desktop.key(number, *key)?,
        }
        std::thread::sleep(Duration::from_millis(250));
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

    /// After a no the job may only look.
    fn may_act(&mut self) -> Result<(), String> {
        let reply = if self.declined {
            Reply::No
        } else {
            (self.may_act)()
        };
        self.allowed(reply)
    }

    /// `open_app`: starts the target. `opened` has the answer once its window is there.
    fn start(&mut self, args: &Value) -> Result<Wait, String> {
        self.may_act()?;
        let target = args["target"].as_str().unwrap_or_default();
        if !launcher::allowed(target) {
            return Err("refused: only an ordinary app name or an http(s) address \
                 (its host in ASCII, as xn--)"
                .into());
        }
        let before = self.windows().ok();
        match (self.open)(target) {
            Reply::Late => return Err(LATE.into()),
            Reply::Failed => return Err("not found".into()),
            reply => self.allowed(reply)?,
        }
        let now = Instant::now();
        Ok(Wait {
            target: target.into(),
            before,
            found: Vec::new(),
            since: now,
            end: now + WAIT,
        })
    }

    /// The answer to a start, or `None` while its window is awaited.
    fn opened(&mut self, wait: &mut Wait) -> Option<Value> {
        let windows = self.windows().ok();
        let (Some(before), Some(now)) = (&wait.before, windows) else {
            return Some(text("started. Do not start it again"));
        };
        let (found, others) = changed(before, &now, &wait.target);
        if found != wait.found {
            wait.found = found;
            wait.since = Instant::now();
        }
        let settled = !wait.found.is_empty() && wait.since.elapsed() >= SETTLED;
        if !settled && Instant::now() < wait.end {
            return None;
        }
        let mut answer = if !wait.found.is_empty() {
            format!(
                "started. New or changed windows of it:\n{}\nThis can be a splash screen: if it \
                 closes, call windows. Do not start it again",
                list(&wait.found)
            )
        } else if others.is_empty() {
            format!(
                "started, but no window has appeared or changed yet. Do not start it again: \
                 check windows. Open now:\n{}",
                list(&now)
            )
        } else {
            "started, but no window under its name has appeared or changed yet. Do not start it \
             again: if it is none of these, check windows"
                .into()
        };
        if !others.is_empty() {
            answer += &format!(
                "\nother windows that changed, may be unrelated:\n{}",
                list(&others)
            );
        }
        Some(text(answer))
    }

    fn call(&mut self, name: &str, args: &Value) -> Answer {
        let looks = matches!(name, "windows" | "look" | "picture" | "scroll");
        if !looks {
            self.may_act()?;
        }
        match name {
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
                return Some(tool_result(id, self.call(name, &params["arguments"])));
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

fn tool_result(id: &Value, answer: Answer) -> Value {
    let result = match answer {
        Ok(content) => json!({ "content": [content], "isError": false }),
        Err(e) => json!({ "content": [text(e)], "isError": true }),
    };
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

const NO_LINES: &str = "refused: write the address without a line break, then press enter with key";

const NOT_PLAIN: &str = "refused: write a plain http(s) address without a user name or %, \
     its host in ASCII (as xn--)";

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
            "Start an app by its executable name (notepad, chrome, calc) or open an http(s) page in the default browser. Waits up to 3 s and names the window. No paths, no arguments, no shells or system tools.",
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
        site: ask::site_reply,
        allow: ask::allow,
        declined: false,
    };
    let (tx, lines) = channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            if line.is_err() || line.is_ok_and(|l| tx.send(l).is_err()) {
                return;
            }
        }
    });
    let mut stdout = std::io::stdout().lock();
    run(&mut hands, &lines, |reply| {
        writeln!(stdout, "{reply}")
            .and_then(|()| stdout.flush())
            .is_ok()
    });
}

/// Answers requests until they end or `send` fails. While a start waits for its window, other
/// requests go on; the next start comes after it, or its window would count for the first one.
fn run<D: Desktop, A: FnMut(&str) -> Reply, O: FnMut(&str) -> Reply>(
    hands: &mut Hands<D, A, O>,
    lines: &Receiver<String>,
    mut send: impl FnMut(Value) -> bool,
) {
    let mut waiting: Option<(Value, Wait)> = None;
    let mut starts: VecDeque<Value> = VecDeque::new();
    loop {
        let next = if waiting.is_some() {
            lines.recv_timeout(POLL)
        } else if let Some(start) = starts.pop_front() {
            Ok(start.to_string())
        } else {
            lines.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
        let request = match next {
            Ok(line) => serde_json::from_str::<Value>(&line).ok(),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let mut replies = Vec::new();
        if let Some(request) = request {
            let params = &request["params"];
            let starts_app = request["method"] == "tools/call" && params["name"] == "open_app";
            match request.get("id") {
                Some(_) if starts_app && waiting.is_some() => starts.push_back(request),
                Some(id) if starts_app => match hands.start(&params["arguments"]) {
                    Ok(wait) => waiting = Some((id.clone(), wait)),
                    Err(e) => replies.push(tool_result(id, Err(e))),
                },
                _ => replies.extend(hands.answer(&request)),
            }
        }
        if let Some((id, wait)) = &mut waiting
            && let Some(opened) = hands.opened(wait)
        {
            replies.push(tool_result(id, Ok(opened)));
            waiting = None;
        }
        if !replies.into_iter().all(&mut send) {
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
                front: false,
                browser: true,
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
            link: None,
            fields: Vec::new(),
            file_types: Vec::new(),
        }
    }

    fn asks(t: &Target, action: Action) -> bool {
        question(t, &action).is_some()
    }

    fn on(page: &str, role: &'static str, name: &str) -> Target {
        let mut t = target(role, name);
        t.page = Some(page.into());
        t
    }

    /// In a program without pages.
    fn native(app: &str, role: &'static str, name: &str) -> Target {
        let mut t = target(role, name);
        (t.browser, t.page, t.window.app) = (false, None, app.into());
        t
    }

    #[test]
    fn hands_ask_before_risky_presses() {
        for list in [i18n::RISKY, i18n::RISKY_FIRST, i18n::RISKY_NAMES] {
            for word in list {
                let name = word.trim_end_matches('$').to_uppercase();
                for role in ["button", "menuitem", "link"] {
                    assert!(asks(&target(role, &name), Action::Press), "{role} {name}");
                }
            }
        }
        for (names, asked) in [(i18n::sample::ASKS, true), (i18n::sample::SILENT, false)] {
            for name in names {
                for dialog in [false, true] {
                    let mut t = target("button", name);
                    t.dialog = dialog;
                    assert_eq!(asks(&t, Action::Press), asked, "{name}");
                }
            }
        }
        // Titles.
        for name in [
            "How to delete a file in Windows 11",
            "Phone case, order now and get one free",
            "Vue.js",
            "Nature reserve",
        ] {
            assert!(!asks(&target("link", name), Action::Press), "{name}");
        }
        let mut t = target("checkbox", "Dark mode");
        assert!(!asks(&t, Action::Press));
        t.name = "Two-factor authentication".into();
        assert!(asks(&t, Action::Press));
        assert!(!asks(&target("tab", "Delete"), Action::Press));
        // Elsewhere than on the web it is no question about cookies, and an answer can cost a file.
        assert!(asks(&native("setup", "button", "Accept"), Action::Press));
        for name in i18n::ANSWERS {
            let mut t = native("notepad", "button", name);
            t.dialog = true;
            assert!(asks(&t, Action::Press), "{name}");
        }
    }

    #[test]
    fn hands_ask_at_a_checkout_and_a_sign_in() {
        let shop = "https://shop.example/";
        for (page, asked) in [
            ("checkout/step-2", true),
            ("index.php?route=checkout/confirm", true),
            ("?a=1#/payment", true),
            ("%2563heckout", true),
            ("gp/buy/spc", true),
            ("ap/signin?x=1", true),
            ("login/oauth/authorize", true),
            ("login.php", true),
            ("wp-login.php?x=1", true),
            ("log-in", true),
            ("anmelden", true),
            ("kasse.html", true),
            ("list?order=asc", false),
            ("s?k=checkout", false),
            ("shop/buy-iphone", false),
            ("security/news", false),
            ("cart", false),
        ] {
            let page = format!("{shop}{page}");
            for name in ["Looks good", "Checkout", ""] {
                let t = on(&page, "button", name);
                assert_eq!(asks(&t, Action::Press), asked, "{page} {name}");
            }
            let t = on(&page, "field", "Name");
            assert_eq!(asks(&t, Action::Key(Key::Enter)), asked, "{page}");
            assert!(!asks(&on(&page, "button", "Back"), Action::Press));
            assert!(!asks(&on(&page, "link", "Help"), Action::Press));
            assert!(!asks(&on(&page, "radio", "Express"), Action::Press));
        }
        for (page, asked) in [
            ("https://shop.example/checkout", false),
            ("https://www.paypal.com/checkoutnow", true),
            ("https://accounts.example/oauth/x", true),
            ("https://shop.example/login.php", true),
            ("https://login.live.com/oauth20_authorize.srf?id=1", true),
            ("https://passport.yandex.ru/auth", true),
            ("https://shop.example/passport", false),
        ] {
            for role in ["button", "link"] {
                for name in i18n::sample::NEXT {
                    let t = on(page, role, name);
                    assert_eq!(asks(&t, Action::Press), asked, "{page} {role} {name}");
                }
            }
        }
        // One question for the whole order: these do not buy, unless something says so.
        let press = |page: &str, name: &str, dialog| {
            let mut t = on(&format!("{shop}{page}"), "button", name);
            t.dialog = dialog;
            asks(&t, Action::Press)
        };
        for name in i18n::sample::STEPS {
            assert!(!press("checkout/address", name, false), "{name}");
        }
        for ok in ["OK", i18n::sample::OK] {
            for dialog in [false, true] {
                assert!(press("checkout/address", ok, dialog), "it can pay");
            }
        }
        for name in i18n::sample::LAST_STEPS {
            for page in ["checkout/address", "checkout/payment"] {
                assert!(press(page, name, false), "{page} {name}");
            }
        }
        for name in ["Save", "+", "OK"] {
            assert!(press("password", name, false), "{name}");
        }
        for name in i18n::COOKIES {
            assert!(!press("news", name, true) && press("checkout", name, false));
            assert!(press("settings/access", name, false), "{name}");
            assert!(asks(&native("setup", "button", name), Action::Press));
        }
        let long = "Pay now with the card that ends in 1234";
        for (page, asked) in [("checkout", true), ("news", false)] {
            let t = on(&format!("{shop}{page}"), "link", long);
            assert_eq!(asks(&t, Action::Press), asked, "{page}");
        }
        let mut t = target("button", "Go");
        t.frames = vec!["https://js.stripe.com/v3/elements-inner.html".into()];
        assert!(asks(&t, Action::Press));
        for (page, name, asked) in [
            ("settings/tokens", "Save", true),
            ("settings/keys", "Add", true),
            ("settings/tokens", "Close", false),
            ("settings/profile", "Save", false),
            ("phone-cases", "Add to basket", false),
        ] {
            let t = on(&format!("{shop}{page}"), "button", name);
            assert_eq!(asks(&t, Action::Press), asked, "{page} {name}");
        }
    }

    /// The controls that a press only switches.
    fn choices(page: &str, name: &str) -> [Target; 4] {
        ["checkbox", "radio", "slider", "button"].map(|role| {
            let mut t = on(page, role, name);
            t.toggle = matches!(role, "checkbox" | "button");
            t
        })
    }

    #[test]
    fn hands_ask_before_enter_on_a_choice_that_submits() {
        let enter = || Action::Key(Key::Enter);
        for name in ["Gift", "Delivery", "No thanks", ""] {
            for page in ["checkout/step-2", "payment", "login.php"] {
                for t in choices(&format!("https://shop.example/{page}"), name) {
                    assert!(asks(&t, enter()), "{page} {} {name}", t.role);
                }
            }
            for mut t in choices("https://shop.example/", name) {
                t.frames = vec!["https://js.stripe.com/v3/elements-inner.html".into()];
                assert!(asks(&t, enter()), "frame {} {name}", t.role);
            }
        }
        // So it does on a page that gives access.
        for page in ["settings/members", "settings/tokens"] {
            let page = format!("https://shop.example/{page}");
            for t in choices(&page, "Weekly") {
                assert!(asks(&t, enter()), "{page} {}", t.role);
            }
            // Also from a text field, but a search only searches.
            let line = || Action::Write {
                text: "a\n",
                replace: false,
            };
            for (role, name, asked) in [
                ("field", "Name", true),
                ("combobox", "Level", true),
                ("field", "Search", false),
                ("field", "Search members", false),
                ("field", "Search or invite by email", true),
                ("field", "Find people to add", true),
            ] {
                let t = on(&page, role, name);
                assert_eq!(asks(&t, enter()), asked, "{page} {name}");
                assert_eq!(asks(&t, line()), asked, "{page} {name}");
            }
        }
    }

    #[test]
    fn hands_let_a_choice_pass_without_a_question() {
        for page in ["checkout/step-2", "payment", "login.php"] {
            let page = format!("https://shop.example/{page}");
            for name in ["Gift", "Express", "Remember me"] {
                for t in choices(&page, name) {
                    assert!(t.role == "slider" || !asks(&t, Action::Press), "{name}");
                }
            }
            let t = on(&page, "radio", "Express");
            for key in [Key::Tab, Key::Up, Key::Down, Key::Left, Key::Right] {
                assert!(!asks(&t, Action::Key(key)), "{page} {key:?}");
            }
        }
        for page in ["settings/members", "settings/tokens"] {
            let t = on(&format!("https://shop.example/{page}"), "radio", "Weekly");
            assert!(!asks(&t, Action::Press), "{page}");
        }
        for page in ["cart", "s?k=usb+cable", "news", ""] {
            for t in choices(&format!("https://shop.example/{page}"), "Gift") {
                assert!(!asks(&t, Action::Key(Key::Enter)), "{page} {}", t.role);
            }
        }
    }

    #[test]
    fn hands_ask_before_a_choice_of_access() {
        for text in i18n::sample::ACCESS {
            let mut t = target("combobox", "Link");
            t.text = (*text).into();
            assert!(asks(&t, Action::Key(Key::Down)), "{text}");
            assert!(!asks(&t, Action::Key(Key::Tab)));
            assert!(asks(&target("row", text), Action::Press), "{text}");
        }
        let mut t = on("https://shop.example/settings/members", "combobox", "Level");
        assert!(asks(&t, Action::Key(Key::Down)));
        t.page = Some("https://shop.example/".into());
        assert!(!asks(&t, Action::Key(Key::Down)));
        t.name = "Search users".into();
        assert!(!asks(&t, Action::Key(Key::Down)));
    }

    #[test]
    fn hands_tell_a_basket_from_the_trash() {
        for name in i18n::FROM_BASKET_OR_TRASH {
            for (page, asked) in [
                ("cart", false),
                ("gp/Cart/view.html?ref=1", false),
                ("basket.php", false),
                ("warenkorb", false),
                ("einkaufswagen/#x", false),
                ("trash", true),
                ("trash?dir=/cart", true),
                ("trash#/cart", true),
                ("trash/cart", true),
                ("cart/Trashbin.php", true),
                ("recycle-bin/basket", true),
                ("papierkorb/warenkorb", true),
                ("cartoons", true),
                ("cart/%2525252525252F", true),
                ("cart/checkout", true),
                ("login/cart", true),
            ] {
                let t = on(&format!("https://shop.example/{page}"), "button", name);
                assert_eq!(asks(&t, Action::Press), asked, "{page} {name}");
            }
            let mut t = target("button", name);
            t.frames = vec!["https://disk.example/trash".into()];
            assert!(asks(&t, Action::Press), "the frame decides");
            assert!(asks(&native("explorer", "button", name), Action::Press));
        }
        for name in i18n::FROM_BASKET {
            for page in ["https://shop.example/", "https://shop.example/trash"] {
                assert!(!asks(&on(page, "button", name), Action::Press), "{name}");
            }
            assert!(asks(&native("shop", "button", name), Action::Press));
        }
        for name in i18n::sample::DELETES {
            assert!(asks(&target("button", name), Action::Press), "{name}");
        }
    }

    #[test]
    fn hands_ask_before_a_reply_that_publishes() {
        for name in i18n::sample::REPLY {
            assert!(asks(&target("button", name), Action::Press), "{name}");
            for mail in [
                "https://mail.google.com/mail/u/0/",
                "https://outlook.live.com/mail/0/",
            ] {
                assert!(!asks(&on(mail, "button", name), Action::Press), "{name}");
            }
        }
        let t = on("https://otvet.mail.ru/question/1", "button", "Reply");
        assert!(asks(&t, Action::Press));
    }

    #[test]
    fn hands_ask_before_risky_keys_and_text() {
        let write = |text, replace| Action::Write { text, replace };
        let mut t = target("field", "Name");
        assert!(!asks(&t, Action::Key(Key::Enter)) && !asks(&t, Action::Key(Key::Delete)));
        assert!(!asks(&t, write("a\n", false)));
        assert!(asks(&target("row", "Letter"), Action::Key(Key::Delete)));
        // Enter on a button is a press.
        assert!(asks(&target("button", "Send"), Action::Key(Key::Enter)));
        assert!(!asks(&target("button", "Bold"), Action::Key(Key::Enter)));
        // A message is sent.
        t.name = "Write a message".into();
        assert!(asks(&t, Action::Key(Key::Enter)) && !asks(&t, write("a\tb", false)));
        for text in ["a\n", "a\rb", "\u{3}"] {
            assert!(asks(&t, write(text, false)), "{text:?}");
        }
        for name in i18n::sample::SENDING_FIELDS {
            t.name = (*name).into();
            assert!(asks(&t, Action::Key(Key::Enter)), "{name}");
        }
        t.name = "Search users".into();
        assert!(!asks(&t, Action::Key(Key::Enter)));
        t.name = "Write a message".into();
        t.multiline = true;
        assert!(!asks(&t, write("a\nb", false)));
        t.name = String::new();
        assert!(asks(&t, Action::Key(Key::Enter)));
        t.name = "Search".into();
        assert!(!asks(&t, Action::Key(Key::Enter)));
        // The search of Windows runs commands.
        let search = native("SearchHost", "field", "Search");
        assert!(asks(&search, Action::Key(Key::Enter)));
        assert!(!asks(
            &native("notepad", "document", "Text"),
            Action::Key(Key::Enter)
        ));
        assert!(asks(&target("field", "Card number"), write("x", false)));
        for role in ["field", "document"] {
            let mut draft = target(role, "Text");
            draft.text = "x".repeat(REPLACE_MAX);
            assert!(!asks(&draft, write("x", true)));
            draft.text.push('x');
            assert!(asks(&draft, write("x", true)) && !asks(&draft, write("x", false)));
        }
    }

    #[test]
    fn hands_ask_before_starting_a_file() {
        for name in ["setup.exe", "«tool.MSI»", "setup.exe-v1.2", "macro.docm"] {
            assert!(asks(&target("link", name), Action::Press), "{name}");
        }
        for (app, name, asked) in [
            ("explorer", "tool.com 12 KB", true),
            ("explorer", "Invoice.pdf.js", true),
            ("explorer", "setup", true),
            ("explorer", "Firefox Setup 120.0", true),
            ("explorer", "setup v1.2", true),
            ("explorer", "OBS-Studio-30.0", true),
            ("explorer", "cancel", true),
            ("explorer", "Zurück", true),
            ("explorer", "song.mp3", false),
            ("explorer", "report.pdf", false),
            ("SearchHost", "Notepad", false),
            ("SearchHost", "cmd /c del x", true),
            ("SearchHost", "Windows PowerShell", true),
            ("notepad", "Letter", false),
        ] {
            assert_eq!(
                asks(&native(app, "row", name), Action::Press),
                asked,
                "{name}"
            );
        }
        let mut t = native("explorer", "row", "tool.msc");
        t.file_types = vec!["Text Document".into()];
        assert!(asks(&t, Action::Press), "the name of a program");
        // Explorer tells the type.
        for (kinds, asked) in [
            (i18n::sample::PROGRAM_FILES, true),
            (i18n::sample::QUIET_FILES, false),
        ] {
            for kind in kinds {
                let mut t = native("explorer", "row", "report.pdf");
                t.file_types = vec![(*kind).into()];
                for name in ["report.pdf", "Cancel", "Delete 2.0"] {
                    t.name = name.into();
                    assert_eq!(asks(&t, Action::Press), asked, "{kind} {name}");
                    assert_eq!(asks(&t, Action::Key(Key::Enter)), asked, "{kind} {name}");
                }
                for name in i18n::sample::OPEN {
                    let mut t = native("explorer", "button", name);
                    assert!(asks(&t, Action::Press), "nothing known");
                    t.file_types = vec![FOLDER.into(), (*kind).into()];
                    assert_eq!(asks(&t, Action::Press), asked, "{kind} {name}");
                }
            }
        }
        // An unknown type, whatever the name. Without a type the name decides.
        for (kind, asked) in [("Add-in", true), ("XYZ File", true), ("", false)] {
            let mut t = native("explorer", "row", "report.pdf");
            t.file_types = vec![kind.into()];
            assert_eq!(asks(&t, Action::Press), asked, "{kind}");
        }
        // Enter opens all selected files, a press only one.
        for (other, asked) in [("Application", true), ("", true), ("Text Document", false)] {
            let mut t = native("explorer", "row", "report.pdf");
            t.file_types = vec!["PDF Document".into(), other.into()];
            assert_eq!(asks(&t, Action::Key(Key::Enter)), asked, "{other}");
            assert!(!asks(&t, Action::Press), "{other}");
        }
        let mut t = native("explorer", "link", "Cancel");
        t.file_types = vec![FOLDER.into()];
        assert!(asks(&t, Action::Press), "the type is of another control");
        // Enter on the list starts what is selected.
        for role in ["group", "button"] {
            let t = native("explorer", role, "Items View");
            assert!(asks(&t, Action::Key(Key::Enter)));
        }
        for name in i18n::sample::GET {
            let store = native("WinStore.App", "button", name);
            assert!(asks(&store, Action::Press), "{name}");
            assert!(!asks(&target("button", name), Action::Press), "{name}");
        }
        for name in i18n::TO_TRASH {
            assert!(asks(&native("explorer", "menuitem", name), Action::Press));
            assert!(!asks(&target("button", name), Action::Press), "a basket");
        }
        // The browser itself: its downloads, prompts and address bar.
        for (page, name, asked) in [
            ("edge://downloads/all", "report", true),
            ("", "Open file", true),
            ("", "Allow", true),
            ("", "Add extension", true),
            ("", "New tab", false),
            ("", "Bookmarks", false),
        ] {
            let t = on(page, "button", name);
            assert_eq!(asks(&t, Action::Press), asked, "{page} {name}");
        }
        let mut bar = on("", "field", "Address and search bar");
        for (text, asked) in [
            ("weather hamburg", false),
            ("rust: traits", false),
            ("localhost:3000", false),
            ("www.amazon.de/s?k=usb", false),
            ("shop.example/delete?id=1", true),
            ("file:///C:/x", true),
            ("C:\\x y\\z", true),
            ("javascript:alert()", true),
            ("ms-settings:privacy", true),
            ("javascript:1;x()", true),
            ("javascript: x()", true),
            ("HTTPS://shop.example/delete?a=b c", true),
            ("https:shop.example/delete", true),
            ("shop.example/delete?a=b c", true),
            ("how to delete a/b", false),
        ] {
            bar.text = text.into();
            assert_eq!(asks(&bar, Action::Key(Key::Enter)), asked, "{text}");
        }
        bar.text = "x".repeat(REPLACE_MAX + 1);
        let write = |text| Action::Write {
            text,
            replace: true,
        };
        assert!(!asks(&bar, write("x")) && asks(&bar, write("x\n")));
    }

    #[test]
    fn hands_ask_before_security_settings() {
        for (title, name, asked) in [
            ("Settings", "Night light", false),
            ("Settings", "Real-time protection", true),
            ("Windows Security", "On", true),
            ("Windows Defender Firewall", "OK", true),
        ] {
            let mut t = native("SystemSettings", "button", name);
            (t.toggle, t.window.title) = (true, title.into());
            assert_eq!(asks(&t, Action::Press), asked, "{name}");
            t.role = "slider";
            assert_eq!(asks(&t, Action::Key(Key::Down)), asked, "{name}");
            t.role = "radio";
            assert_eq!(asks(&t, Action::Press), asked, "{name}");
            assert!(!asks(&t, Action::Key(Key::Tab)));
        }
        // The control panel is in Explorer.
        for (titles, asked) in [(i18n::sample::PANELS, true), (i18n::sample::FOLDERS, false)] {
            for title in titles {
                let mut t = native("explorer", "button", "Up");
                t.window.title = (*title).into();
                assert_eq!(asks(&t, Action::Press), asked, "{title}");
            }
        }
        // So are the dialogs for the access to a file.
        for title in i18n::sample::ACCESS_DIALOGS {
            for name in i18n::sample::APPLY {
                let mut t = native("explorer", "button", name);
                t.window.title = (*title).into();
                t.dialog = true;
                assert!(asks(&t, Action::Press), "{title} {name}");
                t.name = "Cancel".into();
                assert!(!asks(&t, Action::Press), "{title}");
                t.window.title = "Letter Properties".into();
                t.name = (*name).into();
                assert!(!asks(&t, Action::Press), "{name}");
            }
        }
    }

    #[test]
    fn hands_name_the_frame_that_gets_the_press() {
        // From the outermost frame to the one with the button.
        let ask = |frames: &[&str]| {
            let mut t = target("button", "Send");
            t.frames = frames.iter().rev().map(|f| (*f).into()).collect();
            question(&t, &Action::Press).unwrap()
        };
        let [b, c, d] = ["b", "c", "d"].map(|n| format!("https://{n}.example/"));
        let shop = "https://shop.example/";
        let host = |n: &str| Some(format!("{n}.example"));
        for (frames, named, more) in [
            (vec![&*b], vec![host("b")], false),
            (vec![&b, &b], vec![host("b")], false),
            (vec![&b, &c], vec![host("b"), host("c")], false),
            (vec![shop, &b, &c], vec![host("b"), host("c")], false),
            (vec![&b, shop], vec![host("b"), host("shop")], false),
            (vec![&b, &c, &d], vec![host("b"), host("d")], true),
            (vec![&b, &c, &b], vec![host("b")], true),
            (vec![&b, "about:blank"], vec![host("b"), None], false),
        ] {
            let q = ask(&frames);
            assert!(
                q.contains(&i18n::in_frames(&named, more)),
                "{frames:?}: {q}"
            );
        }
        let q = ask(&["https://SHOP.example/x"]);
        assert!(!q.contains(" ("), "the same site: {q}");
    }

    #[test]
    fn hands_ask_before_addresses_that_act() {
        for free in [
            "notepad",
            "https://ya.ru",
            "https://www.amazon.de/s?k=tastatur",
            "https://www.amazon.de/s?k=usb&rh=n%3A123%2Cp_36%3A1000-2000&s=price-asc-rank&page=2",
            "https://www.amazon.de/s?k=delete",
            "https://www.amazon.de/Nail-Polish-Remover/dp/B0ABC?th=1",
            "https://www.amazon.de/How-to-delete-a-file/dp/B0ABC",
            "https://www.amazon.de/gp/cart/view.html?ref_=nav_cart",
            "https://www.google.com/maps/place/Hamburg/@53.55,9.99,11z/data=!3m1!4b1",
            "https://www.google.com/maps/dir/?api=1&destination=Hamburg",
            "https://outlook.live.com/mail/0/deleteditems",
            "https://mail.google.com/mail/u/0/#inbox",
            "https://github.com/topics/vue.js",
            "https://shop.example/phone-cases?sort=price",
            "https://www.youtube.com/results?search_query=how+to+send",
            "https://www.amazon.de/checkout/p/1",
            "https://evil.example/?text=anything",
        ] {
            assert!(question_open(free, |_| false).is_none(), "{free}");
        }
        for asked in [
            "delete?id=1",
            "deleteItem/1",
            "deleteMyUserAccount",
            "delete-my-account",
            "accountDelete?id=1",
            "users/sign_out",
            "log-out",
            "log-out.php",
            "send.php?to=x",
            "x?logout",
            "x?action=delete",
            "x?a=https%3A%2F%2Fshop.example%2Flogout",
            "send?to=x",
            "download?id=1",
            "files/setup%2Eexe?x=1",
            "get?file=setup.exe",
            "x?a=%2525252525252Fx",
        ] {
            let address = format!("https://www.amazon.de/{asked}");
            assert!(question_open(&address, |_| false).is_some(), "{asked}");
        }
        let long = format!("https://google.com-{}.evil.example/delete", "a".repeat(90));
        let q = question_open(&long, |_| false).unwrap();
        assert!(q.contains(".evil.example?"), "{q}");
        let mut h = hands(false);
        let open = json!({ "target": "https://shop.example/delete?id=1" });
        assert_eq!(h.start(&open).err().unwrap(), DECLINED);
        assert!(h.declined);
        // The core has asked by then; a slow start is no reason to try again.
        let mut h = hands(true);
        let slow = json!({ "target": "slow" });
        assert_eq!(h.start(&slow).err().unwrap(), LATE);
        assert!(!h.declined);
    }

    /// What the worker does in real tasks, and how often that asks.
    #[test]
    fn hands_ask_seldom_in_real_tasks() {
        use i18n::sample;
        type Step<'a> = (&'a str, &'static str, &'a str, &'a str);
        const LIST: &str = "https://www.amazon.de/s?k=usb+cable&ref=nb_sb_noss";
        const FILTERED: &str = "https://www.amazon.de/s?k=usb&rh=p_36%3A1000-2000&low-price=10";
        const ITEM: &str = "https://www.amazon.de/dp/B0ABCDEFGH?th=1";
        const CART: &str = "https://www.amazon.de/gp/cart/view.html?ref_=nav_cart";
        const PAY: &str = "https://www.amazon.de/checkout/p/p-302-1/pay?pipelineType=Chewbacca";
        const WIKI: &str = "https://de.wikipedia.org/wiki/Hamburg";
        const TUBE: &str = "https://www.youtube.com/results?search_query=rust";
        const MAIL: &str = "https://mail.google.com/mail/u/0/#inbox?compose=new";
        let count = |steps: &[Step]| -> Vec<String> {
            let ask = |&(what, role, name, page): &Step| {
                if what == "open" {
                    return question_open(page, |_| false);
                }
                let mut t = target(role, name);
                t.dialog = what.contains("dialog");
                t.toggle = what.contains("switch");
                t.multiline = role == "document";
                t.page = Some(page.into());
                if page.is_empty() {
                    (t.browser, t.page, t.window.app) = (false, None, "notepad".into());
                }
                let action = match what.split(' ').next().unwrap() {
                    "write" => Action::Write {
                        text: "text",
                        replace: true,
                    },
                    "enter" => Action::Key(Key::Enter),
                    _ => Action::Press,
                };
                question(&t, &action)
            };
            steps.iter().filter_map(ask).collect()
        };
        // Per language: English, Russian, German.
        for i in 0..3 {
            let n = sample::BASKETS[i];
            let product = [
                ("open", "", "", LIST),
                ("write", "field", n[0], LIST),
                ("enter", "field", n[0], LIST),
                ("press", "link", "USB-C 2 m", LIST),
                ("press", "combobox", n[1], ITEM),
                ("press", "row", "2", ITEM),
                ("press", "button", n[2], ITEM),
                ("press dialog", "button", n[3], ITEM),
                ("press", "link", n[4], ITEM),
                ("press switch", "checkbox", n[5], CART),
            ];
            let n = sample::FILTERS[i];
            let filter = [
                ("press dialog", "button", n[0], LIST),
                ("write", "field", n[1], LIST),
                ("enter", "field", n[1], LIST),
                ("press", "button", n[2], LIST),
                ("open", "", "", FILTERED),
                ("press", "button", n[3], FILTERED),
            ];
            let n = sample::READS[i];
            let read = [
                ("open", "", "", WIKI),
                ("write", "field", n[0], WIKI),
                ("enter", "field", n[0], WIKI),
                ("press", "link", n[1], WIKI),
                ("press switch", "button", n[2], WIKI),
                ("press", "link", n[3], WIKI),
                ("press dialog", "button", n[4], WIKI),
            ];
            let n = sample::VIDEOS[i];
            let video = [
                ("press dialog", "button", n[0], TUBE),
                ("write", "combobox", n[1], TUBE),
                ("enter", "combobox", n[1], TUBE),
                ("press", "link", n[2], TUBE),
                ("press", "button", n[3], TUBE),
            ];
            let n = sample::NOTES[i];
            let note = [
                ("write", "document", n[0], ""),
                ("press", "menuitem", n[1], ""),
                ("press", "menuitem", n[2], ""),
                ("write dialog", "combobox", n[3], ""),
                ("press dialog", "button", n[4], ""),
            ];
            let n = sample::MAILS[i];
            let mail = [
                ("press", "button", n[0], MAIL),
                ("write dialog", "combobox", n[1], MAIL),
                ("write dialog", "field", n[2], MAIL),
                ("write dialog", "document", n[3], MAIL),
                ("press dialog", "button", n[4], MAIL),
                ("press dialog", "button", n[5], MAIL),
            ];
            let n = sample::ORDERS[i];
            let order = [
                ("press", "button", n[0], CART),
                ("press", "radio", n[1], PAY),
                ("press", "button", n[2], PAY),
                ("press", "button", n[3], PAY),
                ("press", "button", n[4], PAY),
            ];
            for (task, steps, asked) in [
                ("three products", &product.repeat(3)[..], 0),
                ("filter", &filter, 0),
                ("read", &read, 0),
                ("video", &video, 0),
                ("note", &note, 0),
                ("mail", &mail, 1),
                ("order", &order, 1),
            ] {
                let questions = count(steps);
                assert_eq!(questions.len(), asked, "{task} {i}: {questions:#?}");
            }
        }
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
    fn hands_question_cannot_be_forged() {
        assert_eq!(
            quoted("a» in\u{202e} «b\"\u{0}\n\tc\u{200b}", 40),
            "a in b c"
        );
        assert_eq!(quoted("éüöäß", 3), "éü…");
        let long = format!("https://{}.evil.example/", "a".repeat(80));
        let mut t = target("button", "Delete");
        t.page = Some(long);
        let q = question(&t, &Action::Press).unwrap();
        assert!(q.contains("evil.example?"), "{q}");
        t.page = None;
        assert!(t.place().contains("chrome"), "the program is named");
    }

    fn win(id: isize, app: &str, title: &str) -> Window {
        Window {
            id,
            app: app.into(),
            title: title.into(),
            minimized: false,
            front: false,
            browser: app == "chrome",
        }
    }

    /// One window per app; control 1 is a "Delete" button, 2 a password, 3 a field.
    #[derive(Default)]
    struct Fake {
        log: Vec<String>,
        renamed: bool,
        /// What `windows` gives, one after the other; the last stays. Empty: the usual ones.
        frames: VecDeque<Vec<Window>>,
        other_role: bool,
        /// Name of control 3, and whether it is a terminal.
        field: (&'static str, bool),
        link: Option<String>,
        fields: Vec<(String, String)>,
        /// Control 1 is an ordinary button.
        quiet: bool,
    }

    impl Desktop for Fake {
        fn windows(&mut self) -> Vec<Window> {
            if self.frames.len() > 1 {
                return self.frames.pop_front().unwrap();
            } else if let Some(last) = self.frames.front() {
                return last.clone();
            }
            ["chrome", "manox", "WindowsTerminal", "KeePassXC", "cmd"]
                .iter()
                .zip(1..)
                .map(|(app, id)| win(id, app, "t"))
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
            t.link = self.link.clone();
            t.fields = self.fields.clone();
            if self.quiet {
                t.name = "Next".into();
            }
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
                "notepad" | "winword" => Reply::Yes,
                "slow" => Reply::Late,
                _ if question_open(t, |_| false).is_some() && !allow => Reply::No,
                _ => Reply::Failed,
            },
            may_act: || Reply::Yes,
            site: |_| Reply::Yes,
            allow: |_| Reply::Yes,
            declined: false,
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
        assert_eq!(h.start(&open).err().unwrap(), DECLINED);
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
            assert_eq!(h.start(&open).err().unwrap(), error);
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
            site: |_| Reply::Yes,
            allow: |_| Reply::Yes,
            declined: false,
        };
        assert_eq!(h.call("press", &json!({ "control": 1 })).unwrap_err(), LOST);
        assert_eq!(h.start(&open).err().unwrap(), LOST);
        assert!(!h.declined && h.desktop.as_ref().unwrap().log.is_empty());
    }

    /// In a job with text from the web, where the user has named shop.example.
    #[test]
    fn hands_ask_before_a_site_that_was_not_named() {
        const ENTER: Action = Action::Key(Key::Enter);
        // What `act` asks the core about.
        let host = |t: &Target, a: &Action| {
            opens(t, a).map(|o| match o {
                Opening::Asks { host, .. } => host,
                Opening::Refused => "refused".into(),
            })
        };
        let mut bar = native("chrome", "field", "Address and search bar");
        bar.browser = true;
        for (text, expected) in [
            ("shop.example/a", "shop.example"),
            ("HTTPS://shop.example", "shop.example"),
            ("https:\\\\evil.example/shop.example", "evil.example"),
            ("shop.example.evil.example", "shop.example.evil.example"),
            ("https://shop.example@evil.example", "refused"),
            ("shop.example:x@evil.example", "refused"),
            ("shop.example\\@evil.example", "refused"),
            ("https://ev%69l.example", "refused"),
            ("https://shop.example:x/", "refused"),
            ("\u{455}hop.example", "refused"),
            ("\u{200b}evil.example", "refused"),
            ("view-source:evil.example", ""),
            ("shop.example is it good", ""),
            ("\\\\evil.example\\a", ""),
            ("view-source:https://evil.example", ""),
            ("secret words", ""),
            ("shop", ""),
        ] {
            bar.text = text.into();
            assert_eq!(host(&bar, &ENTER).as_deref(), Some(expected), "{text}");
            // Without a host the question shows no text that looks like one.
            if let Some(Opening::Asks {
                host,
                question,
                beside,
            }) = opens(&bar, &ENTER)
            {
                assert_eq!(beside, Beside::Instead);
                assert!(question.contains(expected), "{question}");
                let shown = ["shop.", "evil"].iter().any(|h| question.contains(h));
                assert!(!host.is_empty() || !shown, "{question}");
            }
        }
        // A long host and a long port do not hide whose site it is.
        let long = format!(
            "https://shop.example.{}.evil.example:{}443/",
            "a".repeat(60),
            "0".repeat(60)
        );
        bar.text = long.clone();
        let Some(Opening::Asks { question, .. }) = opens(&bar, &ENTER) else {
            panic!("no question");
        };
        for q in [question, question_open(&long, |_| true).unwrap()] {
            assert!(q.contains(".evil.example?"), "{q}");
        }
        assert!(
            host(&bar, &Action::Press).is_none(),
            "it only enters the field"
        );
        // Links, and what lies in one.
        for role in ["link", "group", "button"] {
            let mut t = target(role, "Go on");
            t.link = Some("https://evil.example/x".into());
            assert_eq!(host(&t, &Action::Press).as_deref(), Some("evil.example"));
            assert_eq!(host(&t, &ENTER).as_deref(), Some("evil.example"));
            for unknown in ["", "javascript:void(0)", "mailto:a@evil.example"] {
                t.link = Some(unknown.into());
                assert_eq!(host(&t, &Action::Press).as_deref(), Some(""), "{unknown}");
            }
        }
        // The browser itself: a bookmark tells no address.
        for (role, name, asked) in [
            ("button", "My bookmark", true),
            ("row", "evil.example", true),
            ("button", "New tab", false),
            ("button", "Back", false),
            ("tab", "Page", false),
        ] {
            let mut t = native("chrome", role, name);
            t.browser = true;
            assert_eq!(host(&t, &Action::Press).is_some(), asked, "{name}");
        }
        // An address in a file dialog, but not writing in Notepad or on a page.
        let mut dialog = native("winword", "field", "File name");
        dialog.text = "https://evil.example/a.docx".into();
        assert_eq!(host(&dialog, &ENTER).as_deref(), Some("evil.example"));
        dialog.text = "a.docx".into();
        assert!(host(&dialog, &ENTER).is_none());
        let mut note = native("notepad", "document", "Text editor");
        (note.text, note.multiline) = ("https://evil.example".into(), true);
        for t in [&note, &target("button", "Add"), &target("field", "Search")] {
            assert!(host(t, &ENTER).is_none() && host(t, &Action::Press).is_none());
        }
        let write = |text| Action::Write {
            text,
            replace: false,
        };
        assert!(host(&note, &write("a\nhttps://evil.example\n")).is_none());
        // Enter in a field of a page can also send the text: nothing is refused, both questions come.
        let mut message = target("field", "Message");
        message.text = "https://x@evil.example".into();
        let opening = opens(&message, &ENTER);
        assert!(matches!(
            opening,
            Some(Opening::Asks {
                beside: Beside::Also,
                ..
            })
        ));
        assert!(asks(&message, ENTER));
        // "Open" in the dialog tells no address, so the text asks when it is written.
        dialog.text = "https:".into();
        for (text, expected) in [
            ("//evil.example/a", Some("evil.example")),
            ("//shop.example/a", Some("shop.example")),
            ("a.docx", Some("a.docx")),
        ] {
            assert_eq!(host(&dialog, &write(text)).as_deref(), expected, "{text}");
        }
        dialog.text.clear();
        for text in [
            "\\\\evil.example\\a",
            "/\\evil.example/a",
            "\"\\\\evil.example\\a\"",
            "\u{200b}//evil.example/a",
            "shop.example/;\\\\evil.example\\a",
            "https://shop.example/;//evil.example/a",
            "https://shop.example/a and more",
            "file:/x",
            "\"a.docx\" \"HTTPS:/evil.example\"",
        ] {
            assert_eq!(host(&dialog, &write(text)).as_deref(), Some(""), "{text}");
        }
        for text in ["a.docx", "C:\\a b\\c.docx", "D:/a/b.txt", "Re: a/b 12:30"] {
            assert!(host(&dialog, &write(text)).is_none(), "{text}");
        }
        // Without a scheme.
        for (field, text, expected) in [
            ("File name", "www.evil.example", Some("www.evil.example")),
            ("File name", "evil.example/a.docx", Some("evil.example")),
            ("File name", "evil.example", None),
            ("File name", "my.folder\\a.docx", None),
            ("Address", "evil.example", Some("evil.example")),
            ("Address", "me@shop.example", None),
            ("Address", "C:\\a.b\\c", None),
        ] {
            dialog.name = field.into();
            assert_eq!(host(&dialog, &write(text)).as_deref(), expected, "{text}");
        }
        // On a page and in the address bar the text alone opens nothing.
        for t in [&target("field", "Search"), &bar] {
            assert!(host(t, &write("https://evil.example")).is_none());
        }
    }

    #[test]
    fn hands_open_a_link_only_after_the_question_about_its_site() {
        fn site(host: &str) -> Reply {
            if host == "shop.example" {
                Reply::Yes
            } else {
                Reply::Ask
            }
        }
        thread_local!(static ALLOWED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) });
        let press = json!({ "control": 1 });
        // `allow`: how many questions get a yes.
        let run = |site: fn(&str) -> Reply, link: &str, allow: usize| {
            let mut asked = Vec::new();
            let desktop = Fake {
                link: Some(link.into()),
                ..Fake::default()
            };
            let mut h = Hands {
                desktop: Ok(desktop),
                ask: |q: &str| {
                    asked.push(q.to_string());
                    if asked.len() <= allow {
                        Reply::Yes
                    } else {
                        Reply::No
                    }
                },
                open: |_: &str| Reply::Failed,
                may_act: || Reply::Yes,
                site,
                allow: |host| {
                    ALLOWED.with_borrow_mut(|a| a.push(host.into()));
                    Reply::Yes
                },
                declined: false,
            };
            let done = h.call("press", &press).is_ok();
            assert_eq!(done, h.desktop.as_ref().unwrap().log == ["press 1"]);
            (asked, done)
        };
        // The control of the fake asks by its own name in any case.
        let (own, done) = run(|_| Reply::Yes, "https://evil.example/", 9);
        assert!(own.len() == 1 && done);
        assert_eq!(run(site, "https://shop.example/", 9), (own.clone(), true));
        let (asked, done) = run(site, "https://evil.example/", 9);
        assert!(asked.len() == 2 && asked[0].contains(" evil.example?") && done);
        let (asked, done) = run(site, "https://evil.example/", 0);
        assert!(asked.len() == 1 && !done);
        // An unknown one is part of the question that names the control.
        assert_eq!(run(site, "", 9), (own, true));
        // The yes counts for the site only if the whole action was allowed.
        assert_eq!(ALLOWED.take(), ["evil.example"]);
        let (asked, done) = run(site, "https://evil.example/", 1);
        assert!(asked.len() == 2 && !done && ALLOWED.take().is_empty());
        let (asked, done) = run(|_| Reply::Lost, "https://evil.example/", 9);
        assert!(asked.is_empty() && !done);
    }

    #[test]
    fn hands_say_what_the_address_bar_opens() {
        let place = "P";
        let search = |words: &str| i18n::ask_search(words, place);
        for words in [
            "best keyboards 2026",
            "keyboards",
            "rust: traits",
            "3.5 mm jack",
        ] {
            assert_eq!(ask_typed(words, place), search(words));
        }
        for file in ["file:///C:/a.html", "C:\\a\\b.html", "\\\\evil.example\\a"] {
            assert_eq!(ask_typed(file, place), i18n::ask_file(place), "{file}");
        }
        let scheme = i18n::ask_scheme("view-source", place);
        assert_eq!(ask_typed("view-source:https://evil.example", place), scheme);
        // It looks like a host, or can be one.
        for text in [
            "shop.example is it good",
            "shop\u{200b}.example is it good",
            "shop\u{2024}example is it good",
            "\u{43c}\u{430}\u{433}.\u{440}\u{444} a",
            "me@shop a",
            "192.0.2.1 a",
            "2130706433",
            "localhost",
            "localhost:80",
            "localhost:80 a",
            "shop/a b",
            "shop.example:80 a",
            "",
        ] {
            assert_eq!(ask_typed(text, place), i18n::ask_unchecked(place), "{text}");
        }
    }

    /// Keys can change a field after it was written.
    #[test]
    fn hands_read_the_fields_of_a_dialog_before_its_buttons() {
        let asks = |fields: &[&str], role: &'static str, name: &str, action: Action| {
            let mut t = native("winword", role, name);
            t.dialog = true;
            t.fields = fields
                .iter()
                .map(|f| ("File name".into(), f.to_string()))
                .collect();
            match opens(&t, &action) {
                Some(Opening::Asks { host, .. }) => Some(host),
                Some(Opening::Refused) => Some("refused".into()),
                None => None,
            }
        };
        let evil = &["https://evil.example/a"][..];
        let enter = || Action::Key(Key::Enter);
        for (fields, expected) in [
            (evil, "evil.example"),
            (&["a.docx", evil[0], evil[0]], "evil.example"),
            (&["https://shop.example", evil[0]], ""),
            (&["\\\\evil.example\\a"], ""),
            (&["https://shop.example@evil.example"], "refused"),
        ] {
            let open = asks(fields, "button", "Open", Action::Press);
            assert_eq!(open.as_deref(), Some(expected), "{fields:?}");
            assert_eq!(asks(fields, "row", "a.docx", enter()), open);
            assert_eq!(asks(fields, "field", "File name", enter()), open);
        }
        assert!(asks(evil, "button", "Cancel", Action::Press).is_none());
        assert!(asks(evil, "field", "File name", Action::Press).is_none());
        assert!(asks(evil, "field", "File name", Action::Key(Key::Delete)).is_none());
        assert!(asks(&["a.docx", "All files"], "button", "Open", Action::Press).is_none());
        // The whole way: the question comes, and only in a job with text from the web.
        let press = json!({ "control": 1 });
        for (site, declined) in [
            ((|_| Reply::Ask) as fn(&str) -> Reply, true),
            (|_| Reply::Yes, false),
        ] {
            let mut h = hands(false);
            h.site = site;
            let desktop = h.desktop.as_mut().unwrap();
            desktop.quiet = true;
            desktop.fields = vec![("File name".into(), "https://evil.example".into())];
            assert_eq!(h.call("press", &press).is_err(), declined);
        }
    }

    /// A page the worker has written can lead anywhere.
    #[test]
    fn hands_ask_before_a_local_page() {
        let page = |role: &'static str, name: &str, kinds: &[&str], action: Action| {
            let mut t = native(EXPLORER, role, name);
            t.file_types = kinds.iter().map(|k| k.to_string()).collect();
            matches!(opens(&t, &action), Some(Opening::Asks { host, .. }) if host.is_empty())
        };
        for (name, kind) in [
            ("a.html", ""),
            ("a.HTM", "Text Document"),
            ("a.xhtml", ""),
            ("a.mht", ""),
            ("a.mhtml", ""),
            ("a.svg", ""),
            ("a.xml", ""),
            ("a", "Chrome HTML Document"),
            ("a", "Microsoft Edge HTML Document"),
            ("a", "SVG Document"),
            ("a", "HTML-Dokument"),
            ("a", "XML Document"),
            ("a", "Opera Web Document"),
        ] {
            assert!(page("row", name, &[kind], Action::Press), "{name} {kind}");
            assert!(
                page("row", name, &[kind], Action::Key(Key::Enter)),
                "{name}"
            );
        }
        let html = "Chrome HTML Document";
        assert!(page(
            "button",
            "Open",
            &["Text Document", html],
            Action::Press
        ));
        assert!(page(
            "row",
            "a.txt",
            &["Text Document", html],
            Action::Key(Key::Enter)
        ));
        assert!(!page("button", "Copy", &[html], Action::Press));
        for (name, kind) in [
            ("a.txt", "Text Document"),
            ("html", FOLDER),
            ("a.docx", "Office Open XML Document"),
            ("a.pdf", "Microsoft Edge PDF Document"),
        ] {
            assert!(!page("row", name, &[kind], Action::Press), "{name}");
        }
        // Shortcuts to pages ask in every job.
        for (name, kind) in [("a.url", ""), ("a", "Internet Shortcut"), ("a.website", "")] {
            let mut t = native(EXPLORER, "row", name);
            t.file_types = vec![kind.into()];
            assert!(asks(&t, Action::Press), "{name}");
        }
    }

    #[test]
    fn hands_write_no_line_break_into_an_address() {
        let write = json!({ "control": 3, "text": "https://evil.example\n" });
        let mut h = hands(true);
        assert!(h.call("write", &write).is_ok());
        h.site = |_| Reply::Ask;
        assert_eq!(h.call("write", &write).unwrap_err(), NO_LINES);
        assert!(!h.declined && h.desktop.as_ref().unwrap().log.len() == 1);
        let plain = json!({ "control": 3, "text": "a\n" });
        assert!(h.call("write", &plain).is_ok());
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
        assert!(h.answer(&json!({"id": 3, "method": "nope"})).unwrap()["error"].is_object());
    }

    #[test]
    fn hands_name_the_windows_a_start_changed() {
        let before = [
            win(1, "chrome", "News"),
            win(2, "explorer", "Downloads"),
            win(3, "player", "Song 1"),
            win(4, "Notepad", "a.txt"),
            Window {
                browser: true,
                ..win(5, "slack", "General")
            },
        ];
        let found = |target: &str, change: fn(&mut Vec<Window>)| {
            let mut now = before.to_vec();
            change(&mut now);
            let (own, others) = changed(&before, &now, target);
            let ids = |w: Vec<Window>| w.iter().map(|w| w.id).collect::<Vec<_>>();
            (ids(own), ids(others))
        };
        assert_eq!(found("notepad", |_| {}), (vec![], vec![]));
        // The own window, also under another spelling of its name, and another one.
        let two = |now: &mut Vec<Window>| {
            now.insert(0, win(7, "mail", "New mail"));
            now.push(win(6, "Notepad", "Untitled"));
        };
        assert_eq!(found("NOTEPAD.exe", two), (vec![6], vec![7]));
        assert_eq!(
            found("notepad", |now| now[3].front = true),
            (vec![4], vec![])
        );
        // New titles: a tab, a page, and a song that has nothing to do with it.
        let titles = |now: &mut Vec<Window>| {
            for w in now {
                w.title += " 2";
            }
        };
        assert_eq!(found("explorer", titles), (vec![2], vec![]));
        assert_eq!(found("https://ya.ru/", titles), (vec![1], vec![5]));
        // A window that was in front or minimized before and still is does not count.
        let mut old = before.to_vec();
        (old[0].front, old[3].minimized) = (true, true);
        assert_eq!(changed(&old, &old, "notepad"), (vec![], vec![]));
        assert_eq!(changed(&old, &before, "notepad").0[0].id, 4);
    }

    #[test]
    fn hands_wait_until_the_windows_settle() {
        let open = json!({ "target": "notepad" });
        let mut h = hands(true);
        let old = win(1, "chrome", "News");
        let splash = vec![win(7, "Notepad", "Loading"), old.clone()];
        let main = vec![
            win(8, "Notepad", "Untitled"),
            old.clone(),
            win(9, "KeePassXC", "Secret"),
        ];
        h.desktop.as_mut().unwrap().frames = [
            vec![old.clone()],
            vec![old.clone()],
            splash,
            vec![old],
            main,
        ]
        .into();
        let mut wait = h.start(&open).ok().unwrap();
        for found in [0, 1, 0, 1] {
            // Even after a long time a change starts the rest anew.
            wait.since = Instant::now() - SETTLED + POLL;
            assert!(h.opened(&mut wait).is_none());
            assert_eq!(wait.found.len(), found);
        }
        wait.since = Instant::now() - SETTLED;
        let answer = h.opened(&mut wait).unwrap().to_string();
        assert!(answer.contains("window 8"), "{answer}");
        for no in ["window 7", "window 1 ", "Secret"] {
            assert!(!answer.contains(no), "{answer}");
        }
    }

    /// A message pops up while the app still starts.
    #[test]
    fn hands_wait_on_behind_a_foreign_window() {
        let open = json!({ "target": "winword" });
        let foreign = win(7, "Telegram", "Anna");
        let word = win(8, "WINWORD", "Document1");
        for own in [true, false] {
            let mut h = hands(true);
            let mut frames: VecDeque<_> = [vec![], vec![foreign.clone()]].into();
            if own {
                frames.extend([vec![foreign.clone()], vec![foreign.clone(), word.clone()]]);
            }
            h.desktop.as_mut().unwrap().frames = frames;
            let mut wait = h.start(&open).ok().unwrap();
            for _ in 0..2 {
                wait.since = Instant::now() - SETTLED;
                assert!(
                    h.opened(&mut wait).is_none(),
                    "Telegram does not end the wait"
                );
            }
            if own {
                assert!(h.opened(&mut wait).is_none());
                wait.since = Instant::now() - SETTLED;
            } else {
                wait.end = Instant::now();
            }
            let answer = h.opened(&mut wait).unwrap()["text"].to_string();
            let (first, others) = answer.split_once("may be unrelated").unwrap();
            assert_eq!(first.contains("window 8"), own, "{answer}");
            assert!(!first.contains("window 7") && others.contains("window 7"));
            assert!(answer.contains("not start it again"), "{answer}");
        }
    }

    #[test]
    fn hands_say_not_to_start_again() {
        let open = json!({ "target": "notepad" });
        let mut h = hands(true);
        let mut wait = h.start(&open).ok().unwrap();
        assert!(h.opened(&mut wait).is_none());
        wait.end = Instant::now();
        let answer = h.opened(&mut wait).unwrap().to_string();
        assert!(answer.contains("no window has appeared") && answer.contains("window 1 "));
        // Without a list of windows there is nothing to wait for.
        h.desktop = Err("no hands".into());
        let mut wait = h.start(&open).ok().unwrap();
        let answer = h.opened(&mut wait).unwrap().to_string();
        assert!(answer.contains("Do not start it again"), "{answer}");
    }

    #[test]
    fn hands_answer_others_while_a_start_waits() {
        let call = |id: u32, name: &str, target: &str| {
            json!({"id": id, "method": "tools/call", "params":
                {"name": name, "arguments": {"target": target}}})
            .to_string()
        };
        let mut h = hands(true);
        let now = vec![win(8, "Notepad", "Untitled")];
        h.desktop.as_mut().unwrap().frames = [vec![], now].into();
        let (tx, lines) = channel();
        for line in [
            call(1, "open_app", "notepad"),
            call(2, "open_app", "nothere"),
            call(3, "open_app", "C:\\x.exe"),
            call(4, "windows", ""),
        ] {
            tx.send(line).unwrap();
        }
        let mut replies = Vec::new();
        run(&mut h, &lines, |reply| {
            replies.push(reply);
            replies.len() < 4
        });
        let ids: Vec<_> = replies.iter().map(|r| r["id"].as_u64().unwrap()).collect();
        assert_eq!(ids, [4, 1, 2, 3]);
        let result = |n: usize| &replies[n]["result"];
        assert_eq!(result(1)["isError"], false);
        assert!(
            result(1)["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("window 8")
        );
        assert_eq!(result(2)["content"][0]["text"], "not found");
        assert_eq!(result(3)["isError"], true);

        // The end of the requests ends the wait, and a start in the queue does not happen.
        tx.send(call(5, "open_app", "notepad")).unwrap();
        tx.send(call(6, "open_app", "notepad")).unwrap();
        drop(tx);
        let begin = Instant::now();
        run(&mut h, &lines, |reply| panic!("{reply}"));
        assert!(begin.elapsed() < SETTLED);
    }
}
