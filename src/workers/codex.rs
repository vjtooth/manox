//! Codex as the brain of a job: one `codex exec` process per task, with Manox's own hands as its MCP
//! server. It uses the user's own sign-in; Manox passes it no keys.
//!
//! Codex has no switch for "no tools of your own". Each one is switched off by name, the sandbox is
//! read-only, and everything in its event stream that is not known here ends the job.

use std::path::Path;
use std::pin::Pin;
use std::process::Stdio;

use serde_json::Value;
use tokio::io::{AsyncRead, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc::UnboundedSender;

use super::ask::{self, Desk};
use super::{
    Outcome, Progress, RULES, Sites, TooLong, Worker, clip, next_line, tool_step, work_dir,
};
use crate::diagnostics::resolve_program;
use crate::{i18n, platform};

/// The name in the texts for the user.
const NAME: &str = "Codex";

/// Codex refuses to start if it does not know one of them, so a renamed feature is no silent hole.
const OFF: &[&str] = &[
    "shell_tool",
    "unified_exec",
    "apps",
    "plugins",
    "hooks",
    "goals",
    "browser_use",
    "computer_use",
    "image_generation",
    "view_image",
    "memories",
    "sleep_tool",
];

/// Codex's own tools that cannot be switched off and do nothing by themselves: `exec` runs a script
/// without files or network that calls the other tools, `wait` waits for it, and the last one only
/// says something.
const OWN_TOOLS: &[&str] = &["exec", "wait", "send_message_to_user_async"];
/// The same on its built-in MCP server. They read from the hands, which offer no resources.
const OWN_MCP_TOOLS: &[&str] = &[
    "list_mcp_resources",
    "list_mcp_resource_templates",
    "read_mcp_resource",
];

pub struct Codex {
    program: String,
}

impl Default for Codex {
    fn default() -> Self {
        Self {
            program: "codex".into(),
        }
    }
}

impl Worker for Codex {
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
    let program = resolve_program(&program).ok_or_else(|| i18n::worker_missing(NAME))?;
    let work = work_dir().map_err(|_| i18n::WORKER_WORK_DIR)?;
    let hands = std::env::current_exe().map_err(|_| i18n::worker_start(NAME))?;
    let desk = Desk::open(sites)
        .await
        .map_err(|_| i18n::worker_start(NAME))?;
    let env = desk.env().map_err(|_| i18n::worker_start(NAME))?;
    let mut tree = platform::spawn_tree(command(&program, &work, &hands).env(ask::ENV, env))
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => i18n::worker_missing(NAME),
            _ => i18n::worker_start(NAME),
        })?;
    let child = &mut tree.child;
    let (Some(mut stdin), Some(stdout), Some(stderr)) =
        (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        return Err(i18n::worker_start(NAME));
    };
    // It can end before it reads the task, for example without a sign-in: stderr tells why.
    let _ = stdin.write_all(task.as_bytes()).await;
    drop(stdin);

    tokio::select! {
        outcome = follow(stdout, stderr, &progress) => outcome,
        () = desk.serve(&progress) => Err(i18n::worker_crashed(NAME)),
    }
}

/// `program` can be npm's `codex.cmd`, see `claude::command`. The values are TOML: `'''` takes any
/// path and text without escapes.
fn command(program: &Path, work: &Path, hands: &Path) -> Command {
    let mut cmd = Command::new(program);
    cmd.args(["exec", "--json", "--ephemeral", "--skip-git-repo-check"])
        // The user's own settings, MCP servers, hooks and rules must not change how the worker behaves.
        .args(["--strict-config", "--ignore-user-config", "--ignore-rules"])
        .args(["-s", "read-only", "--web-search", "disabled"])
        .arg("--no-subagents");
    for feature in OFF {
        cmd.args(["--disable", feature]);
    }
    let hands = format!("mcp_servers.manox.command='''{}'''", hands.display());
    let env = format!("mcp_servers.manox.env_vars=['{}']", ask::ENV);
    // As long as the job may take: a call given up while its question is open could still act on a
    // late yes.
    let timeout = super::LIMIT.as_secs();
    let timeout = format!("mcp_servers.manox.tool_timeout_sec={timeout}");
    let rules = format!("developer_instructions='''{RULES}'''");
    for value in [
        // Codex never asks. Manox does, from the hands.
        "approval_policy='never'",
        "mcp_servers.manox.default_tools_approval_mode='approve'",
        &hands,
        "mcp_servers.manox.args=['--mcp-hands']",
        &env,
        "mcp_servers.manox.required=true",
        &timeout,
        "tools.experimental_request_user_input.enabled=false",
        "skills.include_instructions=false",
        "project_doc_max_bytes=0",
        &rules,
    ] {
        cmd.args(["-c", value]);
    }
    cmd.arg("-") // the task is on stdin
        .current_dir(work)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    cmd
}

