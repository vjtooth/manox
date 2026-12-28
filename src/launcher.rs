//! What `open_app` may start. The worker gets it instead of a shell, so it can start apps but cannot
//! run commands or read files. The core does the launch (`workers/ask.rs`), so the
//! app is outside the process tree of the job and survives its end.

use std::io::Read;

use crate::diagnostics::resolve_program;
use crate::{hands, platform};

/// Handles the two internal flags of the hands. `None`: these are not such arguments.
pub fn run_args(args: &[String]) -> Option<i32> {
    match args {
        [flag] if flag == "--mcp-hands" => {
            hands::serve();
            Some(0)
        }
        [flag, target] if flag == "--launch" => Some(i32::from(
            !(allowed(target) && leave_start_dir() && platform::shell_open(target)),
        )),
        _ => None,
    }
}

/// The system also looks for a bare name in the current directory. That must be one where neither a
/// download nor a process of the job can put a program: not the one Manox was started in, and not
/// the work directory of the job.
fn leave_start_dir() -> bool {
    platform::system_dir().is_some_and(|dir| std::env::set_current_dir(dir).is_ok())
}

/// Shells, terminals, script hosts and system tools, alone or with a suffix (`python3`, `git bash`).
/// Not a complete list: `runs_in_console` catches the command-line programs. The hands also never
/// touch the windows of these programs, and ask before a press that starts one in the desktop shell.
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

/// Whether `name` (lower case, no extension) is one of `REFUSED`.
pub fn refused(name: &str) -> bool {
    REFUSED.iter().any(|r| {
        name.strip_prefix(r)
            .is_some_and(|rest| !rest.starts_with(char::is_alphabetic))
    })
}

/// The name of an app as the hands see it: lower case, no extension.
pub fn app_name(target: &str) -> String {
    // Windows ignores case and trailing dots and spaces in file names.
    let name = target
        .trim_matches(|c: char| c == '.' || c.is_whitespace())
        .to_lowercase();
    name.strip_suffix(".exe")
        .or_else(|| name.strip_suffix(".app"))
        .unwrap_or(&name)
        .trim_end()
        .into()
}

/// An app name or a web page. Paths, other URL schemes, arguments and `REFUSED` are refused.
pub fn allowed(target: &str) -> bool {
    if target.starts_with("https://") || target.starts_with("http://") {
        // A plain host only: browsers read `\`, `@`, `%` and an empty host in ways of their own, and
        // the question must name the host they go to. ASCII only: letters of other alphabets can look
        // the same, so such a host goes as `xn--`.
        let host = target.split(['/', '?', '#']).nth(2).unwrap_or_default();
        let plain = |c: char| c.is_ascii_alphanumeric() || "-._:[]".contains(c);
        return host.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '[')
            && host.chars().all(plain)
            && !target.contains(|c: char| c.is_whitespace() || c.is_control() || c == '"');
    }
    // First: no path may reach the file system below (a UNC path would send credentials).
    if target.contains(|c: char| c.is_control() || "/\\:\"%".contains(c)) {
        return false;
    }
    let name = &*app_name(target);
    !name.is_empty()
        && !name.starts_with('-')
        // Any other extension could be a script or a console (.bat, .msc).
        && !name.contains('.')
        && !refused(name)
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
            "https://ya.ru/?q=\u{e9}",
            "https://xn--e1afmkfd.xn--p1ai/",
        ] {
            assert!(allowed(ok), "{ok}");
        }
        for bad in [
            "",
            "https://",
            "https:///evil.example",
            "https://google.com@evil.example/",
            "https://evil.example\\@google.com/",
            "https://evil%2eexample/",
            // Cyrillic letters: one that looks like a Latin one, and a whole name.
            "https://p\u{430}ypal.example/",
            "https://\u{440}\u{444}.example/",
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
}
