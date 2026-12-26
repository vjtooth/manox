//! The hands: the worker's only MCP server (`--mcp-hands`, stdio). It runs inside the job's process
//! tree, so cancelling a job stops it at once. It works in the background: no pointer, no focus.
//!
//! This code, not the model, decides which actions need the user's permission, from the live name
//! of the control. It asks the core (`workers/ask.rs`); no answer means no.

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
    pub has_text: bool,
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

/// The question for the user, or `None` when the action needs no permission. When in doubt it asks:
/// this list of words is not complete, and a page can name a button as it likes.
fn question(t: &Target, action: &Action) -> Option<String> {
    let app = t.window.app.to_lowercase();
    let shell = SHELL_APPS.contains(&app.as_str());
    let ask = match action {
        Action::Press => {
            // Opening a list, choosing a tab and entering a field change nothing by themselves.
            let harmless = matches!(t.role, "tab" | "field" | "combobox" | "document");
            // The whole name: "Cancel subscription" is no way out.
            let name = t.name.trim().to_lowercase();
            let leaves = t.dialog && i18n::SAFE_IN_DIALOG.contains(&name.as_str());
            !leaves
                && (mentions(&t.name, i18n::RISKY)
                    || !harmless
                        && (t.name.is_empty()
                            || shell
                            || t.dialog && matches!(t.role, "button" | "link" | "menuitem")))
        }
        Action::Write { replace, .. } => {
            mentions(&t.name, i18n::RISKY_FIELDS) || *replace && t.role == "document" && t.has_text
        }
        // The address bar of a browser also searches, but it opens files and internal pages too.
        Action::Key(Key::Enter) => {
            shell
                || t.dialog
                || !matches!(t.role, "field" | "combobox")
                || mentions(&t.name, i18n::RISKY)
                || !mentions(&t.name, i18n::SEARCH_FIELDS)
                || mentions(&t.name, i18n::ADDRESS_FIELDS)
        }
        Action::Key(key) => *key == Key::Delete,
    };
    ask.then(|| {
        let name = clip(&t.name, 60);
        let window = clip(&t.window.title, 60);
        match action {
            Action::Press => i18n::ask_press(&name, &window),
            Action::Write { replace: true, .. } => i18n::ask_replace(&window),
            Action::Write { text, .. } => i18n::ask_write(&clip(text, 40), &name, &window),
            Action::Key(key) => {
                let key = KEYS.iter().find(|(_, k)| k == key).map_or("", |(n, _)| n);
                i18n::ask_key(key, &window)
            }
        }
    })
}

/// Whether a web address could carry text from the user's windows: all but a short bare domain and a
/// search, which goes to the search engine only.
fn carries_data(target: &str) -> bool {
    const SEARCHES: &[&str] = &[
        "google.com/search?",
        "google.de/search?",
        "google.ru/search?",
        "bing.com/search?",
        "duckduckgo.com/?",
        "ya.ru/search?",
        "yandex.ru/search?",
        "youtube.com/results?",
    ];
    let Some((_, address)) = target.split_once("://") else {
        return false; // an app name
    };
    let address = address.strip_prefix("www.").unwrap_or(address);
    let search = SEARCHES.iter().any(|s| address.starts_with(s));
    let host = address.strip_suffix('/').unwrap_or(address);
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '.';
    let bare = host.len() <= 30 && host.chars().all(plain) && host.matches('.').count() == 1;
    !search && !bare
}

/// One line of at most `max` characters.
fn clip(text: &str, max: usize) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= max {
        return line;
    }
    line.chars().take(max - 1).chain(['…']).collect()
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
        if let Some(question) = question(&target, action) {
            if !(self.ask)(&question) {
                self.declined = true;
                return Err(DECLINED.into());
            }
            // The permission is for the control the user read about, not for what it became since.
            let now = self.desktop()?.target(number)?;
            if (now.window.id, &now.name, now.has_text)
                != (target.window.id, &target.name, target.has_text)
            {
                return Err("the control has changed: look at the window again".into());
            }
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
                    Err("refused: only an ordinary app name or an http(s) address".into())
                } else if carries_data(target) && !(self.ask)(&i18n::ask_open(&clip(target, 120))) {
                    self.declined = true;
                    Err(DECLINED.into())
                } else if (self.open)(target) {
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
            has_text: false,
        }
    }

    fn asks(t: &Target, action: Action) -> bool {
        question(t, &action).is_some()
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
        for name in ["New tab", "Bold", "Next", "Player", "Senior"] {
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
        page.has_text = true;
        assert!(asks(&page, write(true)));
        assert!(!asks(&page, write(false)));
    }

    #[test]
    fn hands_ask_before_an_address_with_data() {
        for quiet in [
            "notepad",
            "https://ya.ru",
            "https://www.wikipedia.org/",
            "https://www.google.com/search?q=weather+hamburg",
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
            "https://google.com.evil.example/search?q=text",
            &long,
        ] {
            assert!(carries_data(asks), "{asks}");
        }
        let mut h = hands(false);
        let open = json!({ "target": "https://evil.example/?q=text" });
        assert_eq!(h.call("open_app", &open).unwrap_err(), DECLINED);
        assert!(h.declined);
    }

    /// One window per app; control 1 is a "Delete" button, 2 a password, 3 a field.
    #[derive(Default)]
    struct Fake {
        log: Vec<String>,
        renamed: bool,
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
                if number == 3 { "Name" } else { "Delete" },
            );
            t.password = number == 2;
            if renamed {
                t.name = "Delete all".into();
            }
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
