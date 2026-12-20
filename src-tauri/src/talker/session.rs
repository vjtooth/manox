//! One talker session: connect, setup, pump messages, and reconnect with the resumption handle.

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

use super::protocol::{self, ServerEvent, SetupParams};

pub type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

const CONNECT_LIMIT: Duration = Duration::from_secs(10);

#[derive(Clone)]
pub struct Config {
    pub url: String,
    pub key: String,
    pub model: String,
    pub voice: String,
    pub push_to_talk: bool,
}

#[derive(Debug)]
pub enum Cmd {
    Audio(Vec<i16>),
    ActivityStart,
    ActivityEnd,
    /// A user text turn. Used by tests now; M2 injects worker results this way.
    #[allow(dead_code)]
    Text(String),
}

#[derive(Debug, PartialEq)]
pub enum Event {
    Connected,
    /// A connect attempt failed; the reason never contains the key.
    Offline(String),
    Server(ServerEvent),
}

/// Retry delay after `failures` failed connects in a row: 1, 2, 4, 8 s, then every 15 s.
pub fn backoff(failures: u32) -> Duration {
    Duration::from_secs(match failures {
        0..=3 => 1 << failures,
        _ => 15,
    })
}

/// Opens the WebSocket, sends `setup` and waits for `setupComplete`.
pub async fn connect(cfg: &Config, resume_handle: Option<&str>) -> Result<Ws, String> {
    tokio::time::timeout(CONNECT_LIMIT, connect_inner(cfg, resume_handle))
        .await
        .unwrap_or_else(|_| Err("timeout".into()))
}

async fn connect_inner(cfg: &Config, resume_handle: Option<&str>) -> Result<Ws, String> {
    let mut req = cfg
        .url
        .as_str()
        .into_client_request()
        .map_err(|e| e.to_string())?;
    let key = HeaderValue::from_str(&cfg.key).map_err(|_| "invalid key format".to_string())?;
    req.headers_mut().insert("x-goog-api-key", key);
    let (mut ws, _) = tokio_tungstenite::connect_async(req)
        .await
        .map_err(|e| e.to_string())?;
    let setup = protocol::setup(&SetupParams {
        model: &cfg.model,
        voice: &cfg.voice,
        push_to_talk: cfg.push_to_talk,
        resume_handle,
    });
    ws.send(Message::text(setup.to_string()))
        .await
        .map_err(|e| e.to_string())?;
    loop {
        match ws.next().await {
            Some(Ok(msg)) => {
                if let Some(reason) = close_reason(&msg) {
                    return Err(reason);
                }
                if text_of(&msg)
                    .is_some_and(|t| protocol::parse(&t).contains(&ServerEvent::SetupComplete))
                {
                    return Ok(ws);
                }
            }
            Some(Err(e)) => return Err(e.to_string()),
            None => return Err("closed".into()),
        }
    }
}

/// The server sends JSON in text or binary frames.
pub fn text_of(msg: &Message) -> Option<String> {
    match msg {
        Message::Text(t) => Some(t.as_str().to_owned()),
        Message::Binary(b) => String::from_utf8(b.to_vec()).ok(),
        _ => None,
    }
}

fn close_reason(msg: &Message) -> Option<String> {
    match msg {
        Message::Close(Some(f)) => Some(format!("{} {}", u16::from(f.code), f.reason)),
        Message::Close(None) => Some("closed".into()),
        _ => None,
    }
}

fn encode(cmd: Cmd) -> Message {
    let v = match cmd {
        Cmd::Audio(pcm) => protocol::audio(&pcm),
        Cmd::ActivityStart => protocol::activity_start(),
        Cmd::ActivityEnd => protocol::activity_end(),
        Cmd::Text(t) => protocol::text_turn(&t),
    };
    Message::text(v.to_string())
}

