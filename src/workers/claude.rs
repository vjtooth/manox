//! Claude Code as the brain of a job: one `claude -p` process per task, with Manox's own hands as its
//! only tools. It uses the user's own sign-in; Manox passes it no keys.

use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::process::Stdio;

use serde_json::{Value, json};
use tokio::io::{AsyncWriteExt, BufReader};
use tokio::process::{ChildStdout, Command};
use tokio::sync::mpsc::UnboundedSender;

use super::ask::{self, Desk};
use super::{Outcome, Progress, RULES, Sites, Worker, clip, next_line, tool_step, work_dir};
use crate::diagnostics::resolve_program;
use crate::{i18n, platform};

pub struct Claude {
    program: String,
}

impl Default for Claude {
    fn default() -> Self {
        Self {
            program: "claude".into(),
        }
    }
}

impl Worker for Claude {
    fn run(
        &self,
        task: String,
        sites: Sites,
        progress: UnboundedSender<Progress>,
    ) -> Pin<Box<dyn Future<Output = Outcome> + Send>> {
        Box::pin(run(self.program.clone(), task, sites, progress))
    }
}

async fn run(
    program: String,
    task: String,
    sites: Sites,
    progress: UnboundedSender<Progress>,
) -> Outcome {
    let program = resolve_program(&program).ok_or(i18n::WORKER_MISSING)?;
    let work = prepare_work_dir().map_err(|_| i18n::WORKER_WORK_DIR)?;
    run_in(&work, &program, task, sites, progress).await
}

async fn run_in(
    work: &Path,
    program: &Path,
    task: String,
    sites: Sites,
    progress: UnboundedSender<Progress>,
) -> Outcome {
    let desk = Desk::open(sites).await.map_err(|_| i18n::WORKER_START)?;
    let env = desk.env().map_err(|_| i18n::WORKER_START)?;
    let mut tree =
        platform::spawn_tree(command(program, work).env(ask::ENV, env)).map_err(|e| {
            match e.kind() {
                std::io::ErrorKind::NotFound => i18n::WORKER_MISSING,
                _ => i18n::WORKER_START,
            }
        })?;
    let (Some(mut stdin), Some(stdout)) = (tree.child.stdin.take(), tree.child.stdout.take())
    else {
        return Err(i18n::WORKER_START.into());
    };
    let line = json!({ "type": "user", "message": {
        "role": "user", "content": [{ "type": "text", "text": task }],
    }});
    stdin
        .write_all(format!("{line}\n").as_bytes())
        .await
        .map_err(|_| i18n::WORKER_CRASHED)?;
    drop(stdin); // one task per process

    tokio::select! {
        outcome = read(stdout, &progress) => outcome,
        () = desk.serve(&progress) => Err(i18n::WORKER_CRASHED.into()),
    }
}

async fn read(stdout: ChildStdout, progress: &UnboundedSender<Progress>) -> Outcome {
    let mut stdout = BufReader::new(stdout);
    while let Some(line) = next_line(&mut stdout)
        .await
        .map_err(|_| i18n::WORKER_LONG_LINE)?
    {
        let Ok(msg) = serde_json::from_slice::<Value>(&line) else {
            continue;
        };
        let (steps, outcome) = feed(&msg);
        for (text, action) in steps {
            let _ = progress.send(Progress::Step { text, action });
        }
        if let Some(outcome) = outcome {
            return outcome;
        }
    }
    Err(i18n::WORKER_CRASHED.into())
}

/// `program` can be npm's `claude.cmd`: `Command` then quotes the arguments for `cmd.exe`, which
/// works as long as none of them has a line break.
fn command(program: &Path, work: &Path) -> Command {
    let mut cmd = Command::new(program);
    cmd.args(["-p", "--verbose", "--model", "sonnet"])
        .args(["--input-format", "stream-json"])
        .args(["--output-format", "stream-json"])
        // No built-in tools at all: no shell, no file access.
        .args(["--tools", ""])
        .args(["--allowedTools", "mcp__manox"])
        .args(["--permission-mode", "dontAsk"])
        .args(["--mcp-config", "mcp.json", "--strict-mcp-config"])
        // The user's own hooks, plugins and skills must not change how the worker behaves.
        .args(["--setting-sources", "", "--disable-slash-commands"])
        .arg("--no-session-persistence")
        .args(["--append-system-prompt", RULES])
        // It would give up a call before the time in `mcp.json`.
        .env_remove("CLAUDE_CODE_MCP_TOOL_IDLE_TIMEOUT")
        .current_dir(work)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    cmd
}

