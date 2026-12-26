//! `open_app` for the worker: a one-tool MCP server on stdio (`--mcp-launcher`).
//! The worker gets this instead of a shell, so it can start apps but cannot run commands or read
//! files. Launched apps run outside the job's process tree and survive its end.

use std::io::{BufRead, Read, Write};

use serde_json::{Value, json};

use crate::diagnostics::resolve_program;
use crate::{platform, settings};

/// While this file is in the work directory, `open_app` refuses: a DeskDive confirm card is open, or
/// the user has not given the desktop back since. The worker's stream reader writes and removes it.
pub const HOLD_FILE: &str = "hold";

/// Handles the launcher's two internal flags. `None`: these are not launcher arguments.
pub fn run_args(args: &[String]) -> Option<i32> {
    match args {
        [flag] if flag == "--mcp-launcher" => {
            serve();
            Some(0)
        }
        [flag, target] if flag == "--launch" => Some(i32::from(
            !(allowed(target) && platform::shell_open(target)),
        )),
        _ => None,
    }
}

/// Shells, terminals, script hosts and system tools, alone or with a suffix (`python3`, `git bash`).
/// Not a complete list: `runs_in_console` catches the command-line programs. The worker can still
/// reach a terminal through the Start menu, so this is one layer, next to DeskDive's own confirms.
const REFUSED: &[&str] = &[
    "alacritty",
    "bash",
    "cmd",
    "conemu",
    "conhost",
    "control",
    "debian",
    "git",
    "iterm",
    "kali",
    "kitty",
    "mmc",
    "msconfig",
    "mshta",
    "msiexec",
    "mintty",
    "node",
    "openconsole",
    "osascript",
    "perl",
    "powershell",
    "putty",
    "pwsh",
    "py",
    "python",
    "pythonw",
    "regedit",
    "regedt32",
    "regsvr32",
    "ruby",
    "rundll32",
    "script editor",
    "taskmgr",
    "terminal",
    "ubuntu",
    "wezterm",
    "windows terminal",
    "wscript",
    "wsl",
    "wt",
];

/// An app name or a web page. Paths, other URL schemes, arguments and `REFUSED` are refused.
fn allowed(target: &str) -> bool {
    if target.starts_with("https://") || target.starts_with("http://") {
        return !target.contains(|c: char| c.is_whitespace() || c.is_control() || c == '"');
    }
    // First: no path may reach the file system below (a UNC path would send credentials).
    if target.contains(|c: char| c.is_control() || "/\\:\"%".contains(c)) {
        return false;
    }
    // Windows ignores case and trailing dots and spaces in file names.
    let name = target
        .trim_matches(|c: char| c == '.' || c.is_whitespace())
        .to_lowercase();
    let name = name
        .strip_suffix(".exe")
        .or_else(|| name.strip_suffix(".app"))
        .unwrap_or(&name)
        .trim_end();
    !name.is_empty()
        && !name.starts_with('-')
        // Any other extension could be a script or a console (.bat, .msc).
        && !name.contains('.')
        && !REFUSED.iter().any(|r| {
            name.strip_prefix(r)
                .is_some_and(|rest| !rest.starts_with(char::is_alphabetic))
        })
        && !resolve_program(name).is_some_and(|p| runs_in_console(&p))
}

/// A batch file or a console-subsystem executable. A file that cannot be read counts as one.
/// Names that are not on PATH never get here: Windows app aliases and App Paths entries, and all
/// macOS bundles. For those only `REFUSED` applies.
fn runs_in_console(path: &std::path::Path) -> bool {
    let is_exe = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("exe"));
    if !is_exe {
        return path.is_file();
    }
    let mut head = Vec::new();
    let read = std::fs::File::open(path).and_then(|f| f.take(4096).read_to_end(&mut head));
    if read.is_err() {
        return true;
    }
    let bytes = |at: usize, n: usize| head.get(at..at + n);
    // PE header: its offset is at 0x3c; the subsystem field is 0x5c after it (3 = console).
    bytes(0x3c, 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
        .and_then(|pe| bytes(pe.checked_add(0x5c)?, 2))
        .is_some_and(|b| b == [3, 0])
}

/// Unknown counts as held.
fn held() -> bool {
    settings::default_path()
        .and_then(|p| p.parent()?.join("work").join(HOLD_FILE).try_exists().ok())
        .unwrap_or(true)
}