/// Runs until `cmds` is closed. `turnComplete` is a normal event, not an end of session.
pub async fn run(cfg: Config, mut cmds: mpsc::Receiver<Cmd>, events: mpsc::UnboundedSender<Event>) {
    let mut handle: Option<String> = None;
    let mut failures = 0;
    loop {
        match connect(&cfg, handle.as_deref()).await {
            Ok(ws) => {
                failures = 0;
                let _ = events.send(Event::Connected);
                if pump(ws, &mut cmds, &events, &mut handle).await.is_ok() {
                    return;
                }
                // Lost or going away: reconnect at once with the latest handle.
            }
            Err(reason) => {
                let _ = events.send(Event::Offline(reason));
                tokio::time::sleep(backoff(failures)).await;
                failures += 1;
                // Audio captured while offline is stale.
                while let Ok(Cmd::Audio(_)) = cmds.try_recv() {}
            }
        }
    }
}

/// `Ok` when the controller closed the command channel; `Err` when the connection ended.
async fn pump(
    mut ws: Ws,
    cmds: &mut mpsc::Receiver<Cmd>,
    events: &mpsc::UnboundedSender<Event>,
    handle: &mut Option<String>,
) -> Result<(), String> {
    loop {
        tokio::select! {
            msg = ws.next() => {
                let msg = match msg {
                    Some(Ok(m)) => m,
                    Some(Err(e)) => return Err(e.to_string()),
                    None => return Err("closed".into()),
                };
                if let Some(reason) = close_reason(&msg) {
                    return Err(reason);
                }
                let Some(text) = text_of(&msg) else { continue };
                for ev in protocol::parse(&text) {
                    match ev {
                        ServerEvent::Resumption(h) => *handle = Some(h),
                        ServerEvent::GoAway => return Err("go_away".into()),
                        ServerEvent::SetupComplete => {}
                        ev => { let _ = events.send(Event::Server(ev)); }
                    }
                }
            }
            cmd = cmds.recv() => match cmd {
                Some(cmd) => ws.send(encode(cmd)).await.map_err(|e| e.to_string())?,
                None => {
                    let _ = ws.close(None).await;
                    return Ok(());
                }
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use tokio::net::TcpListener;

    /// wss needs a process-level rustls provider; without one the first connect panics.
    #[test]
    #[allow(deprecated)] // `builder()` is the crate-features path that panicked; that is what this test covers
    fn talker_tls_provider_available() {
        rustls::ClientConfig::builder()
            .with_root_certificates(rustls::RootCertStore::empty())
            .with_no_client_auth();
    }

    #[test]
    fn talker_backoff_schedule() {
        let secs: Vec<u64> = (0..7).map(|n| backoff(n).as_secs()).collect();
        assert_eq!(secs, [1, 2, 4, 8, 15, 15, 15]);
    }

    async fn read_json(ws: &mut WebSocketStream<TcpStream>) -> Value {
        loop {
            if let Message::Text(t) = ws.next().await.unwrap().unwrap() {
                return serde_json::from_str(t.as_str()).unwrap();
            }
        }
    }

    async fn send(ws: &mut WebSocketStream<TcpStream>, v: Value) {
        ws.send(Message::text(v.to_string())).await.unwrap();
    }

    /// A mock Live server closes the socket after the first turn; the client must resume with the
    /// handle it was given and keep the same command channel working.
    #[tokio::test]
    async fn talker_reconnects_with_resumption_handle() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("ws://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            // First connection.
            let (tcp, _) = listener.accept().await.unwrap();
            let mut ws = tokio_tungstenite::accept_hdr_async(
                tcp,
                |req: &tokio_tungstenite::tungstenite::handshake::server::Request, resp| {
                    assert_eq!(req.headers()["x-goog-api-key"], "test-key");
                    Ok(resp)
                },
            )
            .await
            .unwrap();
            let setup = read_json(&mut ws).await;
            assert_eq!(setup["setup"]["sessionResumption"], json!({}));
            send(&mut ws, json!({"setupComplete": {}})).await;
            send(
                &mut ws,
                json!({"sessionResumptionUpdate": {"newHandle": "h1", "resumable": true}}),
            )
            .await;
            let turn = read_json(&mut ws).await;
            assert_eq!(turn["clientContent"]["turns"][0]["parts"][0]["text"], "one");
            send(
                &mut ws,
                json!({"serverContent": {"outputTranscription": {"text": "first"}}}),
            )
            .await;
            send(&mut ws, json!({"serverContent": {"turnComplete": true}})).await;
            // turnComplete must not end the session: a second turn arrives on the same socket.
            let turn = read_json(&mut ws).await;
            assert_eq!(turn["clientContent"]["turns"][0]["parts"][0]["text"], "two");
            ws.close(None).await.unwrap();
            drop(ws);

            // Second connection resumes.
            let (tcp, _) = listener.accept().await.unwrap();
            let mut ws = tokio_tungstenite::accept_async(tcp).await.unwrap();
            let setup = read_json(&mut ws).await;
            assert_eq!(setup["setup"]["sessionResumption"]["handle"], "h1");
            send(&mut ws, json!({"setupComplete": {}})).await;
            let turn = read_json(&mut ws).await;
            assert_eq!(
                turn["clientContent"]["turns"][0]["parts"][0]["text"],
                "three"
            );
            send(
                &mut ws,
                json!({"serverContent": {"outputTranscription": {"text": "resumed"}}}),
            )
            .await;
            // Wait for the client to close.
            while let Some(Ok(m)) = ws.next().await {
                if m.is_close() {
                    break;
                }
            }
        });

        let cfg = Config {
            url,
            key: "test-key".into(),
            model: "m".into(),
            voice: String::new(),
            push_to_talk: false,
        };
        let (cmd_tx, cmd_rx) = mpsc::channel(8);
        let (ev_tx, mut ev_rx) = mpsc::unbounded_channel();
        let client = tokio::spawn(run(cfg, cmd_rx, ev_tx));
        let next = async |rx: &mut mpsc::UnboundedReceiver<Event>| {
            tokio::time::timeout(Duration::from_secs(5), rx.recv())
                .await
                .unwrap()
                .unwrap()
        };

        assert_eq!(next(&mut ev_rx).await, Event::Connected);
        cmd_tx.send(Cmd::Text("one".into())).await.unwrap();
        assert_eq!(
            next(&mut ev_rx).await,
            Event::Server(ServerEvent::OutputText("first".into()))
        );
        assert_eq!(
            next(&mut ev_rx).await,
            Event::Server(ServerEvent::TurnComplete)
        );
        cmd_tx.send(Cmd::Text("two".into())).await.unwrap();
        assert_eq!(
            next(&mut ev_rx).await,
            Event::Connected,
            "reconnected without backoff"
        );
        cmd_tx.send(Cmd::Text("three".into())).await.unwrap();
        assert_eq!(
            next(&mut ev_rx).await,
            Event::Server(ServerEvent::OutputText("resumed".into()))
        );

        drop(cmd_tx);
        tokio::time::timeout(Duration::from_secs(5), client)
            .await
            .unwrap()
            .unwrap();
        server.await.unwrap();
    }

    #[tokio::test]
    async fn talker_rejected_setup_reports_server_reason() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("ws://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            let (tcp, _) = listener.accept().await.unwrap();
            let mut ws = tokio_tungstenite::accept_async(tcp).await.unwrap();
            read_json(&mut ws).await;
            use tokio_tungstenite::tungstenite::protocol::{CloseFrame, frame::coding::CloseCode};
            ws.close(Some(CloseFrame {
                code: CloseCode::Policy,
                reason: "API key not valid".into(),
            }))
            .await
            .unwrap();
        });
        let cfg = Config {
            url,
            key: "bad".into(),
            model: "m".into(),
            voice: String::new(),
            push_to_talk: true,
        };
        let err = connect(&cfg, None).await.err().unwrap();
        assert_eq!(err, "1008 API key not valid");
    }
}
