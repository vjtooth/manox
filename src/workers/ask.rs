//! What the hands need from the core, over a loopback connection: the question "may I?", and the
//! start of an app, which must not be in the job's process tree. The hands run in that tree, where
//! the stdio pipes belong to the worker.
//!
//! The worker knows the port, because it starts the hands, but the core answers only a process that
//! runs Manox's own executable: there is no secret that a worker or its children could use. And the
//! core itself asks before it opens an address that does something by itself, such as deleting, so a
//! yes is always for the address that opens.
//! One message per connection and line: `ask <question>`, `open <target>` or `may act`, which tells
//! hands that were started anew of an earlier no.

use std::io::{BufRead, Write};
use std::process::Stdio;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::process::Command;
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::oneshot;

use super::Progress;
use crate::{hands, launcher, platform};

/// The port, for the hands. Not a secret.
pub const ENV: &str = "MANOX_ASK";
/// The user has this long to answer, and an app to start. After it the answer is no.
const LIMIT: Duration = Duration::from_secs(60);
/// Longer than any command line of Windows, so it limits no web address that can be opened.
const LINE_MAX: u64 = 32 * 1024;

/// What the core answers the hands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reply {
    Yes,
    /// The user did not allow it.
    No,
    /// The app or page did not start.
    Failed,
    /// No result of the start in time. It may still appear.
    Late,
    /// No answer: the connection broke, or the core did not recognise the hands. The user has not
    /// said no.
    Lost,
}

pub struct Desk {
    listener: TcpListener,
    launcher: fn(&str) -> std::io::Result<Command>,
    limit: Duration,
}

impl Desk {
    pub async fn open() -> std::io::Result<Self> {
        Ok(Self {
            listener: TcpListener::bind(("127.0.0.1", 0)).await?,
            launcher: platform::launcher,
            limit: LIMIT,
        })
    }

    pub fn env(&self) -> std::io::Result<String> {
        Ok(self.listener.local_addr()?.port().to_string())
    }

    /// Serves the hands of one job until it is dropped, one message at a time.
    pub async fn serve(&self, progress: &UnboundedSender<Progress>) {
        // After a no the job may only look.
        let mut declined = false;
        loop {
            match self.listener.accept().await {
                Ok((stream, _)) => {
                    let _ = self.one(stream, progress, &mut declined).await;
                }
                Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
            }
        }
    }

    async fn one(
        &self,
        mut stream: TcpStream,
        progress: &UnboundedSender<Progress>,
        declined: &mut bool,
    ) -> std::io::Result<()> {
        if !platform::is_this_program(stream.peer_addr()?, stream.local_addr()?) {
            return Ok(());
        }
        let (read, mut write) = stream.split();
        let mut read = BufReader::new(read.take(LINE_MAX));
        let mut line = String::new();
        tokio::time::timeout(Duration::from_secs(2), read.read_line(&mut line)).await??;
        // Without its line break the message was cut off: half an address is another address.
        let message = line.strip_suffix('\n').and_then(|m| m.split_once(' '));
        let reply = match message {
            Some(("ask", question)) => self.ask(question.into(), progress, declined).await,
            Some(("open", target)) => self.start(target, progress, declined).await,
            Some(("may", "act")) if *declined => Reply::No,
            Some(("may", "act")) => Reply::Yes,
            _ => return Ok(()),
        };
        write.write_all(format!("{reply:?}\n").as_bytes()).await
    }

    async fn ask(
        &self,
        question: String,
        progress: &UnboundedSender<Progress>,
        declined: &mut bool,
    ) -> Reply {
        if *declined {
            return Reply::No;
        }
        let (reply, answer) = oneshot::channel();
        let _ = progress.send(Progress::Ask { question, reply });
        *declined = !matches!(tokio::time::timeout(self.limit, answer).await, Ok(Ok(true)));
        let _ = progress.send(Progress::Answered);
        if *declined { Reply::No } else { Reply::Yes }
    }

    async fn start(
        &self,
        target: &str,
        progress: &UnboundedSender<Progress>,
        declined: &mut bool,
    ) -> Reply {
        if *declined {
            return Reply::No;
        }
        if !launcher::allowed(target) {
            return Reply::Failed;
        }
        if let Some(question) = hands::question_open(target)
            && self.ask(question, progress, declined).await != Reply::Yes
        {
            return Reply::No;
        }
        let Ok(mut cmd) = (self.launcher)(target) else {
            return Reply::Failed;
        };
        // Only the launcher dies with a cancelled job, not the app.
        let run = cmd
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .kill_on_drop(true)
            .status();
        match tokio::time::timeout(self.limit, run).await {
            Ok(Ok(status)) if status.success() => Reply::Yes,
            Ok(_) => Reply::Failed,
            Err(_) => Reply::Late,
        }
    }
}

/// Asks the user from the hands' process and waits. Only `Yes` is a yes.
pub fn ask(question: &str) -> Reply {
    send(&format!("ask {question}"))
}

