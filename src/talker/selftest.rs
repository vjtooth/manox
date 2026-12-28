//! `manox --selftest voice [--json]`: one headless text turn against Gemini Live. Plays nothing.
//! `manox --selftest route <text> [--json]`: which function the talker calls for `text`. Calls none.

use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use serde_json::json;
use tokio_tungstenite::tungstenite::Message;

use super::protocol::{self, ServerEvent};
use super::session::{self, Config, Ws};
use crate::i18n;
use crate::secrets::Secrets;
use crate::settings;

const LIMIT: Duration = Duration::from_secs(10);

struct Pass {
    connect_ms: u128,
    first_audio_ms: u128,
    transcript: String,
}

/// Returns the process exit code.
pub fn run(as_json: bool) -> i32 {
    let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
    let result = rt.block_on(async {
        tokio::time::timeout(LIMIT, turn())
            .await
            .unwrap_or_else(|_| Err(i18n::SELFTEST_TIMEOUT.into()))
    });
    rt.shutdown_background();
    match result {
        Ok(p) => {
            if as_json {
                println!(
                    "{}",
                    json!({"ok": true, "first_audio_ms": p.first_audio_ms as u64, "connect_ms": p.connect_ms as u64, "transcript": p.transcript})
                );
            } else {
                println!(
                    "ok    {}: {} ms, {}: {} ms, \"{}\"",
                    i18n::SELFTEST_CONNECT,
                    p.connect_ms,
                    i18n::SELFTEST_FIRST_AUDIO,
                    p.first_audio_ms,
                    p.transcript
                );
            }
            0
        }
        Err(reason) => {
            if as_json {
                println!("{}", json!({"ok": false, "error": reason}));
            } else {
                println!("fail  {reason}");
            }
            1
        }
    }
}

/// Returns the process exit code. `args`: what follows `--selftest route`.
pub fn route(args: &[String]) -> i32 {
    let (as_json, text) = match args {
        [text] if !text.starts_with("--") => (false, text),
        [text, json] if !text.starts_with("--") && json == "--json" => (true, text),
        _ => {
            eprintln!("usage: --selftest route <text> [--json]");
            return 2;
        }
    };
    let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
    let result = rt.block_on(async {
        tokio::time::timeout(LIMIT, called(text))
            .await
            .unwrap_or_else(|_| Err(i18n::SELFTEST_TIMEOUT.into()))
    });
    rt.shutdown_background();
    let ok = result.is_ok();
    match (result, as_json) {
        (Ok((call, ms)), true) => {
            let (name, args) = call.unzip();
            println!(
                "{}",
                json!({"ok": true, "function": name, "args": args, "ms": ms})
            );
        }
        (Ok((call, ms)), false) => {
            println!("ok    {}: {ms} ms", call.map_or("-".into(), |c| c.0));
        }
        (Err(reason), true) => println!("{}", json!({"ok": false, "error": reason})),
        (Err(reason), false) => println!("fail  {reason}"),
    }
    i32::from(!ok)
}

/// The first function the talker calls for `text`, `None` if it only speaks, and the time to it.
async fn called(text: &str) -> Result<(Option<(String, serde_json::Value)>, u64), String> {
    let (mut ws, _) = connect().await?;
    let sent = Instant::now();
    ws.send(Message::text(protocol::text_turn(text).to_string()))
        .await
        .map_err(|e| e.to_string())?;
    while let Some(msg) = ws.next().await {
        let msg = msg.map_err(|e| e.to_string())?;
        if let Message::Close(f) = &msg {
            return Err(f.as_ref().map_or("closed".into(), |f| f.reason.to_string()));
        }
        let Some(text) = session::text_of(&msg) else {
            continue;
        };
        for ev in protocol::parse(&text) {
            let call = match ev {
                ServerEvent::ToolCall { name, args, .. } => Some((name, args)),
                ServerEvent::TurnComplete => None,
                _ => continue,
            };
            let ms = sent.elapsed().as_millis() as u64;
            let _ = ws.close(None).await;
            return Ok((call, ms));
        }
    }
    Err("closed".into())
}

/// A session with the stored key and the saved model, and how long the connection took.
async fn connect() -> Result<(Ws, u128), String> {
    let key = tokio::task::spawn_blocking(|| Secrets::os().and_then(|s| s.get("gemini")))
        .await
        .map_err(|_| i18n::DIAG_INTERNAL.to_string())?
        .map_err(|_| i18n::DIAG_KEYCHAIN_ERROR.to_string())?
        .ok_or_else(|| i18n::SELFTEST_NO_KEY.to_string())?;
    let s = settings::default_path()
        .map(|p| settings::load(&p).0)
        .unwrap_or_default();
    let cfg = Config::new(protocol::ENDPOINT, key, &s.model, &s.voice, false);
    let start = Instant::now();
    let ws = session::connect(&cfg, None)
        .await
        .map_err(|e| format!("{}: {e}", i18n::SELFTEST_REJECTED))?;
    Ok((ws, start.elapsed().as_millis()))
}

async fn turn() -> Result<Pass, String> {
    let (mut ws, connect_ms) = connect().await?;
    let sent = Instant::now();
    ws.send(Message::text(
        protocol::text_turn(i18n::SELFTEST_PROMPT).to_string(),
    ))
    .await
    .map_err(|e| e.to_string())?;
    let mut first_audio = None;
    let mut transcript = String::new();
    while let Some(msg) = ws.next().await {
        let msg = msg.map_err(|e| e.to_string())?;
        if let Message::Close(f) = &msg {
            return Err(f.as_ref().map_or("closed".into(), |f| f.reason.to_string()));
        }
        let Some(text) = session::text_of(&msg) else {
            continue;
        };
        for ev in protocol::parse(&text) {
            match ev {
                ServerEvent::Audio(_) => {
                    first_audio.get_or_insert(sent.elapsed().as_millis());
                }
                ServerEvent::OutputText(t) => transcript.push_str(&t),
                ServerEvent::TurnComplete => {
                    let _ = ws.close(None).await;
                    let first_audio_ms = first_audio.ok_or(i18n::SELFTEST_NO_AUDIO)?;
                    let transcript = transcript.trim().to_string();
                    if transcript.is_empty() {
                        return Err(i18n::SELFTEST_NO_TRANSCRIPT.into());
                    }
                    return Ok(Pass {
                        connect_ms,
                        first_audio_ms,
                        transcript,
                    });
                }
                _ => {}
            }
        }
    }
    Err("closed".into())
}

#[cfg(test)]
mod tests {
    #[test]
    fn talker_route_needs_a_text() {
        for args in [&[][..], &["--json"], &["a", "b"], &["a", "--json", "c"]] {
            let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
            assert_eq!(super::route(&args), 2);
        }
    }
}