fn serve() {
    let stdin = std::io::stdin().lock();
    let mut stdout = std::io::stdout().lock();
    for line in stdin.lines() {
        let Ok(line) = line else { return };
        let Ok(request) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if let Some(reply) = answer(&request, held(), |t| {
            platform::launch_detached(&["--launch", t])
        }) && writeln!(stdout, "{reply}")
            .and_then(|()| stdout.flush())
            .is_err()
        {
            return;
        }
    }
}

/// `None` for notifications, which get no answer.
fn answer(request: &Value, held: bool, open: impl Fn(&str) -> bool) -> Option<Value> {
    let id = request.get("id")?;
    let result = match request["method"].as_str()? {
        "initialize" => json!({
            "protocolVersion": request["params"]["protocolVersion"],
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "manox", "version": env!("CARGO_PKG_VERSION") },
        }),
        "ping" => json!({}),
        "tools/list" => json!({ "tools": [{
            "name": "open_app",
            "description": "Start an app by its executable name (notepad, chrome, calc) or open an http(s) page in the default browser. No paths, no arguments, no shells or system tools.",
            "inputSchema": {
                "type": "object",
                "properties": { "target": { "type": "string" } },
                "required": ["target"],
                "additionalProperties": false,
            },
        }]}),
        "tools/call" if request["params"]["name"] == "open_app" => {
            let target = request["params"]["arguments"]["target"]
                .as_str()
                .unwrap_or_default();
            let (text, failed) = if held {
                ("refused: call session_status until deskdive is ready", true)
            } else if !allowed(target) {
                (
                    "refused: only an ordinary app name or an http(s) address",
                    true,
                )
            } else if open(target) {
                ("started", false)
            } else {
                ("not found", true)
            };
            json!({ "content": [{ "type": "text", "text": text }], "isError": failed })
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launcher_allows_names_and_web_pages_only() {
        for ok in [
            "notepad",
            "Google Chrome",
            "calc.exe",
            "explorer",
            "GitHub Desktop",
            "pycharm64",
            "https://ya.ru/?q=a",
        ] {
            assert!(allowed(ok), "{ok}");
        }
        for bad in [
            "",
            " ",
            "C:\\x.exe",
            "..\\x",
            "/bin/sh",
            "file:///c:/x",
            "ms-settings:",
            "%COMSPEC%",
            "-n",
            "cmd",
            "PowerShell.EXE",
            "pwsh. ",
            " wt",
            "python3",
            "Git Bash",
            "powershell_ise",
            "conhost",
            "taskmgr",
            "\\\\host\\share\\x",
            "run.bat",
            "services.msc",
            "cmd.exe.exe",
            "a\nb",
            "https://a b",
        ] {
            assert!(!allowed(bad), "{bad}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn launcher_refuses_console_programs_by_file_type() {
        // None of these is in `REFUSED`.
        for bad in [
            "netsh", "ftp", "reg", "wmic", "schtasks", "certutil", "curl",
        ] {
            assert!(
                resolve_program(bad).is_none() || !allowed(bad),
                "{bad} is a console program"
            );
        }
        assert!(!allowed("netsh"));
    }

    #[test]
    fn launcher_answers_mcp() {
        let ask = |v: Value| answer(&v, false, |t| t == "notepad");
        assert!(ask(json!({"method": "notifications/initialized"})).is_none());
        let list = ask(json!({"id": 1, "method": "tools/list"})).unwrap();
        assert_eq!(list["result"]["tools"][0]["name"], "open_app");
        let call = |target: &str| {
            ask(json!({"id": 2, "method": "tools/call", "params":
                {"name": "open_app", "arguments": {"target": target}}}))
            .unwrap()["result"]
                .clone()
        };
        assert_eq!(call("notepad")["isError"], false);
        let open = json!({"id": 2, "method": "tools/call", "params":
            {"name": "open_app", "arguments": {"target": "notepad"}}});
        let refused = answer(&open, true, |_| panic!("opened during a card")).unwrap();
        assert_eq!(refused["result"]["isError"], true);
        assert_eq!(call("nothere")["content"][0]["text"], "not found");
        assert_eq!(call("C:\\x.exe")["isError"], true);
        assert!(ask(json!({"id": 3, "method": "nope"})).unwrap()["error"].is_object());
    }
}