/// Reads both streams until the outcome is known.
async fn follow(
    stdout: impl AsyncRead + Unpin,
    stderr: impl AsyncRead + Unpin,
    progress: &UnboundedSender<Progress>,
) -> Outcome {
    // `Err` is the outcome and ends both; `Ok` means that the stream ended without one.
    match tokio::try_join!(events(stdout, progress), complaint(stderr)) {
        Err(outcome) => outcome,
        Ok((error, complaint)) => Err(complaint
            .or(error)
            .unwrap_or_else(|| i18n::worker_crashed(NAME))),
    }
}

/// `Ok`: the last error Codex reported, if any.
async fn events(
    stdout: impl AsyncRead + Unpin,
    progress: &UnboundedSender<Progress>,
) -> Result<Option<String>, Outcome> {
    let mut stdout = BufReader::new(stdout);
    let mut state = State::default();
    while let Some(line) = next_line(&mut stdout).await.map_err(too_long)? {
        if line.trim_ascii().is_empty() {
            continue;
        }
        let msg = serde_json::from_slice(&line).map_err(|_| Err(i18n::worker_no_json(NAME)))?;
        if let Some((text, action)) = state.feed(&msg)? {
            let _ = progress.send(Progress::Step { text, action });
        }
    }
    Ok(state.error)
}

fn too_long(_: TooLong) -> Outcome {
    Err(i18n::worker_long_line(NAME))
}

/// The reason on stderr why Codex did not start. Its other lines are not for the user.
async fn complaint(stderr: impl AsyncRead + Unpin) -> Result<Option<String>, Outcome> {
    let mut stderr = BufReader::new(stderr);
    let mut reason = None;
    while let Some(line) = next_line(&mut stderr).await.map_err(too_long)? {
        let line = String::from_utf8_lossy(&line);
        if line.contains("Not logged in") {
            reason = Some(i18n::WORKER_CODEX_LOGIN.into());
        } else if line.contains("required MCP servers failed to initialize") {
            reason = Some(i18n::WORKER_NO_HANDS.into());
        }
    }
    Ok(reason)
}

#[derive(Default)]
struct State {
    /// The last message of the model that can be the result: not one on the way (`commentary`), and
    /// none before a later call of the hands.
    said: String,
    /// Codex also reports a lost connection that it then restores, so this does not end the job.
    error: Option<String>,
}

impl State {
    /// Turns one event into a step (`text`, `action`). `Err` ends the job with its outcome.
    fn feed(&mut self, msg: &Value) -> Result<Option<(String, bool)>, Outcome> {
        let unknown = || Err(Err(i18n::WORKER_CODEX_FOREIGN.into()));
        let kind = msg["type"].as_str().unwrap_or_default();
        match kind {
            "thread.started" | "turn.started" => Ok(None),
            "item.started" | "item.updated" | "item.completed" => {
                let item = &msg["item"];
                let tool = item["tool"].as_str().unwrap_or_default();
                match item["type"].as_str().unwrap_or_default() {
                    "agent_message" => {
                        let text = item["text"].as_str().unwrap_or_default().trim();
                        if kind != "item.completed" || text.is_empty() {
                            return Ok(None);
                        }
                        if item["phase"] != "commentary" {
                            self.said = text.into();
                        }
                        Ok(Some((clip(text), false)))
                    }
                    "mcp_tool_call" if item["server"] == "manox" => {
                        if kind != "item.started" {
                            return Ok(None);
                        }
                        self.said.clear();
                        Ok(tool_step(tool, &item["arguments"]).map(|text| (text, true)))
                    }
                    "mcp_tool_call"
                        if item["server"] == "codex" && OWN_MCP_TOOLS.contains(&tool) =>
                    {
                        Ok(None)
                    }
                    "tool_call" if OWN_TOOLS.contains(&tool) => Ok(None),
                    // An `error` item is a warning.
                    "reasoning" | "error" => Ok(None),
                    _ => unknown(),
                }
            }
            "turn.completed" if self.said.is_empty() => Err(Err(i18n::WORKER_FAILED.into())),
            "turn.completed" => Err(Ok(std::mem::take(&mut self.said))),
            "turn.failed" => Err(Err(reason(&msg["error"]))),
            "error" => {
                self.error = Some(reason(msg));
                Ok(None)
            }
            _ => unknown(),
        }
    }
}

