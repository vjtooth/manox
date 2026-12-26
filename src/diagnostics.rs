//! `manox --diagnose [--json]`: is this machine ready for Manox?

use std::path::PathBuf;
use std::time::Duration;

use serde::Serialize;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

use crate::i18n;
use crate::secrets::Secrets;

const LIMIT: Duration = Duration::from_secs(5);
const REQUIRED_TOOLS: [&str; 2] = ["desktop_observe", "desktop_act"];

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
    let (mic, gemini, openrouter, deskdive, claude) = tokio::join!(
        bounded("microphone", blocking(microphone)),
        bounded("gemini_key", blocking(|| key("gemini", Status::Fail))),
        bounded(
            "openrouter_key",
            blocking(|| key("openrouter", Status::Warn))
        ),
        bounded("deskdive", probe_mcp("deskdive", &["mcp"], LIMIT)),
        bounded("claude", claude()),
    );
    vec![mic, gemini, openrouter, deskdive, claude]
}

async fn bounded(id: &'static str, check: impl Future<Output = Outcome>) -> Check {
    // probe_mcp enforces LIMIT itself (and kills its child); this outer bound is a backstop.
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
        return (Status::Fail, i18n::WORKER_CLAUDE_MISSING.into());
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
            (Status::Fail, i18n::WORKER_CLAUDE_MISSING.into())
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

/// Starts an MCP server over stdio, asks for its tool list, and kills it afterwards.
async fn probe_mcp(program: &str, args: &[&str], limit: Duration) -> Outcome {
    let Some(program) = resolve_program(program) else {
        return (Status::Fail, i18n::DIAG_DESKDIVE_MISSING.into());
    };
    let spawned = Command::new(program)
        .args(args)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .spawn();
    let mut child = match spawned {
        Ok(child) => child,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return (Status::Fail, i18n::DIAG_DESKDIVE_MISSING.into());
        }
        Err(_) => return (Status::Fail, i18n::DIAG_DESKDIVE_ERROR.into()),
    };
    let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        return (Status::Fail, i18n::DIAG_INTERNAL.into());
    };

    let talk = async move {
        let requests = [
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": {"name": "manox", "version": env!("CARGO_PKG_VERSION")},
            }}),
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
        ];
        for request in requests {
            stdin
                .write_all(format!("{request}\n").as_bytes())
                .await
                .ok()?;
        }
        stdin.flush().await.ok()?;
        let mut reply = McpReply::default();
        // Split on bytes: log lines in a legacy code page must not end the read.
        let mut lines = BufReader::new(stdout).split(b'\n');
        while let Some(line) = lines.next_segment().await.ok()? {
            if reply.feed(&String::from_utf8_lossy(&line)) {
                return Some(reply);
            }
        }
        None // stdout closed before the tools/list answer
    };

    let result = tokio::time::timeout(limit, talk).await;
    // A .cmd shim runs DeskDive as a grandchild, so kill the whole tree, then the child itself.
    if let Some(pid) = child.id() {
        crate::platform::kill_process_tree(pid);
    }
    let _ = child.kill().await;
    match result {
        Err(_) => (Status::Fail, i18n::DIAG_TIMEOUT.into()),
        Ok(None) => (Status::Fail, i18n::DIAG_DESKDIVE_ERROR.into()),
        Ok(Some(reply)) => reply.verdict(),
    }
}

/// What the MCP server said in answer to `initialize` (id 1) and `tools/list` (id 2).
#[derive(Debug, Default)]
pub struct McpReply {
    pub version: Option<String>,
    pub tools: Option<Vec<String>>,
}

impl McpReply {
    /// Feeds one stdout line. Lines that are not JSON are skipped. Returns true once tools/list answered.
    pub fn feed(&mut self, line: &str) -> bool {
        let Ok(msg) = serde_json::from_str::<Value>(line) else {
            return false;
        };
        if msg.get("method").is_some() {
            return false; // a request or notification from the server, not a response
        }
        match msg.get("id").and_then(Value::as_i64) {
            Some(1) => {
                self.version = msg
                    .pointer("/result/serverInfo/version")
                    .and_then(Value::as_str)
                    .map(String::from);
                false
            }
            Some(2) => {
                let names = msg
                    .pointer("/result/tools")
                    .and_then(Value::as_array)
                    .map(|tools| {
                        tools
                            .iter()
                            .filter_map(|t| t.get("name")?.as_str().map(String::from))
                            .collect()
                    })
                    .unwrap_or_default();
                self.tools = Some(names);
                true
            }
            _ => false,
        }
    }