/// The work directory with our MCP config in it.
fn prepare_work_dir() -> std::io::Result<PathBuf> {
    let dir = work_dir()?;
    let config = json!({ "mcpServers": {
        // Claude Code fills in the variable: the port is another one for every job.
        "manox": {
            "command": std::env::current_exe()?,
            "args": ["--mcp-hands"],
            "env": { ask::ENV: format!("${{{}}}", ask::ENV) },
            // As long as the job may take, whatever the user's environment says: a call given up
            // while its question is open could still act on a late yes.
            "timeout": super::LIMIT.as_millis() as u64,
        },
    }});
    std::fs::write(dir.join("mcp.json"), config.to_string())?;
    Ok(dir)
}

/// Turns one stream-json message into steps (`text`, `action`) and the final outcome.
fn feed(msg: &Value) -> (Vec<(String, bool)>, Option<Outcome>) {
    let mut out = Vec::new();
    match msg["type"].as_str() {
        Some("system") if msg["subtype"] == "init" => {
            let failed = msg["mcp_servers"]
                .as_array()
                .is_some_and(|servers| servers.iter().any(|s| s["status"] == "failed"));
            if failed {
                return (out, Some(Err(i18n::WORKER_NO_HANDS.into())));
            }
        }
        Some("assistant") => {
            for block in blocks(msg) {
                match block["type"].as_str() {
                    Some("tool_use") => {
                        let step = block["name"]
                            .as_str()
                            .and_then(|name| name.strip_prefix("mcp__manox__"))
                            .and_then(|tool| tool_step(tool, &block["input"]));
                        out.extend(step.map(|text| (text, true)));
                    }
                    Some("text") => {
                        let text = clip(block["text"].as_str().unwrap_or_default());
                        if !text.is_empty() {
                            out.push((text, false));
                        }
                    }
                    _ => {}
                }
            }
        }
        Some("result") => {
            let text = msg["result"].as_str().unwrap_or_default().trim();
            let ok = msg["subtype"] == "success" && msg["is_error"] == false;
            return (
                out,
                Some(if ok && !text.is_empty() {
                    Ok(text.into())
                } else if text.contains("/login") {
                    Err(i18n::WORKER_CLAUDE_LOGIN.into())
                } else if text.is_empty() {
                    Err(i18n::WORKER_FAILED.into())
                } else {
                    Err(clip(text))
                }),
            );
        }
        _ => {}
    }
    (out, None)
}