/// Whether the user has said no to nothing in this job so far.
pub fn may_act() -> Reply {
    send("may act")
}

/// Lets the core start an app or a web page. It asks the user where that is needed.
pub fn open(target: &str) -> Reply {
    send(&format!("open {target}"))
}

fn send(message: &str) -> Reply {
    fn answer(message: &str) -> Option<String> {
        let port = std::env::var(ENV).ok()?.parse().ok()?;
        let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).ok()?;
        // A question and a start.
        stream
            .set_read_timeout(Some(LIMIT * 2 + Duration::from_secs(10)))
            .ok()?;
        let line = message.replace(['\r', '\n'], " ");
        stream.write_all(format!("{line}\n").as_bytes()).ok()?;
        let mut reply = String::new();
        std::io::BufReader::new(stream).read_line(&mut reply).ok()?;
        Some(reply)
    }
    let reply = answer(message).unwrap_or_default();
    [Reply::Yes, Reply::No, Reply::Failed, Reply::Late]
        .into_iter()
        .find(|o| reply == format!("{o:?}\n"))
        .unwrap_or(Reply::Lost)
}

// They need `is_this_program`.
#[cfg(all(test, windows))]
mod tests {
    use super::*;

    /// Sends `line` as the hands would and returns the reply. The tests run this executable, so the
    /// core takes them for the hands.
    async fn say(port: u16, line: &str) -> String {
        let mut s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        s.write_all(line.as_bytes()).await.unwrap();
        s.shutdown().await.unwrap();
        let mut reply = String::new();
        s.read_to_string(&mut reply).await.unwrap();
        reply.trim_end().into()
    }

    /// Runs `hands` against a desk with this launcher. The user gives `answers`; `None` ends the
    /// question without one. Returns the questions.
    async fn with_desk<F: Future<Output = ()>>(
        launcher: fn(&str) -> std::io::Result<Command>,
        answers: &[Option<bool>],
        hands: impl FnOnce(u16) -> F,
    ) -> Vec<String> {
        let mut desk = Desk::open().await.unwrap();
        desk.launcher = launcher;
        desk.limit = Duration::from_secs(2);
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let mut asked = Vec::new();
        let user = async {
            let mut answers = answers.iter();
            while let Some(p) = rx.recv().await {
                if let Progress::Ask { question, reply } = p {
                    asked.push(question);
                    if let Some(yes) = answers.next().expect("one more question") {
                        reply.send(*yes).unwrap();
                    }
                }
            }
        };
        let port = desk.listener.local_addr().unwrap().port();
        tokio::select! {
            () = hands(port) => {}
            () = desk.serve(&tx) => unreachable!(),
            () = user => unreachable!(),
        }
        asked
    }

    #[tokio::test]
    async fn ask_reaches_the_core_and_only_yes_is_yes() {
        for (answer, expected) in [(Some(true), "Yes"), (Some(false), "No"), (None, "No")] {
            let asked = with_desk(platform::launcher, &[answer], |port| async move {
                assert_eq!(say(port, "may act\n").await, "Yes");
                assert_eq!(say(port, "ask press?\n").await, expected);
                assert_eq!(say(port, "may act\n").await, expected);
                if expected == "No" {
                    // The job may only look from now on, whatever its hands remember.
                    assert_eq!(say(port, "ask press?\n").await, "No");
                    assert_eq!(say(port, "open notepad\n").await, "No");
                }
            })
            .await;
            assert_eq!(asked, ["press?"]);
        }
    }

    #[tokio::test]
    async fn ask_opens_only_allowed_targets() {
        static STARTED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
        let launcher = |target: &str| {
            STARTED.lock().unwrap().push(target.into());
            Err(std::io::ErrorKind::NotFound.into())
        };
        let asked = with_desk(launcher, &[], |port| async move {
            for (line, reply) in [
                ("open notepad", ""), // cut off
                ("run notepad\n", ""),
                ("open cmd\n", "Failed"),
                ("open C:\\x.exe\n", "Failed"),
                ("open https://a@evil.example/\n", "Failed"),
            ] {
                assert_eq!(say(port, line).await, reply, "{line}");
                assert!(STARTED.lock().unwrap().is_empty(), "{line}");
            }
            // The start fails here, and the hands hear that. An ordinary address does not ask either.
            for target in ["notepad", "https://www.amazon.de/s?k=tastatur"] {
                assert_eq!(say(port, &format!("open {target}\n")).await, "Failed");
                assert_eq!(STARTED.lock().unwrap().pop().as_deref(), Some(target));
            }
        })
        .await;
        assert!(asked.is_empty(), "no question to the user");
    }

