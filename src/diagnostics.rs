//! `manox --diagnose [--json]`: is this machine ready for Manox?

use std::path::PathBuf;
use std::time::Duration;

use serde::Serialize;
use serde_json::json;
use tokio::process::Command;

use crate::hands::Desktop;
use crate::i18n;
use crate::secrets::Secrets;

const LIMIT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Ok,
    Warn,
    Fail,
}

#[derive(Debug, Serialize)]
pub struct Check {
    pub id: &'static str,
    pub status: Status,
    pub detail: String,
}

type Outcome = (Status, String);

/// Runs every check and prints the report. Returns the process exit code.
pub fn run(as_json: bool) -> i32 {
    let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
    let checks = rt.block_on(all_checks());
    // A check stuck in a blocking call must not hold up exit.
    rt.shutdown_background();

    let ok = checks.iter().all(|c| c.status != Status::Fail);
    if as_json {
        println!("{}", json!({ "checks": checks, "ok": ok }));
    } else {
        for c in &checks {
            let status = serde_json::to_value(c.status).unwrap();
            println!("{:<5} {:<15} {}", status.as_str().unwrap(), c.id, c.detail);
        }
    }
    if ok { 0 } else { 1 }
}

async fn all_checks() -> Vec<Check> {
    let (mic, gemini, openrouter, hands, claude) = tokio::join!(
        bounded("microphone", blocking(microphone)),
        bounded("gemini_key", blocking(|| key("gemini", Status::Fail))),
        bounded(
            "openrouter_key",
            blocking(|| key("openrouter", Status::Warn))
        ),
        bounded("hands", blocking(hands)),
        bounded("claude", claude()),
    );
    vec![mic, gemini, openrouter, hands, claude]
}

async fn bounded(id: &'static str, check: impl Future<Output = Outcome>) -> Check {
    // The checks enforce LIMIT themselves; this outer bound is a backstop.
    let (status, detail) = tokio::time::timeout(LIMIT + Duration::from_secs(1), check)
        .await
        .unwrap_or_else(|_| (Status::Fail, i18n::DIAG_TIMEOUT.into()));
    Check { id, status, detail }
}

async fn blocking(f: impl FnOnce() -> Outcome + Send + 'static) -> Outcome {
    match tokio::time::timeout(LIMIT, tokio::task::spawn_blocking(f)).await {
        Ok(Ok(outcome)) => outcome,
        Ok(Err(_)) => (Status::Fail, i18n::DIAG_INTERNAL.into()),
        Err(_) => (Status::Fail, i18n::DIAG_TIMEOUT.into()),
    }
}

fn microphone() -> Outcome {
    use cpal::traits::{DeviceTrait, HostTrait};
    let Some(device) = cpal::default_host().default_input_device() else {
        return (Status::Fail, i18n::DIAG_MIC_MISSING.into());
    };
    match device.default_input_config() {
        Ok(config) => (
            Status::Ok,
            format!("{device}, {} {}", config.sample_rate(), i18n::DIAG_HZ),
        ),
        Err(_) => (Status::Fail, i18n::DIAG_MIC_ERROR.into()),
    }
}

/// Whether Manox can see the windows of this desktop.
fn hands() -> Outcome {
    match crate::platform::desktop() {
        Ok(mut desktop) => (
            Status::Ok,
            format!("{}: {}", i18n::DIAG_WINDOWS, desktop.windows().len()),
        ),
        Err(_) => (Status::Fail, i18n::DIAG_NO_HANDS.into()),
    }
}

/// Reports only whether the key exists, never its value.
fn key(name: &str, when_missing: Status) -> Outcome {
    match Secrets::os().and_then(|s| s.has(name)) {
        Ok(true) => (Status::Ok, i18n::DIAG_KEY_SET.into()),
        Ok(false) => (when_missing, i18n::DIAG_KEY_MISSING.into()),
        Err(_) => (Status::Fail, i18n::DIAG_KEYCHAIN_ERROR.into()),
    }
}

/// Claude Code is the only worker until M3, so a missing CLI is a failure.
async fn claude() -> Outcome {
    let Some(program) = resolve_program("claude") else {
        return (Status::Fail, i18n::worker_missing("Claude Code"));
    };
    let run = Command::new(program)
        .arg("--version")
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true)
        .output();
    match tokio::time::timeout(LIMIT, run).await {
        Err(_) => (Status::Fail, i18n::DIAG_TIMEOUT.into()),
        Ok(Ok(o)) if o.status.success() => (
            Status::Ok,
            String::from_utf8_lossy(&o.stdout).trim().to_string(),
        ),
        Ok(Err(e)) if e.kind() == std::io::ErrorKind::NotFound => {
            (Status::Fail, i18n::worker_missing("Claude Code"))
        }
        Ok(_) => (Status::Fail, i18n::DIAG_CLAUDE_ERROR.into()),
    }
}

/// Finds `program` like a shell would. On Windows that includes `.cmd`/`.bat` shims through
/// PATHEXT, which `Command` alone does not search for.
pub fn resolve_program(program: &str) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let pathext = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
        search_path(program, &path, &pathext)
    }
    #[cfg(not(windows))]
    {
        Some(PathBuf::from(program)) // Command searches PATH itself
    }
}

#[cfg(windows)]
fn search_path(program: &str, path: &std::ffi::OsStr, pathext: &str) -> Option<PathBuf> {
    let given = std::path::Path::new(program);
    if given.components().count() > 1 {
        return (given.is_absolute() && given.is_file()).then(|| given.to_path_buf());
    }
    let has_ext = given.extension().is_some();
    std::env::split_paths(path).find_map(|dir| {
        // Empty or relative PATH entries resolve against the current directory: skip them (CWE-427).
        if !dir.is_absolute() {
            return None;
        }
        let exact = has_ext.then(|| dir.join(program));
        exact
            .into_iter()
            .chain(
                pathext
                    .split(';')
                    .filter(|e| !e.is_empty())
                    .map(|e| dir.join(format!("{program}{e}"))),
            )
            .find(|c| c.is_file())
    })
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn diagnostics_finds_cmd_shims() {
        let dir = std::env::temp_dir().join(format!("manox-shim-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("shim.cmd"), "").unwrap();
        let found = search_path("shim", dir.as_os_str(), ".COM;.EXE;.BAT;.CMD");
        let missing = search_path("nothere", dir.as_os_str(), ".EXE;.CMD");
        let _ = std::fs::remove_dir_all(&dir);
        // Windows paths are case-insensitive; PATHEXT gives the extension in upper case.
        assert!(
            found
                .unwrap()
                .to_string_lossy()
                .eq_ignore_ascii_case(&dir.join("shim.cmd").to_string_lossy())
        );
        assert_eq!(missing, None);
        // Tests run in the repository root, which holds Cargo.toml: a relative "." entry must not find it.
        assert_eq!(
            search_path("Cargo", std::ffi::OsStr::new("."), ".TOML"),
            None
        );
    }
}
