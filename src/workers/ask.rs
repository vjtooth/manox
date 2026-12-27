//! What the hands need from the core, over a loopback connection: the question "may I?", and the
//! start of an app, which must not be in the job's process tree. The hands run in that tree, where
//! the stdio pipes belong to the worker. The random token keeps other programs from using this in
//! Manox's name; it is only in the environment.
//! One message per connection: `<token> ask <question>` or `<token> open <target>`, one line.

use std::io::{BufRead, Write};
use std::process::Stdio;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::process::Command;
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::oneshot;

use super::Progress;
use crate::{launcher, platform};

/// `port:token`, for the hands.
pub const ENV: &str = "MANOX_ASK";
/// The user has this long to answer, and an app to start. After it the answer is no.
const LIMIT: Duration = Duration::from_secs(60);
/// Longer than any command line of Windows, so it limits no web address that can be opened.
const LINE_MAX: u64 = 32 * 1024;

pub struct Desk {
    listener: TcpListener,
    token: String,
    launcher: fn(&str) -> std::io::Result<Command>,
}

impl Desk {
    pub async fn open() -> std::io::Result<Self> {
        let mut random = [0u8; 16];
        #[allow(deprecated)] // for its key exchange, which is not used here
        rustls::crypto::ring::default_provider()
            .secure_random
            .fill(&mut random)
            .map_err(|_| std::io::Error::other("no random numbers"))?;
        Ok(Self {
            listener: TcpListener::bind(("127.0.0.1", 0)).await?,
            token: format!("{:032x}", u128::from_ne_bytes(random)),
            launcher: platform::launcher,
        })
    }

    pub fn env(&self) -> std::io::Result<String> {
        Ok(format!(
            "{}:{}",
            self.listener.local_addr()?.port(),
            self.token
        ))
    }

    /// Serves the hands until it is dropped, one message at a time.
    pub async fn serve(&self, progress: &UnboundedSender<Progress>) {
        loop {
            match self.listener.accept().await {
                Ok((stream, _)) => {
                    let _ = self.one(stream, progress).await;
                }
                Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
            }
        }
    }

    async fn one(
        &self,
        mut stream: TcpStream,
        progress: &UnboundedSender<Progress>,
    ) -> std::io::Result<()> {
        let (read, mut write) = stream.split();
        let mut read = BufReader::new(read.take(LINE_MAX));
        let mut line = String::new();
        tokio::time::timeout(Duration::from_secs(2), read.read_line(&mut line)).await??;
        // Without its line break the message was cut off: half an address is another address.
        let message = line
            .strip_prefix(&self.token)
            .and_then(|m| m.strip_prefix(' ')?.strip_suffix('\n')?.split_once(' '));
        let yes = match message {
            Some(("ask", question)) => {
                let (reply, answer) = oneshot::channel();
                let question = question.trim().into();
                let _ = progress.send(Progress::Ask { question, reply });
                let yes = matches!(tokio::time::timeout(LIMIT, answer).await, Ok(Ok(true)));
                let _ = progress.send(Progress::Answered);
                yes
            }
            Some(("open", target)) => launcher::allowed(target) && self.launch(target).await,
            _ => return Ok(()),
        };
        write.write_all(if yes { b"yes\n" } else { b"no\n" }).await
    }

    async fn launch(&self, target: &str) -> bool {
        let Ok(mut cmd) = (self.launcher)(target) else {
            return false;
        };
        // Only the launcher dies with a cancelled job, not the app.
        let run = cmd
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .kill_on_drop(true)
            .status();
        matches!(tokio::time::timeout(LIMIT, run).await, Ok(Ok(s)) if s.success())
    }
}

/// Asks the user from the hands' process and waits. Every failure is a no.
pub fn ask(question: &str) -> bool {
    send("ask", question)
}

/// Lets the core start an app or a web page. False: it did not start.
pub fn open(target: &str) -> bool {
    send("open", target)
}