    pub fn verdict(&self) -> Outcome {
        let tools = self.tools.as_deref().unwrap_or_default();
        if !REQUIRED_TOOLS.iter().all(|r| tools.iter().any(|t| t == r)) {
            return (Status::Fail, i18n::DIAG_DESKDIVE_NO_TOOLS.into());
        }
        let version = self.version.as_deref().unwrap_or("?");
        (
            Status::Ok,
            format!("DeskDive {version}, {}: {}", i18n::DIAG_TOOLS, tools.len()),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = include_str!("../fixtures/deskdive_mcp_0.4.1.jsonl");

    fn feed_all(text: &str) -> McpReply {
        let mut reply = McpReply::default();
        for line in text.lines() {
            if reply.feed(line) {
                break;
            }
        }
        reply
    }

    #[test]
    fn diagnostics_parses_deskdive_fixture() {
        let reply = feed_all(FIXTURE);
        assert_eq!(reply.version.as_deref(), Some("0.4.1"));
        let tools = reply.tools.as_ref().unwrap();
        assert!(tools.iter().any(|t| t == "desktop_observe"));
        assert!(tools.iter().any(|t| t == "desktop_act"));
        let (status, detail) = reply.verdict();
        assert_eq!(status, Status::Ok);
        assert!(detail.contains("0.4.1"), "{detail}");
    }

    #[test]
    fn diagnostics_skips_log_lines_and_requests() {
        let text = format!(
            "starting deskdive...\n{}\n{FIXTURE}",
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#
        );
        assert_eq!(feed_all(&text).verdict().0, Status::Ok);
    }

    #[test]
    fn diagnostics_fails_without_required_tools() {
        let reply =
            feed_all(r#"{"jsonrpc":"2.0","id":2,"result":{"tools":[{"name":"desktop_observe"}]}}"#);
        assert_eq!(reply.verdict().0, Status::Fail);
        let reply = feed_all(r#"{"jsonrpc":"2.0","id":2,"error":{"code":-1,"message":"x"}}"#);
        assert_eq!(reply.verdict().0, Status::Fail);
    }

    #[tokio::test]
    async fn diagnostics_missing_program_says_install() {
        let (status, detail) = probe_mcp("manox-no-such-program", &[], LIMIT).await;
        assert_eq!(status, Status::Fail);
        assert_eq!(detail, i18n::DIAG_DESKDIVE_MISSING);
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn diagnostics_finds_and_runs_cmd_shim() {
        let dir = std::env::temp_dir().join(format!("manox-shim-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // cmd reads scripts in the OEM code page, so keep paths inside the script ASCII-free (%~dp0).
        std::fs::write(dir.join("fixture.jsonl"), FIXTURE).unwrap();
        // Prints the captured answers, then keeps running like a real server would.
        let script = "@type \"%~dp0fixture.jsonl\"\r\n@ping -n 30 127.0.0.1 >nul\r\n";
        std::fs::write(dir.join("fakedd.cmd"), script).unwrap();

        let found = search_path("fakedd", dir.as_os_str(), ".COM;.EXE;.BAT;.CMD").unwrap();
        // Windows paths are case-insensitive; PATHEXT gives the extension in upper case.
        assert!(
            found
                .to_string_lossy()
                .eq_ignore_ascii_case(&dir.join("fakedd.cmd").to_string_lossy())
        );
        assert_eq!(search_path("nothere", dir.as_os_str(), ".EXE;.CMD"), None);
        // Tests run in the repository root, which holds Cargo.toml: a relative "." entry must not find it.
        assert_eq!(
            search_path("Cargo", std::ffi::OsStr::new("."), ".TOML"),
            None
        );

        let (status, detail) = probe_mcp(found.to_str().unwrap(), &[], LIMIT).await;
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(status, Status::Ok, "{detail}");
        assert!(detail.contains("0.4.1"), "{detail}");
    }

    #[tokio::test]
    async fn diagnostics_hanging_server_times_out() {
        // A child that prints non-JSON (or nothing) and never answers.
        #[cfg(windows)]
        let (program, args) = ("ping", &["-n", "30", "127.0.0.1"][..]);
        #[cfg(not(windows))]
        let (program, args) = ("sleep", &["30"][..]);
        let started = std::time::Instant::now();
        let (status, detail) = probe_mcp(program, args, Duration::from_millis(1500)).await;
        assert_eq!(
            (status, detail.as_str()),
            (Status::Fail, i18n::DIAG_TIMEOUT)
        );
        assert!(started.elapsed() < Duration::from_secs(5));
    }
}