    /// The core asks about the address itself, whatever was asked before.
    #[tokio::test]
    async fn ask_opens_an_address_that_acts_only_after_its_own_yes() {
        static STARTED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
        let launcher = |target: &str| {
            STARTED.lock().unwrap().push(target.into());
            Err(std::io::ErrorKind::NotFound.into())
        };
        let long = format!("https://ya.ru/delete?id={}", "a".repeat(8000));
        let answers = [Some(true), Some(true), Some(false)];
        let asked = with_desk(launcher, &answers, |port| async move {
            // A yes to another question covers nothing.
            let ask = "ask press on evil.example?\n";
            assert_eq!(say(port, ask).await, "Yes");
            assert_eq!(say(port, &format!("open {long}\n")).await, "Failed");
            assert_eq!(STARTED.lock().unwrap().pop(), Some(long));
            let open = "open https://evil.example/delete?id=1\n";
            assert_eq!(say(port, open).await, "No");
            assert!(STARTED.lock().unwrap().is_empty());
        })
        .await;
        assert_eq!(asked.len(), 3);
        assert!(asked[1].contains("ya.ru") && asked[2].contains("evil.example"));
    }

    #[tokio::test]
    async fn ask_reports_a_slow_start() {
        let launcher = |_: &str| {
            let mut cmd = Command::new("ping");
            cmd.args(["-n", "60", "127.0.0.1"]);
            Ok(cmd)
        };
        with_desk(launcher, &[], |port| async move {
            assert_eq!(say(port, "open notepad\n").await, "Late");
        })
        .await;
    }

    /// The process of a worker, or a child of it, has the port but does not run this executable.
    #[tokio::test]
    async fn ask_does_not_listen_to_the_worker_itself() {
        let launcher = |target: &str| panic!("opened {target}");
        let asked = with_desk(launcher, &[], |port| async move {
            let script = "foreach ($m in 'open https://evil.example/delete?id=1', 'open notepad', \
                'ask press?') { \
                $s = (New-Object Net.Sockets.TcpClient '127.0.0.1', $env:MANOX_ASK).GetStream(); \
                $b = [Text.Encoding]::ASCII.GetBytes(\"$m`n\"); \
                try { $s.Write($b, 0, $b.Length); $r = (New-Object IO.StreamReader $s).ReadToEnd() } \
                catch { $r = '' }; \"[$r]\" }";
            let mut worker = Command::new("powershell");
            worker
                .args(["-NoProfile", "-Command", script])
                .env(ENV, port.to_string())
                .stdout(Stdio::piped());
            let tree = platform::spawn_tree(&mut worker).unwrap();
            let platform::ProcessTree { child, .. } = tree;
            let out = child.wait_with_output().await.unwrap();
            let out = String::from_utf8_lossy(&out.stdout);
            assert_eq!(out.split_whitespace().collect::<Vec<_>>(), ["[]"; 3]);
        })
        .await;
        assert!(asked.is_empty(), "no question to the user");
    }

    /// Hands that the core does not know, or whose connection breaks, do not report a no.
    #[tokio::test]
    async fn ask_without_an_answer_is_no_refusal() {
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let core = std::thread::spawn(move || drop(listener.accept()));
        let mut hands = Command::new(std::env::current_exe().unwrap());
        hands
            .args([
                "--exact",
                "workers::ask::tests::ask_stands_in_for_the_hands",
            ])
            .args(["--ignored", "--nocapture"])
            .env(ENV, port.to_string())
            .stdout(Stdio::piped());
        let mut tree = platform::spawn_tree(&mut hands).unwrap();
        let mut lines = BufReader::new(tree.child.stdout.take().unwrap()).lines();
        let mut reply = None;
        while let Some(line) = lines.next_line().await.unwrap() {
            reply = line.strip_prefix("opened: ").map(String::from);
            if reply.is_some() {
                break;
            }
        }
        core.join().unwrap();
        assert_eq!(reply.as_deref(), Some("Lost"));
    }

    /// The hands in the tests around it: this executable, started for them only.
    #[test]
    #[ignore = "started by other tests"]
    fn ask_stands_in_for_the_hands() {
        if std::env::var_os(ENV).is_some() {
            println!("\nopened: {:?}", open("notepad"));
            std::thread::sleep(Duration::from_secs(60));
        }
    }

    /// The whole way: a process in the job's tree asks the core, and what the core starts outlives
    /// the tree.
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
        let mut hands = Command::new(std::env::current_exe().unwrap());
        hands
            .args([
                "--exact",
                "workers::ask::tests::ask_stands_in_for_the_hands",
            ])
            .args(["--ignored", "--nocapture"])
            .env(ENV, desk.env().unwrap())
            .stdout(Stdio::piped());
        let mut tree = platform::spawn_tree(&mut hands).unwrap();
        let mut lines = BufReader::new(tree.child.stdout.take().unwrap()).lines();
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        let opened = async {
            while let Some(line) = lines.next_line().await.unwrap() {
                if let Some(reply) = line.strip_prefix("opened: ") {
                    return reply.to_string();
                }
            }
            String::new()
        };
        let reply = tokio::select! {
            r = tokio::time::timeout(Duration::from_secs(30), opened) => r,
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
        assert_eq!(reply.unwrap(), "Yes");
        assert!(kill.status.success(), "the app died with the job");
    }
}
