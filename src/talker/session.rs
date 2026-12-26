//! One talker session: connect, setup, pump messages, and reconnect with the resumption handle.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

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
/// A session that ends sooner than this after setup counts as a failed connect (backoff applies).
pub const STABLE_SESSION: Duration = Duration::from_secs(5);
/// Failed connects with a resumption handle before the client gives up on it and starts fresh.
const HANDLE_RETRIES: u32 = 2;
/// Ping period on an open socket. A push-to-talk session is silent between turns, so without
/// pings a dead network goes unnoticed until the next turn.
const PING_EVERY: Duration = Duration::from_secs(5);

#[derive(Clone)]
pub struct Config {
    pub url: String,
    pub key: String,
    pub model: String,
    pub voice: String,
    pub push_to_talk: bool,
    pub stable_after: Duration,
    /// No frame for two periods (not even the pong) ends the connection.
    pub ping_every: Duration,
}

impl Config {
    pub fn new(url: &str, key: String, model: &str, voice: &str, push_to_talk: bool) -> Self {
        Self {
            url: url.into(),
            key,
            model: model.into(),
            voice: voice.into(),
            push_to_talk,
            stable_after: STABLE_SESSION,
            ping_every: PING_EVERY,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cmd {
    Audio(Vec<i16>),
    ActivityStart,
    ActivityEnd,
    /// A user text turn: how `[WORKER #n]` reports reach the talker.
    Text(String),
    ToolResponse {
        id: String,
        name: String,
        response: serde_json::Value,
    },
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

/// A failed connect. `refused` is true when the server itself said no (an HTTP error status on the
/// upgrade, or a close or error after the socket opened); false for network trouble such as DNS,
/// TCP, TLS or a timeout, which says nothing about the resumption handle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectError {
    pub reason: String,
    pub refused: bool,
}

impl std::fmt::Display for ConnectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.reason)
    }
}

fn network(reason: impl ToString) -> ConnectError {
    ConnectError {
        reason: reason.to_string(),
        refused: false,
    }
}

fn refused(reason: impl ToString) -> ConnectError {
    ConnectError {
        reason: reason.to_string(),
        refused: true,
    }
}

/// Opens the WebSocket, sends `setup` and waits for `setupComplete`.
pub async fn connect(cfg: &Config, resume_handle: Option<&str>) -> Result<Ws, ConnectError> {
    tokio::time::timeout(CONNECT_LIMIT, connect_inner(cfg, resume_handle))
        .await
        .unwrap_or_else(|_| Err(network("timeout")))
}

