//! `manox --selftest voice [--json]`: one headless text turn against Gemini Live. Plays nothing.

use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use serde_json::json;
use tokio_tungstenite::tungstenite::Message;

use super::protocol::{self, ServerEvent};
use super::session::{self, Config};
use crate::i18n;
use crate::secrets::Secrets;
use crate::settings;

const PROMPT: &str = "Скажи: тест пройден";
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

async fn turn() -> Result<Pass, String> {
    let key = tokio::task::spawn_blocking(|| Secrets::os().and_then(|s| s.get("gemini")))
        .await
        .map_err(|_| i18n::DIAG_INTERNAL.to_string())?
        .map_err(|_| i18n::DIAG_KEYCHAIN_ERROR.to_string())?
        .ok_or_else(|| i18n::SELFTEST_NO_KEY.to_string())?;
    let s = settings::default_path()
        .map(|p| settings::load(&p).0)
        .unwrap_or_default();
    let cfg = Config {
        url: protocol::ENDPOINT.into(),
        key,
        model: s.model,
        voice: s.voice,
        push_to_talk: false,
    };
    let start = Instant::now();
    let mut ws = session::connect(&cfg, None)
        .await
        .map_err(|e| format!("{}: {e}", i18n::SELFTEST_REJECTED))?;
    let connect_ms = start.elapsed().as_millis();
    let sent = Instant::now();
    ws.send(Message::text(protocol::text_turn(PROMPT).to_string()))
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