fn send(kind: &str, text: &str) -> bool {
    fn answer(kind: &str, text: &str) -> Option<String> {
        let env = std::env::var(ENV).ok()?;
        let (port, token) = env.split_once(':')?;
        let mut stream = std::net::TcpStream::connect(("127.0.0.1", port.parse().ok()?)).ok()?;
        stream
            .set_read_timeout(Some(LIMIT + Duration::from_secs(10)))
            .ok()?;
        let line = text.replace(['\r', '\n'], " ");
        stream
            .write_all(format!("{token} {kind} {line}\n").as_bytes())
            .ok()?;
        let mut reply = String::new();
        std::io::BufReader::new(stream).read_line(&mut reply).ok()?;
        Some(reply)
    }
    answer(kind, text).is_some_and(|r| r == "yes\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sends `line` as the hands would and returns the reply.
    async fn say(desk: &Desk, line: String) -> String {
        let port = desk.listener.local_addr().unwrap().port();
        let mut s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        s.write_all(line.as_bytes()).await.unwrap();
        s.shutdown().await.unwrap();
        let mut reply = String::new();
        s.read_to_string(&mut reply).await.unwrap();
        reply
    }

    #[tokio::test]
    async fn ask_reaches_the_core_and_only_yes_is_yes() {
        let desk = Desk::open().await.unwrap();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let send = |line| say(&desk, line);
        let token = &desk.token;
        let user = async {
            for yes in [Some(true), Some(false), None] {
                let Some(Progress::Ask { question, reply }) = rx.recv().await else {
                    panic!("no question");
                };
                assert_eq!(question, "press?");
                match yes {
                    Some(yes) => reply.send(yes).unwrap(),
                    None => drop(reply), // the job has ended
                }
                assert!(matches!(rx.recv().await, Some(Progress::Answered)));
            }
        };
        let hands = async {
            assert_eq!(
                send("wrong ask press?\n".into()).await,
                "",
                "no token, no question"
            );
            for expected in ["yes\n", "no\n", "no\n"] {
                assert_eq!(send(format!("{token} ask press?\n")).await, expected);
            }
        };
        tokio::select! {
            _ = async { tokio::join!(user, hands) } => {}
            () = desk.serve(&tx) => unreachable!(),
        }
    }
    #[tokio::test]
    async fn ask_opens_only_allowed_targets_with_the_token() {
        static STARTED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
        let mut desk = Desk::open().await.unwrap();
        desk.launcher = |target| {
            STARTED.lock().unwrap().push(target.into());
            Err(std::io::ErrorKind::NotFound.into())
        };
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let token = &desk.token;
        let hands = async {
            for (line, reply) in [
                ("wrong open notepad\n".into(), ""),
                (format!("{token} open notepad"), ""), // cut off
                (format!("{token} run notepad\n"), ""),
                (format!("{token} open cmd\n"), "no\n"),
                (format!("{token} open C:\\x.exe\n"), "no\n"),
                (format!("{token} open https://a@evil.example/\n"), "no\n"),
            ] {
                assert_eq!(say(&desk, line.clone()).await, reply, "{line}");
                assert!(STARTED.lock().unwrap().is_empty(), "{line}");
            }
            let long = format!("https://ya.ru/?q={}", "a".repeat(8000));
            for target in ["notepad", &long] {
                // The start fails here, and the hands hear that.
                let reply = say(&desk, format!("{token} open {target}\n")).await;
                assert_eq!(reply, "no\n");
                assert_eq!(STARTED.lock().unwrap().pop().as_deref(), Some(target));
            }
        };
        tokio::select! {
            () = hands => {}
            () = desk.serve(&tx) => unreachable!(),
        }
        assert!(rx.try_recv().is_err(), "no question to the user");
    }

    /// The whole way: a process in the job's tree asks the core, and what the core starts outlives
    /// the tree.
    #[cfg(windows)]
    #[tokio::test]
    async fn ask_opened_app_survives_the_process_tree() {
        let mut desk = Desk::open().await.unwrap();
        // Stands in for `manox --launch`: starts an "app" and ends.
        desk.launcher = |target| {
            assert_eq!(target, "notepad");
            let mut cmd = Command::new("powershell");
            let file = std::env::temp_dir().join(format!("manox-app-{}", std::process::id()));
            cmd.env("APP_PID", file).args([
                "-NoProfile",
                "-Command",
                "(Start-Process ping -ArgumentList '-n','60','127.0.0.1' -WindowStyle Hidden -PassThru).Id | Set-Content $env:APP_PID",
            ]);
            Ok(cmd)
        };
        // Stands in for the hands.
        let script = "$port, $token = $env:MANOX_ASK -split ':'; \
            $s = (New-Object Net.Sockets.TcpClient '127.0.0.1', $port).GetStream(); \
            $b = [Text.Encoding]::ASCII.GetBytes(\"$token open notepad`n\"); $s.Write($b, 0, $b.Length); \
            (New-Object IO.StreamReader $s).ReadLine(); Start-Sleep 60";
        let mut hands = Command::new("powershell");
        hands
            .args(["-NoProfile", "-Command", script])
            .env(ENV, desk.env().unwrap())
            .stdout(Stdio::piped());
        let mut tree = platform::spawn_tree(&mut hands).unwrap();
        let mut lines = BufReader::new(tree.child.stdout.take().unwrap()).lines();
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        let reply = tokio::select! {
            r = tokio::time::timeout(Duration::from_secs(30), lines.next_line()) => r,
            () = desk.serve(&tx) => unreachable!(),
        };
        drop(tree);
        let file = std::env::temp_dir().join(format!("manox-app-{}", std::process::id()));
        let pid = std::fs::read_to_string(&file).unwrap();
        let _ = std::fs::remove_file(file);
        // `taskkill` fails if the process is gone.
        let kill = Command::new("taskkill")
            .args(["/F", "/PID", pid.trim()])
            .output()
            .await
            .unwrap();
        assert_eq!(reply.unwrap().unwrap().as_deref(), Some("yes"));
        assert!(kill.status.success(), "the app died with the job");
    }
}