async fn connect_inner(cfg: &Config, resume_handle: Option<&str>) -> Result<Ws, ConnectError> {
    use tokio_tungstenite::tungstenite::Error as WsError;
    let mut req = cfg.url.as_str().into_client_request().map_err(network)?;
    let key = HeaderValue::from_str(&cfg.key).map_err(|_| network("invalid key format"))?;
    req.headers_mut().insert("x-goog-api-key", key);
    let (mut ws, _) = tokio_tungstenite::connect_async(req)
        .await
        .map_err(|e| match e {
            WsError::Http(_) => refused(e),
            e => network(e),
        })?;
    // From here the socket is open: any failure is the server refusing this setup.
    let setup = protocol::setup(&SetupParams {
        model: &cfg.model,
        voice: &cfg.voice,
        push_to_talk: cfg.push_to_talk,
        resume_handle,
    });
    ws.send(Message::text(setup.to_string()))
        .await
        .map_err(refused)?;
    loop {
        match ws.next().await {
            Some(Ok(msg)) => {
                if let Some(reason) = close_reason(&msg) {
                    return Err(refused(reason));
                }
                if text_of(&msg)
                    .is_some_and(|t| protocol::parse(&t).contains(&ServerEvent::SetupComplete))
                {
                    return Ok(ws);
                }
            }
            Some(Err(e)) => return Err(refused(e)),
            None => return Err(refused("closed")),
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
        Cmd::ToolResponse { id, name, response } => protocol::tool_response(&id, &name, &response),
    };
    Message::text(v.to_string())
}

/// Runs until `cmds` is closed. `turnComplete` is a normal event, not an end of session.
pub async fn run(cfg: Config, mut cmds: mpsc::Receiver<Cmd>, events: mpsc::UnboundedSender<Event>) {
    let mut handle: Option<String> = None;
    let mut failures = 0;
    let mut handle_failures = 0;
    // Control commands that waited while offline; sent first, in order, after the next connect.
    let mut held: VecDeque<Cmd> = VecDeque::new();
    // A push-to-talk activity is open on the server (activityStart sent, activityEnd not yet).
    let mut activity_open = false;
    loop {
        let failure = match connect(&cfg, handle.as_deref()).await {
            Ok(ws) => {
                let since = Instant::now();
                let _ = events.send(Event::Connected);
                // The new socket does not know about the open activity: open it again.
                if std::mem::take(&mut activity_open) {
                    held.push_front(Cmd::ActivityStart);
                }
                match pump(
                    ws,
                    cfg.ping_every,
                    &mut cmds,
                    &events,
                    &mut handle,
                    &mut held,
                    &mut activity_open,
                )
                .await
                {
                    Ok(()) => return,
                    Err(_) if since.elapsed() >= cfg.stable_after => {
                        // Lost or going away after a healthy session: reconnect at once.
                        failures = 0;
                        handle_failures = 0;
                        continue;
                    }
                    // Ended right after setup: the server is not accepting this session.
                    Err(reason) => refused(reason),
                }
            }
            Err(e) => e,
        };
        let _ = events.send(Event::Offline(failure.reason));
        // Only the server refusing counts against the handle; a network outage does not.
        if handle.is_some() && failure.refused {
            handle_failures += 1;
            if handle_failures >= HANDLE_RETRIES {
                // The server keeps refusing this handle: start a fresh session.
                handle = None;
                handle_failures = 0;
            }
        }
        tokio::time::sleep(backoff(failures)).await;
        failures += 1;
        // Audio captured while offline is stale; control commands are kept.
        while let Ok(cmd) = cmds.try_recv() {
            if !matches!(cmd, Cmd::Audio(_)) {
                held.push_back(cmd);
            }
        }
    }
}

async fn send_cmd(ws: &mut Ws, cmd: Cmd, activity_open: &mut bool) -> Result<(), (Cmd, String)> {
    let state = match cmd {
        Cmd::ActivityStart => Some(true),
        Cmd::ActivityEnd => Some(false),
        _ => None,
    };
    ws.send(encode(cmd.clone()))
        .await
        .map_err(|e| (cmd, e.to_string()))?;
    if let Some(open) = state {
        *activity_open = open;
    }
    Ok(())
}

/// `Ok` when the controller closed the command channel; `Err` when the connection ended.
async fn pump(
    mut ws: Ws,
    ping_every: Duration,
    cmds: &mut mpsc::Receiver<Cmd>,
    events: &mpsc::UnboundedSender<Event>,
    handle: &mut Option<String>,
    held: &mut VecDeque<Cmd>,
    activity_open: &mut bool,
) -> Result<(), String> {
    while let Some(cmd) = held.pop_front() {
        if let Err((cmd, e)) = send_cmd(&mut ws, cmd, activity_open).await {
            held.push_front(cmd);
            return Err(e);
        }
    }
    let mut ping = tokio::time::interval_at(tokio::time::Instant::now() + ping_every, ping_every);
    let mut last_rx = Instant::now();
    loop {
        tokio::select! {
            msg = ws.next() => {
                let msg = match msg {
                    Some(Ok(m)) => m,
                    Some(Err(e)) => return Err(e.to_string()),
                    None => return Err("closed".into()),
                };
                last_rx = Instant::now();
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
            _ = ping.tick() => {
                if last_rx.elapsed() >= ping_every * 2 {
                    return Err("timeout".into());
                }
                ws.send(Message::Ping(Default::default())).await.map_err(|e| e.to_string())?;
            }
            cmd = cmds.recv() => match cmd {
                Some(cmd) => {
                    if let Err((cmd, e)) = send_cmd(&mut ws, cmd, activity_open).await {
                        if !matches!(cmd, Cmd::Audio(_)) {
                            held.push_front(cmd);
                        }
                        return Err(e);
                    }
                }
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
            stable_after: Duration::ZERO,
            ..Config::new(&url, "test-key".into(), "m", "", false)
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
        let cfg = Config::new(&url, "bad".into(), "m", "", true);
        let err = connect(&cfg, None).await.err().unwrap();
        assert_eq!(err, refused("1008 API key not valid"));
    }

    async fn accept(listener: &TcpListener) -> WebSocketStream<TcpStream> {
        let (tcp, _) = listener.accept().await.unwrap();
        tokio_tungstenite::accept_async(tcp).await.unwrap()
    }

    /// Reads the setup, answers `setupComplete`, returns the setup's resumption block.
    async fn handshake(ws: &mut WebSocketStream<TcpStream>) -> Value {
        let setup = read_json(ws).await;
        send(ws, json!({"setupComplete": {}})).await;
        setup["setup"]["sessionResumption"].clone()
    }

    async fn reject(ws: &mut WebSocketStream<TcpStream>) {
        use tokio_tungstenite::tungstenite::protocol::{CloseFrame, frame::coding::CloseCode};
        read_json(ws).await;
        let frame = CloseFrame {
            code: CloseCode::Policy,
            reason: "bad handle".into(),
        };
        let _ = ws.close(Some(frame)).await;
    }

    struct Client {
        cmd: mpsc::Sender<Cmd>,
        ev: mpsc::UnboundedReceiver<Event>,
        task: tokio::task::JoinHandle<()>,
    }

    async fn client(listener: &TcpListener, stable_after: Duration) -> Client {
        let url = format!("ws://{}", listener.local_addr().unwrap());
        let cfg = Config {
            stable_after,
            ..Config::new(&url, "k".into(), "m", "", true)
        };
        let (cmd, cmd_rx) = mpsc::channel(8);
        let (ev_tx, ev) = mpsc::unbounded_channel();
        let task = tokio::spawn(run(cfg, cmd_rx, ev_tx));
        Client { cmd, ev, task }
    }

    impl Client {
        async fn next(&mut self) -> Event {
            tokio::time::timeout(Duration::from_secs(10), self.ev.recv())
                .await
                .unwrap()
                .unwrap()
        }
    }

    /// Control commands sent while offline survive the drain; stale audio does not.
    #[tokio::test]
    async fn talker_offline_keeps_control_commands() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut c = client(&listener, Duration::ZERO).await;
        let mut ws = accept(&listener).await;
        handshake(&mut ws).await;
        assert_eq!(c.next().await, Event::Connected);
        ws.close(None).await.unwrap();
        drop(ws);
        // The immediate reconnect fails: TCP accepted, then dropped before the handshake.
        drop(listener.accept().await.unwrap());
        assert!(matches!(c.next().await, Event::Offline(_)));
        c.cmd.send(Cmd::Audio(vec![1, 2])).await.unwrap();
        c.cmd.send(Cmd::ActivityEnd).await.unwrap();
        c.cmd.send(Cmd::Audio(vec![3])).await.unwrap();
        let mut ws = accept(&listener).await;
        handshake(&mut ws).await;
        assert_eq!(c.next().await, Event::Connected);
        assert_eq!(
            read_json(&mut ws).await,
            json!({"realtimeInput": {"activityEnd": {}}})
        );
        drop(c.cmd);
        c.task.await.unwrap();
    }

    /// Push-to-talk held across a reconnect: the new socket gets activityStart again.
    #[tokio::test]
    async fn talker_reopens_activity_after_reconnect() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut c = client(&listener, Duration::ZERO).await;
        let mut ws = accept(&listener).await;
        handshake(&mut ws).await;
        assert_eq!(c.next().await, Event::Connected);
        c.cmd.send(Cmd::ActivityStart).await.unwrap();
        assert_eq!(
            read_json(&mut ws).await,
            json!({"realtimeInput": {"activityStart": {}}})
        );
        ws.close(None).await.unwrap();
        drop(ws);
        let mut ws = accept(&listener).await;
        handshake(&mut ws).await;
        assert_eq!(c.next().await, Event::Connected);
        assert_eq!(
            read_json(&mut ws).await,
            json!({"realtimeInput": {"activityStart": {}}})
        );
        c.cmd.send(Cmd::ActivityEnd).await.unwrap();
        assert_eq!(
            read_json(&mut ws).await,
            json!({"realtimeInput": {"activityEnd": {}}})
        );
        // Released before the next loss: nothing is replayed.
        ws.close(None).await.unwrap();
        drop(ws);
        let mut ws = accept(&listener).await;
        handshake(&mut ws).await;
        assert_eq!(c.next().await, Event::Connected);
        c.cmd.send(Cmd::Text("after".into())).await.unwrap();
        assert_eq!(
            read_json(&mut ws).await["clientContent"]["turns"][0]["parts"][0]["text"],
            "after"
        );
        drop(c.cmd);
        c.task.await.unwrap();
    }

    /// After two refused connects with a resumption handle the client starts a fresh session.
    #[tokio::test]
    async fn talker_drops_refused_resumption_handle() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut c = client(&listener, Duration::ZERO).await;
        let mut ws = accept(&listener).await;
        assert_eq!(handshake(&mut ws).await, json!({}));
        send(
            &mut ws,
            json!({"sessionResumptionUpdate": {"newHandle": "h1", "resumable": true}}),
        )
        .await;
        assert_eq!(c.next().await, Event::Connected);
        ws.close(None).await.unwrap();
        drop(ws);
        for _ in 0..HANDLE_RETRIES {
            let mut ws = accept(&listener).await;
            reject(&mut ws).await;
            assert!(matches!(c.next().await, Event::Offline(r) if r.contains("bad handle")));
        }
        let mut ws = accept(&listener).await;
        assert_eq!(
            handshake(&mut ws).await,
            json!({}),
            "fresh session without the handle"
        );
        assert_eq!(c.next().await, Event::Connected);
        drop(c.cmd);
        c.task.await.unwrap();
    }

    /// A session the server ends right after setup is a failure: backoff, not a hot loop.
    #[tokio::test]
    async fn talker_short_session_backs_off() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut c = client(&listener, Duration::from_secs(10)).await;
        let mut ws = accept(&listener).await;
        handshake(&mut ws).await;
        assert_eq!(c.next().await, Event::Connected);
        ws.close(None).await.unwrap();
        drop(ws);
        let closed = Instant::now();
        assert!(matches!(c.next().await, Event::Offline(_)));
        let mut ws = accept(&listener).await;
        assert!(
            closed.elapsed() >= Duration::from_millis(900),
            "reconnected after {:?}",
            closed.elapsed()
        );
        handshake(&mut ws).await;
        assert_eq!(c.next().await, Event::Connected);
        drop(c.cmd);
        c.task.await.unwrap();
    }

    /// Network outages (TCP dropped before the WebSocket opens) never cost the resumption handle.
    #[tokio::test]
    async fn talker_network_loss_keeps_resumption_handle() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut c = client(&listener, Duration::ZERO).await;
        let mut ws = accept(&listener).await;
        handshake(&mut ws).await;
        send(
            &mut ws,
            json!({"sessionResumptionUpdate": {"newHandle": "h1", "resumable": true}}),
        )
        .await;
        assert_eq!(c.next().await, Event::Connected);
        ws.close(None).await.unwrap();
        drop(ws);
        for _ in 0..HANDLE_RETRIES {
            drop(listener.accept().await.unwrap());
            assert!(matches!(c.next().await, Event::Offline(_)));
        }
        let mut ws = accept(&listener).await;
        assert_eq!(
            handshake(&mut ws).await["handle"],
            "h1",
            "handle kept after network loss"
        );
        assert_eq!(c.next().await, Event::Connected);
        drop(c.cmd);
        c.task.await.unwrap();
    }

    fn pinging_client(listener: &TcpListener, ping_every: Duration) -> Client {
        let url = format!("ws://{}", listener.local_addr().unwrap());
        let cfg = Config {
            stable_after: Duration::ZERO,
            ping_every,
            ..Config::new(&url, "k".into(), "m", "", true)
        };
        let (cmd, cmd_rx) = mpsc::channel(8);
        let (ev_tx, ev) = mpsc::unbounded_channel();
        let task = tokio::spawn(run(cfg, cmd_rx, ev_tx));
        Client { cmd, ev, task }
    }

    /// A peer that stops answering (dead network, TCP still open) is noticed by the missing pong,
    /// even when no turn is running.
    #[tokio::test]
    async fn talker_silent_peer_times_out() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut c = pinging_client(&listener, Duration::from_millis(100));
        let mut ws = accept(&listener).await;
        handshake(&mut ws).await;
        assert_eq!(c.next().await, Event::Connected);
        // `ws` is never polled again, so the client's pings get no pong.
        let started = Instant::now();
        let reconnect = tokio::time::timeout(Duration::from_secs(2), listener.accept()).await;
        assert!(reconnect.is_ok(), "client gave up on the silent socket");
        assert!(started.elapsed() >= Duration::from_millis(150));
        drop(reconnect);
        assert!(matches!(c.next().await, Event::Offline(_)));
        drop(ws);
        // Offline, the client only sees the closed channel on its next session; stop it here.
        c.task.abort();
    }

    /// A peer that answers pings keeps an idle session open.
    #[tokio::test]
    async fn talker_answered_pings_keep_idle_session() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut c = pinging_client(&listener, Duration::from_millis(100));
        let mut ws = accept(&listener).await;
        handshake(&mut ws).await;
        assert_eq!(c.next().await, Event::Connected);
        // Polling the socket makes tungstenite answer each ping with a pong.
        let server = tokio::spawn(async move { while let Some(Ok(_)) = ws.next().await {} });
        let quiet = tokio::time::timeout(Duration::from_secs(1), c.ev.recv()).await;
        assert!(quiet.is_err(), "no reconnect while pongs arrive: {quiet:?}");
        drop(c.cmd);
        c.task.await.unwrap();
        server.await.unwrap();
    }
}