fn blocks(msg: &Value) -> &[Value] {
    msg["message"]["content"]
        .as_array()
        .map_or(&[], Vec::as_slice)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_stream_steps_and_result() {
        let tool = |name: &str, input: Value| {
            feed(&json!({"type": "assistant", "message": {"content": [
                {"type": "thinking", "thinking": ""},
                {"type": "tool_use", "id": "t", "name": name, "input": input}]}}))
            .0
        };
        let init = json!({"type": "system", "subtype": "init",
            "mcp_servers": [{"name": "manox", "status": "connected"}]});
        assert_eq!(feed(&init), (vec![], None));
        assert_eq!(
            tool("mcp__manox__open_app", json!({"target": "notepad"})),
            [(format!("{} notepad", i18n::STEP_LAUNCH), true)]
        );
        assert_eq!(
            tool("mcp__manox__look", json!({"window": 1})),
            [(i18n::STEP_OBSERVE.into(), true)]
        );
        assert_eq!(
            tool(
                "mcp__manox__write",
                json!({"control": 1, "text": "private"})
            ),
            [(i18n::STEP_TYPE.into(), true)]
        );
        let say = json!({"type": "assistant", "message": {"content": [
            {"type": "text", "text": "almost\n there"}]}});
        assert_eq!(feed(&say).0, [("almost there".into(), false)]);
        assert_eq!(
            feed(
                &json!({"type": "result", "subtype": "success", "is_error": false, "result": " Opened. "})
            ),
            (vec![], Some(Ok("Opened.".into())))
        );
    }

    /// npm installs `claude.cmd`; the empty arguments and the rules must pass through `cmd.exe`.
    #[cfg(windows)]
    #[tokio::test]
    async fn claude_cmd_shim_gets_every_argument() {
        let dir = std::env::temp_dir().join(format!("manox-claude-shim-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let shim = dir.join("claude.cmd");
        std::fs::write(&shim, "@echo off\r\necho %*\r\n").unwrap();
        let out = command(&shim, &dir)
            .stderr(Stdio::piped())
            .output()
            .await
            .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let line = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success(), "{out:?}");
        assert!(line.contains(r#"--tools "" --allowedTools"#), "{line}");
        assert!(line.contains(r#"--setting-sources "" --disable"#), "{line}");
        assert!(line.contains(RULES), "{line}");
    }

    /// A cancel drops the future in the middle of the task; nothing of the job may remain.
    #[cfg(windows)]
    #[tokio::test]
    async fn claude_cancel_kills_the_job() {
        let dir = std::env::temp_dir().join(format!("manox-claude-cancel-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let event = json!({"type": "assistant", "message": {"content": [
            {"type": "tool_use", "id": "t", "name": "mcp__manox__look", "input": {}}]}});
        std::fs::write(dir.join("event"), event.to_string()).unwrap();
        let shim = dir.join("claude.cmd");
        // `node` in the real one: a child of the batch file that goes on working.
        let script = "Set-Content '%~dp0pid' $PID; Get-Content '%~dp0event'; Start-Sleep 60";
        std::fs::write(
            &shim,
            format!("@echo off\r\npowershell -NoProfile -Command \"{script}\"\r\n"),
        )
        .unwrap();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        // Not `run`: it would write the `mcp.json` of an installed Manox.
        let job = run_in(&dir, &shim, "x".into(), None, tx);
        let step = tokio::time::timeout(std::time::Duration::from_secs(30), async {
            tokio::select! {
                outcome = job => panic!("ended by itself: {outcome:?}"),
                step = rx.recv() => step,
            }
        })
        .await
        .unwrap();
        assert!(matches!(step, Some(Progress::Step { action: true, .. })));
        // `select!` has dropped the job. `taskkill` fails if the process is gone.
        let pid = std::fs::read_to_string(dir.join("pid")).unwrap();
        let kill = Command::new("taskkill")
            .args(["/F", "/PID", pid.trim()])
            .output()
            .await
            .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(!kill.status.success(), "the worker outlived the cancel");
    }

    #[test]
    fn claude_stream_failures() {
        let result = |subtype: &str, is_error: bool, text: &str| {
            feed(&json!({"type": "result", "subtype": subtype, "is_error": is_error, "result": text}))
                .1
                .unwrap()
        };
        assert_eq!(
            result("success", true, "Not logged in · Please run /login"),
            Err(i18n::WORKER_CLAUDE_LOGIN.into())
        );
        assert_eq!(
            result("error_max_turns", true, ""),
            Err(i18n::WORKER_FAILED.into())
        );
        let busy = json!({"type": "system", "subtype": "init",
            "mcp_servers": [{"name": "manox", "status": "failed"}]});
        assert_eq!(feed(&busy).1, Some(Err(i18n::WORKER_NO_HANDS.into())));
    }

    #[tokio::test]
    async fn claude_missing_cli_says_so() {
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        assert_eq!(
            run("manox-no-such-claude".into(), "x".into(), None, tx).await,
            Err(i18n::WORKER_MISSING.into())
        );
    }
}