fn reason(error: &Value) -> String {
    let text = clip(error["message"].as_str().unwrap_or_default());
    if text.is_empty() {
        i18n::WORKER_FAILED.into()
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// A real run of Codex 0.180.0 with a stand-in for the hands, put together from four tasks.
    const STREAM: &str = include_str!("../../tests/fixtures/codex-0.180.0.jsonl");

    /// The steps and the outcome of a stream.
    async fn play(stdout: &str, stderr: &str) -> (Vec<(String, bool)>, Outcome) {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let outcome = follow(stdout.as_bytes(), stderr.as_bytes(), &tx).await;
        drop(tx);
        let mut steps = Vec::new();
        while let Some(Progress::Step { text, action }) = rx.recv().await {
            steps.push((text, action));
        }
        (steps, outcome)
    }

    #[tokio::test]
    async fn codex_stream_steps_and_result() {
        let (steps, outcome) = play(STREAM, "WARNING: something of its own").await;
        let result = outcome.unwrap();
        assert!(result.contains("hello"), "{result}");
        let actions: Vec<_> = steps.iter().filter(|s| s.1).map(|s| s.0.as_str()).collect();
        let open = format!("{} notepad", i18n::STEP_LAUNCH);
        let look = i18n::STEP_OBSERVE;
        assert_eq!(
            actions,
            [&open, look, look, i18n::STEP_TYPE, look, look],
            "each call once, and no typed text"
        );
        assert_eq!(steps.last().unwrap(), &(clip(&result), false));
    }

    #[tokio::test]
    async fn codex_stops_at_everything_unknown() {
        let item = |item: Value| json!({ "type": "item.started", "item": item });
        for event in [
            item(json!({"type": "command_execution", "command": "dir"})),
            item(json!({"type": "file_change", "changes": []})),
            item(json!({"type": "web_search", "query": "x"})),
            item(json!({"type": "mcp_tool_call", "server": "other", "tool": "look"})),
            item(json!({"type": "mcp_tool_call", "server": "codex", "tool": "run"})),
            item(json!({"type": "tool_call", "tool": "local_shell"})),
            item(json!({"type": "tool_call", "tool": "sleep"})),
            item(json!({"type": "brand_new"})),
            item(json!({})),
            json!({"type": "brand.new"}),
            json!("no event"),
        ] {
            // The rest of the stream would be a success.
            let (_, outcome) = play(&format!("{event}\n{STREAM}"), "").await;
            assert_eq!(outcome, Err(i18n::WORKER_CODEX_FOREIGN.into()), "{event}");
        }
        let (_, outcome) = play("no json\n", "").await;
        assert_eq!(outcome, Err(i18n::worker_no_json(NAME)));
    }

    #[tokio::test]
    async fn codex_message_on_the_way_is_no_result() {
        let item = |kind: &str, item: Value| json!({"type": kind, "item": item}).to_string();
        let open = item(
            "item.started",
            json!({"type": "mcp_tool_call", "server": "manox", "tool": "open_app",
                "arguments": {"target": "notepad"}}),
        );
        let end = json!({"type": "turn.completed"});
        for (phase, last) in [
            (json!("commentary"), false),
            (Value::Null, false),
            (Value::Null, true),
        ] {
            let say = item(
                "item.completed",
                json!({"type": "agent_message", "text": "Opening Notepad", "phase": phase}),
            );
            let stream = if last {
                format!("{open}\n{say}\n{end}")
            } else {
                format!("{say}\n{open}\n{end}")
            };
            let (steps, outcome) = play(&stream, "").await;
            assert_eq!(steps.len(), 2, "the user still sees it");
            let expected = match last {
                true => Ok("Opening Notepad".into()),
                false => Err(i18n::WORKER_FAILED.into()),
            };
            assert_eq!(outcome, expected, "{stream}");
        }
    }

    #[tokio::test]
    async fn codex_warnings_do_not_end_the_job() {
        let warning = json!({"type": "item.completed", "item": {
            "type": "error", "message": "deprecated", "severity": "warning"}});
        let lost = json!({"type": "error", "message": "Reconnecting... 1/5"});
        let (_, outcome) = play(&format!("{warning}\n{lost}\n{STREAM}"), "").await;
        assert!(outcome.is_ok(), "{outcome:?}");
        // Without a later success the last error is the reason.
        let (_, outcome) = play(&format!("{lost}\n"), "").await;
        assert_eq!(outcome, Err("Reconnecting... 1/5".into()));
    }

    #[tokio::test]
    async fn codex_failures() {
        let failed = json!({"type": "turn.failed", "error": {"message": "usage limit"}});
        for (stdout, stderr, reason) in [
            (
                "",
                "Error: Not logged in. Run `codex login` or set CODEX_API_KEY.",
                i18n::WORKER_CODEX_LOGIN.to_string(),
            ),
            (
                "",
                "Error: Fatal error: required MCP servers failed to initialize: manox: x",
                i18n::WORKER_NO_HANDS.into(),
            ),
            ("", "some other line", i18n::worker_crashed(NAME)),
            (&failed.to_string(), "", "usage limit".into()),
            (
                r#"{"type":"turn.completed","usage":{}}"#,
                "",
                i18n::WORKER_FAILED.into(),
            ),
        ] {
            assert_eq!(
                play(stdout, stderr).await.1,
                Err(reason),
                "{stdout}{stderr}"
            );
        }
    }

    #[tokio::test]
    async fn codex_missing_cli_says_so() {
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        assert_eq!(
            run("manox-no-such-codex".into(), "x".into(), None, tx).await,
            Err(i18n::worker_missing(NAME))
        );
    }

    /// npm installs `codex.cmd`; paths with an apostrophe and the rules must pass through `cmd.exe`.
    #[cfg(windows)]
    #[tokio::test]
    async fn codex_cmd_shim_gets_every_argument() {
        let dir = std::env::temp_dir().join(format!("manox-codex-shim-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let shim = dir.join("codex.cmd");
        std::fs::write(&shim, "@echo off\r\necho %*\r\n").unwrap();
        let hands = Path::new(r"C:\Bob's apps\manox.exe");
        let out = command(&shim, &dir, hands).output().await.unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let line = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success(), "{out:?}");
        for part in [
            "exec --json --ephemeral",
            "-s read-only --web-search disabled",
            "--disable shell_tool --disable unified_exec",
            r"command='''C:\Bob's apps\manox.exe'''",
            "env_vars=['MANOX_ASK']",
            "tool_timeout_sec=600",
            RULES,
        ] {
            assert!(line.contains(part), "{part}: {line}");
        }
        assert!(line.trim_end().ends_with(" -"), "{line}");
    }

    /// The process is killed at an unexpected tool, not waited for.
    #[cfg(windows)]
    #[tokio::test]
    async fn codex_is_stopped_at_a_shell_command() {
        let dir = std::env::temp_dir().join(format!("manox-codex-stop-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let shim = dir.join("codex.cmd");
        let event = r#"{"type":"item.started","item":{"type":"command_execution"}}"#;
        std::fs::write(
            &shim,
            format!("@echo off\r\necho {event}\r\nping -n 60 127.0.0.1 >nul\r\n"),
        )
        .unwrap();
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        let start = std::time::Instant::now();
        let outcome = run(shim.to_string_lossy().into(), "x".into(), None, tx).await;
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(outcome, Err(i18n::WORKER_CODEX_FOREIGN.into()));
        assert!(start.elapsed().as_secs() < 30);
    }

    /// A cancel drops the future in the middle of the task; nothing of the job may remain.
    #[cfg(windows)]
    #[tokio::test]
    async fn codex_cancel_kills_the_job() {
        let dir = std::env::temp_dir().join(format!("manox-codex-cancel-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let event = r#"{"type":"item.started","item":{"type":"mcp_tool_call","server":"manox","tool":"look"}}"#;
        std::fs::write(dir.join("event"), event).unwrap();
        let shim = dir.join("codex.cmd");
        // `node` in the real one: a child of the batch file that goes on working.
        let script = "Set-Content '%~dp0pid' $PID; Get-Content '%~dp0event'; Start-Sleep 60";
        std::fs::write(
            &shim,
            format!("@echo off\r\npowershell -NoProfile -Command \"{script}\"\r\n"),
        )
        .unwrap();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let job = run(shim.to_string_lossy().into(), "x".into(), None, tx);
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
}
