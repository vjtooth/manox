//! The hands: the worker's only MCP server (`--mcp-hands`, stdio). It runs inside the job's process
//! tree, so cancelling a job stops it at once. It works in the background: no pointer, no focus.
//!
//! This code, not the model, decides which actions need the user's permission, from the live name
//! of the control. It asks the core (`workers/ask.rs`); no answer means no.

use std::collections::HashSet;
use std::io::{BufRead, Write};

use base64::Engine;
use serde_json::{Value, json};

use crate::{i18n, launcher, platform, workers::ask};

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

/// Path, fragment and parameters of an address, not decoded.
fn split_address(url: &str) -> (&str, &str, impl Iterator<Item = (&str, &str)>) {
    let (url, fragment) = url.split_once('#').unwrap_or((url, ""));
    let (path, query) = url.split_once('?').unwrap_or((url, ""));
    let query = query.split('&').filter(|p| !p.is_empty());
    (
        path,
        fragment,
        query.map(|p| p.split_once('=').unwrap_or((p, ""))),
    )
}

/// Whether `test` holds for a part of an address, or if it cannot be read. The values of a query
/// count, but not its names: shops sort their lists with `order=`.
fn address_has(url: &str, test: impl Fn(&str) -> bool) -> bool {
    let parts = |s: &str| decoded(s).is_none_or(|s| s.split(['/', '#', '.', ':']).any(&test));
    let (path, fragment, mut query) = split_address(url);
    parts(path)
        || parts(fragment)
        || query.any(|(name, value)| {
            if value.is_empty() {
                return parts(name); // `?checkout`
            }
            !searches(path, name, value) && parts(value)
        })
}

/// Whether a parameter holds the words of a search.
fn searches(path: &str, name: &str, value: &str) -> bool {
    let words = decoded(value).unwrap_or_default();
    let several = words.split(['+', ' ']).filter(|w| !w.is_empty()).count() > 1;
    let page = || path.split('/').any(|p| i18n::SEARCH_PAGES.contains(&p));
    !words.contains(['/', '\\'])
        && (i18n::SEARCH_PARAMETERS.contains(&name)
            || i18n::SHORT_SEARCH_PARAMETERS.contains(&name) && (several || page()))
}

