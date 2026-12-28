//! `manox --selftest worker [--worker claude|codex] [--json]`: one real desktop job, in the background.

use std::time::{Duration, Instant};

use serde_json::json;

use super::claude::Claude;
use super::codex::Codex;
use super::{Progress, Worker};
use crate::i18n;

const LIMIT: Duration = Duration::from_secs(120);

/// Returns the process exit code.
pub fn run(args: &[String]) -> i32 {
    let as_json = args.iter().any(|a| a == "--json");
    let name = args.iter().position(|a| a == "--worker");
    let worker: Box<dyn Worker> = match name.map(|i| args.get(i + 1).map(String::as_str)) {
        None | Some(Some("claude")) => Box::new(Claude::default()),
        Some(Some("codex")) => Box::new(Codex::default()),
        _ => {
            eprintln!("usage: --selftest worker [--worker claude|codex] [--json]");
            return 2;
        }
    };
    let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
    let start = Instant::now();
    let mut first_action_ms = None;
    let mut steps = Vec::new();
    let mut asked = None;
    let outcome = rt.block_on(async {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let job = worker.run(i18n::SELFTEST_WORKER_TASK.into(), None, tx);
        let log = async {
            while let Some(p) = rx.recv().await {
                match p {
                    Progress::Step { text, action } => {
                        if action {
                            first_action_ms.get_or_insert(start.elapsed().as_millis() as u64);
                        }
                        steps.push(text);
                    }
                    // Dropped, which is a no: the task cannot be done then.
                    Progress::Ask { question, .. } => asked = Some(question),
                    Progress::Answered => {}
                }
            }
        };
        let (outcome, ()) = tokio::join!(tokio::time::timeout(LIMIT, job), log);
        outcome.unwrap_or_else(|_| Err(i18n::WORKER_TIMEOUT.into()))
    });
    let total_ms = start.elapsed().as_millis() as u64;
    let outcome = asked.map_or(outcome, Err);
    let ok = outcome.is_ok();
    let text = outcome.unwrap_or_else(|e| e);
    if as_json {
        println!(
            "{}",
            json!({"ok": ok, "first_action_ms": first_action_ms, "total_ms": total_ms, "steps": steps, "result": text})
        );
    } else {
        println!("{}  {text}", if ok { "ok  " } else { "fail" });
        println!(
            "{}: {} ms, {}: {total_ms} ms",
            i18n::SELFTEST_FIRST_ACTION,
            first_action_ms.map_or("-".into(), |v| v.to_string()),
            i18n::SELFTEST_TOTAL
        );
    }
    i32::from(!ok)
}