/// Opening the address does something, such as `/delete?id=1` or `?action=logout`.
fn acts(url: &str) -> bool {
    let action =
        |word: &str| mentions(word, i18n::ADDRESS_ACTIONS) && !mentions(word, i18n::NO_ACTIONS);
    // `title`: a longer part is one, and so is a word in the middle of three.
    let test = |part: &str, title: bool| {
        let words: Vec<&str> = part
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .collect();
        let last = words.len().saturating_sub(1);
        // `deleteMyAccount` begins with one, `accountDelete` has one inside.
        let named = |(n, w): (usize, &&str)| {
            (!title || n == 0 || n == last) && (action(w) || pieces(w).iter().any(|p| action(p)))
        };
        words.len() <= 3
            && (words.iter().enumerate().any(named)
                // `sign_out`
                || words.windows(2).any(|pair| action(&pair.concat())))
    };
    let (path, fragment, mut query) = split_address(url);
    address_has(path, |part| test(part, true))
        || address_has(fragment, |part| test(part, true))
        || query.any(|(name, value)| {
            let test = |s: &str| decoded(s).is_none_or(|s| test(&s, false));
            test(name) || !searches(path, name, value) && test(value)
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

/// The address can pass its text on to another site: one of its parameters names an address.
fn leads_away(url: &str) -> bool {
    let host = address(url).map_or("", |(_, host)| host).to_lowercase();
    let rest = site_of(url).map_or(url, |site| &url[site.len()..]);
    let Some(all) = decoded(rest) else {
        return true;
    };
    let all = all.to_lowercase().replace('\\', "/");
    // Browsers drop control characters: `/<tab>/` is `//`.
    // Google shows pages of other sites under `/amp/`.
    let google = host.split('.').any(|label| label == "google");
    if google && all.starts_with("/amp/")
        || all.contains(char::is_control)
        || ["//", "http:", "https:", "!", "btni"]
            .iter()
            .any(|away| all.contains(away))
    {
        return true;
    }
    let (path, fragment, mut query) = split_address(rest);
    let other = |value: &str| {
        let value = decoded(&value.replace('+', " ")).unwrap_or_default();
        let value = value.to_lowercase();
        let named = value
            .trim()
            .split(['/', '?', '#'])
            .next()
            .unwrap_or_default();
        // Browsers go to what is behind the `@`.
        let named = named.rsplit('@').next().unwrap_or_default();
        let named = named.split(':').next().unwrap_or_default();
        let named = named.trim_end_matches('.');
        named != host && is_host(named)
    };
    // `/redirect/evil.example` or `/url?q=evil.example`.
    let onward = |word: &str| i18n::REDIRECTS.contains(&word.to_lowercase().as_str());
    let leads = path
        .split('/')
        .any(|part| decoded(part).is_none_or(|p| onward(&p)));
    other(fragment)
        || leads && path.split('/').any(other)
        || query.any(|(name, value)| {
            let Some(name) = decoded(name) else {
                return true;
            };
            // `redirect=evil.php`, but not a path on the same site.
            (leads || onward(&name))
                && decoded(value).is_none_or(|v| v.contains('.') && !v.starts_with('/'))
                || (leads || !name.starts_with("utm_") && !searched(path, &name, value))
                    && other(value)
        })
}

/// The same as `searches`, but only on the page of a search or with several words.
fn searched(path: &str, name: &str, value: &str) -> bool {
    searches(path, name, value) && searches(path, "s", value)
}

/// Whether `text` looks like the name of a host. Browsers read some other signs as a dot.
fn is_host(text: &str) -> bool {
    let labels: Vec<&str> = text
        .split(['.', '\u{3002}', '\u{ff0e}', '\u{ff61}'])
        .collect();
    let plain =
        |l: &&str| !l.is_empty() && l.chars().all(|c| c.is_alphanumeric() || "-_".contains(c));
    let ip = labels.len() == 4 && labels.iter().all(|l| l.parse::<u8>().is_ok());
    ip || labels.len() > 1
        && labels.iter().all(plain)
        && labels.last().is_some_and(|end| {
            end.chars().count() > 1
                && (end.starts_with("xn--") || end.chars().all(char::is_alphabetic))
                && !i18n::PAGE_FILES.contains(end)
        })
}

/// The address tells of a checkout, a payment or the safety of an account.
fn sensitive(url: &str) -> bool {
    let host = address(url).map_or("", |(_, host)| host).to_lowercase();
    if i18n::PAYMENT_HOSTS.iter().any(|w| host.contains(w)) {
        return true;
    }
    address_has(url, |part| {
        let part = part.to_lowercase();
        i18n::SENSITIVE_PLACES.iter().any(|w| part.contains(w))
            || short(&part) && mentions(&part, i18n::SENSITIVE_PARTS)
    })
}

/// The address tells of a page that gives others access.
fn gives_access(url: &str) -> bool {
    address_has(url, |part| {
        short(part) && mentions(part, i18n::ACCESS_PLACES)
    })
}

/// A longer part of an address is the title of an article.
fn short(part: &str) -> bool {
    let words = part.split(|c: char| !c.is_alphanumeric());
    words.filter(|w| !w.is_empty()).count() <= 3
}

/// Whether `name` refuses an offer and does nothing else.
fn refuses(name: &str) -> bool {
    let name = name.to_lowercase();
    let words: Vec<_> = name
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    i18n::REFUSALS.contains(&words.join(" ").as_str())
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
        Some(if sites.iter().any(String::is_empty) {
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
            urls.map(|u| site_of(u).unwrap_or(u.into())).collect()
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
    /// What a yes covers until the job ends: the ordinary actions on this site, or after a line break
    /// one button there.
    site: Option<String>,
}

/// The question for the user, or `None` when the action needs no permission. When in doubt it asks:
/// the lists of words are not complete, and a page can name a button as it likes. `sites`: where the
/// user has already allowed ordinary actions.
fn question(t: &Target, action: &Action, sites: &HashSet<String>) -> Option<Question> {
    let app = t.window.app.to_lowercase();
    let shell = SHELL_APPS.contains(&app.as_str());
    let own = t.in_browser_itself();
    let place = t.place();
    let site = t.site();
    let settings = SETTINGS_APPS.contains(&app.as_str());
    // A page of the web. In an app built on a browser a yes covers typing only.
    let web = !own && t.page.as_deref().and_then(web_host).is_some();
    // Asks `all` for the whole site, or for one `button` there. Asks `each` time if the question
    // cannot name every foreign frame.
    let once = |button: Option<&str>, all: String, each: String| {
        let site = site.clone()?;
        let key = button.map_or(site.clone(), |b| format!("{site}\n{b}"));
        if sites.contains(&key) {
            return None;
        }
        let (frames, more) = t.foreign_frames();
        if site.is_empty() || more || frames.iter().any(|f| web_host(f).is_none()) {
            return Some(Question {
                text: each,
                site: None,
            });
        }
        Some(Question {
            text: all,
            site: Some(key),
        })
    };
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
            let button = t.dialog && matches!(t.role, "button" | "link" | "menuitem");
            let opens = mentions(&t.name, i18n::OPENS);
            let looks = opens && mentions(&t.name, i18n::PLACES_TO_LOOK);
            let changes = mentions(&t.name, i18n::ORDINARY) || switch || opens && !looks;
            let known = changes || opens;
            let ordinary = known || button;
            let changes =
                changes || button && !looks || !harmless && mentions(&t.name, i18n::CHANGES);
            // Links and choices with an unknown name only lead on to the button that decides.
            let decides = !harmless && !matches!(t.role, "link" | "radio" | "row" | "cell");
            let refuses = refuses(&t.name);
            let checkout = t.addresses().any(sensitive);
            let first = name.split_whitespace().next().unwrap_or_default();
            let finishes =
                i18n::FINISHES.contains(&first) && (decides && t.browser || checkout && !harmless);
            let risky = !refuses && mentions(&t.name, i18n::RISKY)
                || runs(&t.name, own || site.is_none())
                || settings && switch
                || !harmless && (name.is_empty() || shell || own)
                || button && !refuses && mentions(&t.name, i18n::ONWARD)
                || changes && mentions(&t.name, i18n::SENSITIVE)
                || !harmless
                    && mentions(&t.name, i18n::UPDATES)
                    && mentions(&t.name, i18n::DETAILS)
                || (ordinary || decides) && checkout
                || finishes
                || !harmless
                    && (switch
                        || mentions(&t.name, i18n::GRANTS)
                        || mentions(&t.name, i18n::CHANGES))
                    && t.addresses().any(gives_access);
            if leaves || moves || !risky && !ordinary {
                return None;
            }
            let name = quoted(&t.name, 40);
            let each = i18n::ask_press(&name, &place);
            if web && !risky {
                // It can be the yes to anything, so a yes covers this button only.
                if !known && !refuses {
                    return once(Some(&t.name), i18n::ask_button(&name, &place), each);
                }
                let all = i18n::ask_ordinary(&i18n::first_press(&name), &place);
                return once(None, all, each);
            }
            each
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
                let all = if web {
                    i18n::ask_ordinary(&i18n::first_write(&text), &place)
                } else {
                    i18n::ask_site(&text, &place)
                };
                let each = i18n::ask_write(&text, &quoted(&t.name, 30), &place);
                return once(None, all, each);
            }
        }
        Action::Key(Key::Enter) => {
            let searches = matches!(t.role, "field" | "combobox")
                && mentions(&t.name, i18n::SEARCH_FIELDS)
                && !mentions(&t.name, i18n::ADDRESS_FIELDS)
                && !mentions(&t.name, i18n::RISKY)
                && !mentions(&t.name, i18n::ORDINARY)
                && !mentions(&t.name, i18n::OPENS);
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

/// Whether an address asks every time, also on a site the user has allowed: it leads to money, the
/// safety of an account or a file, does something at once, or can pass its text on to another site.
fn asks_always(target: &str) -> bool {
    let host = site_of(target).map_or(0, |site| site.len());
    let (path, fragment, query) = split_address(&target[host..]);
    // Searching for `node.js` loads no program, but `/get?q=setup.exe` can.
    let rest: Vec<&str> = query
        .filter(|(name, value)| !searched(path, name, value))
        .flat_map(|(name, value)| [name, value])
        .chain([path, fragment])
        .collect();
    let rest = decoded(&rest.join(" ")).unwrap_or_default();
    sensitive(target)
        || gives_access(target)
        || acts(&target[host..])
        || leads_away(target)
        || runs(&rest, true)
        || mentions(&rest, i18n::DOWNLOADS)
}

/// The question before an address is opened. The host stands alone: a long address must not hide it.
/// `launcher::allowed` has checked its form.
fn question_open(target: &str, sites: &HashSet<String>) -> Option<Question> {
    if !carries_data(target) {
        return None;
    }
    let site = site_of(target).unwrap_or_default();
    let host = host_end(site.rsplit('/').next().unwrap_or_default());
    let address = quoted(target, 70);
    if asks_always(target) || site.is_empty() {
        let text = i18n::ask_open(&host, &address);
        return Some(Question { text, site: None });
    }
    (!sites.contains(&site)).then(|| Question {
        text: i18n::ask_ordinary(&i18n::first_open(&address), &i18n::on_site(&host)),
        site: Some(site),
    })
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
    /// The user said no, or did not answer: this job may only look from now on.
    declined: bool,
    /// What the user allowed until the job ends, see `Question::site`.
    sites: HashSet<String>,
}

/// What a tool returns: MCP content, or an error for the worker.
type Answer = Result<Value, String>;

fn text(t: impl Into<String>) -> Value {
    json!({ "type": "text", "text": t.into() })
}

impl<D: Desktop, A: FnMut(&str) -> bool, O: FnMut(&str) -> bool> Hands<D, A, O> {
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
            if !(self.ask)(&question.text) {
                self.declined = true;
                return Err(DECLINED.into());
            }
            // The permission is for the control the user read about, not for what it became since.
            let now = self.desktop()?.target(number)?;
            // The page may have moved on, on the same site, to a place where this asks every time.
            let still = self::question(&now, action, &self.sites);
            if !now.same(&target) || still.is_none_or(|q| q.site != question.site) {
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
        if self.declined && !looks {
            return Err(DECLINED.into());
        }
        match name {
            "open_app" => {
                let target = args["target"].as_str().unwrap_or_default();
                if !launcher::allowed(target) {
                    return Err("refused: only an ordinary app name or an http(s) address \
                         (its host in ASCII, as xn--)"
                        .into());
                }
                if let Some(question) = question_open(target, &self.sites) {
                    if !(self.ask)(&question.text) {
                        self.declined = true;
                        return Err(DECLINED.into());
                    }
                    self.sites.extend(question.site);
                }
                if (self.open)(target) {
                    Ok(text("started; call windows"))
                } else {
                    Err("not found".into())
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
        open: |t: &str| platform::launch_detached(&["--launch", t]),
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
        let new_site = |t: &Target| {
            question(t, &Action::Press, &HashSet::new()).is_some_and(|q| q.site.is_some())
        };
        let mut t = target("checkbox", "Dark mode");
        assert!(new_site(&t) && !asks(&t, Action::Press));
        t.role = "button";
        assert!(!new_site(&t));
        t.toggle = true;
        assert!(new_site(&t) && !asks(&t, Action::Press));
        t.name = "Two-factor authentication".into();
        assert!(asks(&t, Action::Press));
        t.name = "Dark mode".into();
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
    fn hands_ask_once_before_ordinary_presses_on_a_site() {
        let press = Action::Press;
        for word in i18n::ORDINARY.iter().chain(i18n::OPENS) {
            let mut t = target("button", word.trim_end_matches('$'));
            let mut sites = HashSet::new();
            let q = question(&t, &press, &sites).unwrap();
            assert!(q.text.contains("shop.example") && q.text.contains(&t.name));
            sites.extend(q.site);
            assert!(question(&t, &press, &sites).is_none(), "{word}");
            // The same yes covers typing, but no other site and no frame of one.
            let write = Action::Write {
                text: "x",
                replace: false,
            };
            assert!(question(&target("field", "Search"), &write, &sites).is_none());
            t.frames = vec!["https://evil.example/".into()];
            let q = question(&t, &press, &sites).unwrap();
            assert!(q.text.contains("evil.example"));
            t.frames = vec![String::new()];
            assert!(question(&t, &press, &sites).unwrap().site.is_none());
            t.frames.clear();
            // Without a web page it asks every time, whatever was allowed.
            for page in [None, Some("file:///C:/a.html"), Some("app://notes/a")] {
                t.page = page.map(Into::into);
                sites.insert("app://notes".into());
                assert!(question(&t, &press, &sites).unwrap().site.is_none());
            }
            (t.browser, t.page) = (false, None);
            assert!(question(&t, &press, &sites).unwrap().site.is_none());
        }
    }

    #[test]
    fn hands_ask_every_time_in_spite_of_a_yes_for_the_site() {
        for name in [
            "Buy now",
            "Add and buy",
            "Zur Kasse gehen",
            "Absenden",
            "Close account",
            "Change password",
            "Update payment method",
            "Start free trial",
            "Save to setup.exe",
            "Add people",
            "Create token",
            "New SSH key",
            "Add forwarding address",
            "Invite",
            "Zugriff hinzufügen",
        ] {
            assert!(asks(&target("button", name), Action::Press), "{name}");
        }
        let mut t = target("button", "");
        t.dialog = true;
        for (name, asked) in [
            ("No, thank you", false),
            ("Not now", false),
            ("Close", false),
            ("Add accessories", false),
            ("Yes", true),
            ("No", true),
            ("Go ahead", true),
            ("OK", true),
            ("Continue", true),
            ("Weiter", true),
            ("Fortfahren", true),
            ("Fortsetzen", true),
            ("Done", false),
            ("Continue shopping", false),
            ("Weiter einkaufen", false),
        ] {
            t.name = name.into();
            assert_eq!(asks(&t, Action::Press), asked, "{name}");
        }
        for name in ["Your orders", "Meine Bestellungen"] {
            assert!(!asks(&target("button", name), Action::Press), "{name}");
        }
        for (names, asked) in [
            (i18n::sample::EVERY_TIME, true),
            (i18n::sample::NOT_EVERY_TIME, false),
        ] {
            for name in names {
                t.name = (*name).into();
                assert_eq!(asks(&t, Action::Press), asked, "{name}");
            }
        }
        for (name, asked) in [
            ("Change email", true),
            ("Add phone number", true),
            ("Change plan", true),
            ("Tarif wechseln", true),
            ("Karte hinzufügen", true),
            ("Karte ändern", true),
            ("Karte öffnen", false),
            ("Open user menu", false),
            ("Open account settings", false),
            ("Close account", true),
            ("Open and change password", true),
            ("Open account", true),
            ("Konto öffnen", true),
            ("Einstellungen öffnen", false),
            ("New email", false),
            ("Open email", false),
            ("Donate", true),
        ] {
            assert_eq!(
                asks(&target("button", name), Action::Press),
                asked,
                "{name}"
            );
        }
        // Titles of products and sections.
        for name in [
            "Placemat, set of 4",
            "Verlängerungskabel 5 m",
            "Complete works",
            "Nature reserve",
            "My bookings",
            "Zahlenschloss",
        ] {
            assert!(!asks(&target("link", name), Action::Press), "{name}");
        }
        for (name, asked) in [
            ("Complete", true),
            ("Jetzt abschließen", true),
            ("Help", false),
            ("Terms", false),
            ("Basket", false),
        ] {
            let mut t = target("link", name);
            t.page = Some("https://shop.example/checkout".into());
            assert_eq!(asks(&t, Action::Press), asked, "{name}");
        }
        for (page, name) in [
            ("https://github.com/settings/keys", "Add"),
            ("https://github.com/settings/tokens", "Generate"),
            ("https://github.com/settings/emails", "Add"),
            (
                "https://github.com/settings/two_factor_authentication",
                "Edit",
            ),
            ("https://www.amazon.de/ax/account/manage", "Edit"),
            ("https://js.stripe.com/v3/elements-inner.html", "Go"),
            ("https://shop.example/", "Generate new token"),
            ("https://shop.example/", "Complete booking"),
            ("https://shop.example/", "Reserve"),
            ("https://shop.example/", "Trust this device"),
        ] {
            let mut t = target("button", name);
            t.page = Some(page.into());
            let sites = HashSet::from([t.site().unwrap()]);
            assert!(
                question(&t, &Action::Press, &sites).is_some(),
                "{page} {name}"
            );
        }
        // On a page that gives access a bare name is enough, but not for everything there.
        for (page, name, asked) in [
            ("https://shop.example/settings/tokens", "Save", true),
            ("https://shop.example/settings/access", "Add", true),
            ("https://shop.example/#settings/fwdandpop", "Save", true),
            ("https://shop.example/settings/tokens", "Close", false),
            ("https://shop.example/settings/email", "Save", true),
            ("https://shop.example/settings/phone", "Edit", true),
            ("https://shop.example/email", "Open", false),
            ("https://shop.example/email", "Next", false),
            ("https://shop.example/settings/profile", "Save", false),
        ] {
            let mut t = target("button", name);
            t.page = Some(page.into());
            assert_eq!(asks(&t, Action::Press), asked, "{page} {name}");
        }
        // What the button is called says little where money is at stake.
        for (page, asked) in [
            ("https://shop.example/checkout/step-2", true),
            (
                "https://shop.example/index.php?route=checkout/confirm",
                true,
            ),
            ("https://shop.example/#/payment", true),
            ("https://shop.example/account/password", true),
            ("https://pay.shop.example/", true),
            ("https://shop.example/securecheckout", true),
            ("https://shop.example/one-page-checkout-step", true),
            ("https://shop.example/%63heckout", true),
            ("https://shop.example/?a=1#/payment", true),
            ("https://shop.example/list?order=asc", false),
            ("https://shop.example/s?k=security+checkout", false),
            ("https://shop.example/s?k=checkout", false),
            ("https://shop.example/dp/1?keywords=security", false),
            ("https://shop.example/?s=checkout", true),
            ("https://shop.example/?q=checkout/confirm", true),
            ("https://shop.example/%2563heckout", true),
            ("https://shop.example/how-to-pay-for-a-house", false),
        ] {
            let mut t = target("button", "Looks good");
            t.page = Some(page.into());
            let sites = HashSet::from([t.site().unwrap()]);
            let asks = |t: &Target| question(t, &Action::Press, &sites).is_some();
            assert_eq!(asks(&t), asked, "{page}");
            (t.role, t.name) = ("link", "Help".into());
            assert!(!asks(&t), "a link only leads on");
            t.name = "Continue".into();
            assert_eq!(asks(&t), asked, "{page}");
        }
        let mut t = target("button", "Looks good");
        t.frames = vec!["https://shop.example/payment".into()];
        assert!(asks(&t, Action::Press));
    }

    /// Finds three products by address and puts them into the basket: one question.
    #[test]
    fn hands_ask_once_for_three_products() {
        let mut sites = HashSet::new();
        let mut asked = Vec::new();
        let mut answer = |q: Option<Question>, sites: &mut HashSet<String>| {
            if let Some(q) = q {
                asked.push(q.text);
                sites.extend(q.site);
            }
        };
        for name in [
            "Natural+Elements+L-Carnitin",
            "USB%20Kabel",
            "security+camera",
        ] {
            let search = format!("https://www.amazon.de/s?k={name}");
            answer(question_open(&search, &sites), &mut sites);
            for (role, control, dialog, page) in [
                (
                    "link",
                    "Natural Elements L-Carnitin 120 Kapseln",
                    false,
                    &*search,
                ),
                (
                    "button",
                    "In den Einkaufswagen",
                    false,
                    "https://www.amazon.de/dp/B0?keywords=x",
                ),
                (
                    "button",
                    "Add to basket",
                    false,
                    "https://www.amazon.de/dp/B0?keywords=x",
                ),
                (
                    "button",
                    "Nein, danke",
                    true,
                    "https://www.amazon.de/dp/B0?keywords=x",
                ),
                (
                    "link",
                    "Zum Einkaufswagen",
                    false,
                    "https://www.amazon.de/cart/smart-wagon",
                ),
            ] {
                let mut t = target(role, control);
                (t.dialog, t.page) = (dialog, Some(page.into()));
                answer(question(&t, &Action::Press, &sites), &mut sites);
            }
        }
        assert_eq!(asked.len(), 1, "{asked:#?}");
        assert!(asked[0].contains("www.amazon.de"));
    }

    #[test]
    fn hands_open_addresses_only_on_an_allowed_site() {
        let sites = HashSet::from(["https://www.amazon.de".to_string()]);
        let open = |address: &str| question_open(address, &sites);
        for free in [
            "s?k=usb",
            "s?k=payment+terminal",
            "s?k=delete",
            "s?k=node.js+buch",
            "s?k=usb&rh=n%3A123%2Cp_36%3A1000-2000&s=price-asc-rank&page=2",
            "s?k=100%25+cotton",
            "dp/B0ABC?th=1&psc=1",
            "Natural-Elements-L-Carnitin/dp/B0ABC/ref=sr_1_5?crid=1&keywords=l-carnitin&sprefix=l%2Caps%2C99",
            "How-to-delete-a-file/dp/B0ABC",
            "Nail-Polish-Remover/dp/B0ABC?th=1",
            "gp/help?nodeId=1&version=1.5",
            "gp/cart/view.html?ref_=nav_cart",
            "list?order=asc&view=index.html&next=2",
            "b?node=1&return=/gp/cart&site=www.amazon.de&utm_source=chat.example",
        ] {
            assert!(
                open(&format!("https://www.amazon.de/{free}")).is_none(),
                "{free}"
            );
        }
        assert!(open("https://WWW.amazon.de/s?k=usb").is_none());
        for (address, remembered) in [
            ("https://www.amazon.de.evil.example/s?k=usb", true),
            ("https://evil.example/www.amazon.de", true),
            ("https://amazon.de/s?k=usb", true),
            ("https://smile.amazon.de/s?k=usb", true),
            ("http://www.amazon.de/s?k=usb", true),
            ("https://www.amazon.de:8443/s?k=usb", true),
            ("https://www.amazon.de/checkout/p/1", false),
            ("https://www.amazon.de/gp/buy/spc", false),
            ("https://www.amazon.de/%63heckout", false),
            ("https://www.amazon.de/ap/password", false),
            ("https://www.amazon.de/settings/tokens", false),
            ("https://www.amazon.de/files/setup.exe", false),
            ("https://www.amazon.de/files/setup%2Eexe?x=1", false),
            ("https://www.amazon.de/get?q=setup.exe", false),
            ("https://www.amazon.de/download?id=1", false),
            ("https://www.amazon.de/delete?id=1", false),
            ("https://www.amazon.de/deleteItem/1", false),
            ("https://www.amazon.de/logout", false),
            ("https://www.amazon.de/send?text=x", false),
            ("https://www.amazon.de/x?action=delete", false),
            ("https://www.amazon.de/x?logout", false),
            ("https://www.amazon.de/x?delete=1", false),
            ("https://www.amazon.de/%5Cevil.example", false),
            ("https://www.amazon.de/x?a=https:%5C%5Cevil.example", false),
            ("https://www.amazon.de/x?a=%5C%5Cevil.example", false),
            ("https://www.amazon.de/x?a=%252F%252Fevil.example", false),
            ("https://www.amazon.de/x?a=/%09/evil.example", false),
            ("https://www.amazon.de/x?a=/%5cevil.example", false),
            ("https://www.amazon.de/x?a=/\\evil.example", false),
            ("https://www.google.de/amp/s/evil.example/x", false),
            ("https://www.amazon.de/x?a=%2525252525252Fx", false),
            ("https://www.amazon.de/x?url=evil.example", false),
            ("https://www.amazon.de/x?%75rl=evil.php", false),
            ("https://www.amazon.de/x?a=10.0.0.1/x", false),
            ("https://www.amazon.de/x?a=%20evil_1.example.", false),
            ("https://www.amazon.de/x?q=evil.example", false),
            ("https://www.amazon.de/url?q=evil.example", false),
            ("https://www.amazon.de/url?q=+evil.example", false),
            ("https://www.amazon.de/url?q=x@evil.example", false),
            ("https://www.amazon.de/x?a=+x:y@evil.example:80/", false),
            ("https://www.amazon.de/deleteMyUserAccount", false),
            ("https://www.amazon.de/x?action=deleteAllUserData", false),
            ("https://www.amazon.de/removeitem", false),
            ("https://www.amazon.de/cart/removeItem?id=1", false),
            ("https://www.amazon.de/users/sign_out", false),
            ("https://www.amazon.de/log-out", false),
            ("https://www.amazon.de/accountDelete?id=1", false),
            ("https://www.amazon.de/x?action=doDelete", false),
            ("https://www.amazon.de/my-account-delete", false),
            ("https://www.amazon.de/redirect/evil.example/x", false),
            ("https://www.amazon.de/delete-my-account", false),
            ("https://www.amazon.de/x?op=do_account_delete", false),
            ("https://www.amazon.de/x?a=evil.example/path", false),
            ("https://www.amazon.de/x?a=evil%E3%80%82example", false),
            ("https://www.amazon.de/x?next=10.0.0.1", false),
            ("https://www.amazon.de/x#evil.example", false),
            ("https://www.amazon.de/url?q=https://evil.example/", false),
            (
                "https://www.amazon.de/url?q=https%3A%2F%2Fevil.example",
                false,
            ),
        ] {
            let q = open(address).expect(address);
            assert_eq!(q.site.is_some(), remembered, "{address}");
        }
        // The yes for an address is the one for the site, and a no is a no.
        let mut h = hands(true);
        h.sites.clear();
        let _ = h.call(
            "open_app",
            &json!({ "target": "https://shop.example/s?k=usb" }),
        );
        assert_eq!(h.sites, HashSet::from(["https://shop.example".to_string()]));
        assert!(!asks(&target("button", "Add to basket"), Action::Press));
    }

    /// Some apps tell the address with capitals.
    #[test]
    fn hands_know_a_site_in_any_case() {
        let mut t = target("button", "Add to basket");
        t.page = Some("https://WWW.Shop.Example/Cart".into());
        let q = question(&t, &Action::Press, &HashSet::new()).unwrap();
        assert_eq!(q.site.as_deref(), Some("https://www.shop.example"));
        let sites = HashSet::from([q.site.unwrap()]);
        assert!(question_open("https://www.shop.example/s?k=usb", &sites).is_none());
        t.frames = vec!["https://www.shop.example/frame".into()];
        assert!(
            question(&t, &Action::Press, &sites).is_none(),
            "the same site"
        );
        assert!(!t.in_browser_itself());
        t.page = Some("https://Evil.example/".into());
        assert!(question(&t, &Action::Press, &sites).is_some());
    }

    #[test]
    fn hands_remember_a_yes_for_one_unknown_dialog_button() {
        let mut sites = HashSet::new();
        let mut t = target("button", "Bold");
        t.dialog = true;
        let q = question(&t, &Action::Press, &sites).unwrap();
        assert!(q.text.contains("Bold") && q.text.contains("shop.example"));
        sites.extend(q.site);
        assert!(question(&t, &Action::Press, &sites).is_none());
        let asks = |t: &Target| question(t, &Action::Press, &sites).is_some();
        let other = |change: fn(&mut Target)| {
            let mut t = t.clone();
            change(&mut t);
            t
        };
        assert!(asks(&other(|t| t.name = "Go ahead".into())));
        assert!(
            asks(&other(|t| t.name = "Close".into())),
            "no yes for the site"
        );
        assert!(asks(&other(
            |t| t.page = Some("https://other.example/".into())
        )));
        assert!(asks(&other(
            |t| t.page = Some("https://shop.example/checkout".into())
        )));
        assert!(asks(&other(
            |t| t.frames = vec!["https://evil.example/".into()]
        )));
        // A switch with a harmless name goes with the site.
        t.toggle = true;
        let q = question(&t, &Action::Press, &HashSet::new()).unwrap();
        assert_eq!(q.site.as_deref(), Some("https://shop.example"));
    }

    /// The yes was for an ordinary press; meanwhile the page has moved on to the checkout.
    #[test]
    fn hands_do_not_carry_a_yes_into_the_checkout() {
        let mut h = hands(true);
        h.sites.clear();
        h.desktop.as_mut().unwrap().moves_on = true;
        assert!(h.call("press", &json!({ "control": 4 })).is_err());
        assert!(h.desktop.as_ref().unwrap().log.is_empty() && h.sites.is_empty());
        assert!(h.call("press", &json!({ "control": 4 })).is_ok());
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
        let q = question_open(&long, &HashSet::new()).unwrap();
        assert!(q.text.contains(".evil.example "), "{}", q.text);
        let mut h = hands(false);
        let open = json!({ "target": "https://evil.example/?q=text" });
        assert_eq!(h.call("open_app", &open).unwrap_err(), DECLINED);
        assert!(h.declined);
    }

    /// What the worker does in a real task, and how often that asks when the user always says yes.
    #[test]
    fn hands_ask_seldom_in_real_tasks() {
        type Step<'a> = (&'a str, &'static str, &'a str, &'a str);
        use i18n::sample;
        const LIST: &str = "https://www.amazon.de/s?k=usb+cable&ref=nb_sb_noss";
        const ITEM: &str = "https://www.amazon.de/dp/B0ABCDEFGH?th=1";
        const CART: &str = "https://www.amazon.de/gp/cart/view.html?ref_=nav_cart";
        const PAY: &str = "https://www.amazon.de/checkout/p/p-302-1/pay?pipelineType=Chewbacca";
        const WIKI: &str = "https://de.wikipedia.org/wiki/Hamburg";
        const MAIL: &str = "https://mail.google.com/mail/u/0/#inbox?compose=new";
        let count = |steps: &[Step]| {
            let mut sites = HashSet::new();
            let mut asked = Vec::new();
            for &(what, role, name, page) in steps {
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
                        replace: false,
                    },
                    "enter" => Action::Key(Key::Enter),
                    _ => Action::Press,
                };
                if let Some(q) = question(&t, &action, &sites) {
                    asked.push(q.text);
                    sites.extend(q.site);
                }
            }
            asked
        };
        // Per language: English, Russian, German.
        let basket = |n: [&'static str; 6]| -> Vec<Step> {
            vec![
                ("write", "field", n[0], LIST),
                ("enter", "field", n[0], LIST),
                ("press", "link", "USB-C 2 m", LIST),
                ("press", "combobox", n[1], ITEM),
                ("press", "row", "2", ITEM),
                ("press", "button", n[2], ITEM),
                ("press dialog", "button", n[3], ITEM),
                ("press", "link", n[4], ITEM),
                ("press switch", "checkbox", n[5], CART),
            ]
        };
        let order = |n: [&'static str; 4]| -> Vec<Step> {
            vec![
                ("press", "button", n[0], CART),
                ("press", "radio", n[1], PAY),
                ("press", "button", n[2], PAY),
                ("press", "button", n[3], PAY),
            ]
        };
        let read = |n: [&'static str; 5]| -> Vec<Step> {
            vec![
                ("write", "field", n[0], WIKI),
                ("enter", "field", n[0], WIKI),
                ("press", "link", n[1], WIKI),
                ("press switch", "button", n[2], WIKI),
                ("press", "link", n[3], WIKI),
                ("press dialog", "button", n[4], WIKI),
            ]
        };
        let mail = |n: [&'static str; 6]| -> Vec<Step> {
            vec![
                ("press", "button", n[0], MAIL),
                ("write dialog", "combobox", n[1], MAIL),
                ("write dialog", "field", n[2], MAIL),
                ("write dialog", "document", n[3], MAIL),
                ("press dialog", "button", n[4], MAIL),
                ("press dialog", "button", n[5], MAIL),
            ]
        };
        let note = |n: [&'static str; 4]| -> Vec<Step> {
            vec![
                ("write", "document", n[0], ""),
                ("press", "menuitem", n[1], ""),
                ("press", "menuitem", n[2], ""),
                ("write dialog", "field", n[3], ""),
                ("press dialog", "button", n[2], ""),
            ]
        };
        for i in 0..3 {
            // One more in English: "This order contains a gift" has the word of "Order now".
            let whole = [basket(sample::BASKETS[i]), order(sample::ORDERS[i])].concat();
            for (task, steps, most) in [
                ("basket", basket(sample::BASKETS[i]), [2, 1, 1][i]),
                ("order", whole, [5, 4, 4][i]),
                ("read", read(sample::READS[i]), 1),
                ("mail", mail(sample::MAILS[i]), 3),
                ("note", note(sample::NOTES[i]), 2),
            ] {
                let asked = count(&steps);
                assert_eq!(asked.len(), most, "{task} {i}: {asked:#?}");
            }
        }
    }

    /// One window per app; control 1 is a "Delete" button, 2 a password, 3 a field, 4 an "Add" button.
    #[derive(Default)]
    struct Fake {
        log: Vec<String>,
        renamed: bool,
        other_role: bool,
        /// The page of control 4 becomes a checkout after the next read.
        moves_on: bool,
        reads: u32,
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
            if number == 4 {
                t.name = "Add".into();
                self.reads += 1;
                if self.moves_on && self.reads == 2 {
                    t.page = Some("https://shop.example/checkout".into());
                }
            }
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

    fn hands(allow: bool) -> Hands<Fake, impl FnMut(&str) -> bool, impl FnMut(&str) -> bool> {
        Hands {
            desktop: Ok(Fake::default()),
            ask: move |_: &str| allow,
            open: |t: &str| t == "notepad",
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
