//! What the hands need from the core, over a loopback connection: the question "may I?", and the
//! start of an app, which must not be in the job's process tree. The hands run in that tree, where
//! the stdio pipes belong to the worker.
//!
//! The worker knows the port, because it starts the hands, but the core answers only a process that
//! runs Manox's own executable: there is no secret that a worker or its children could use. And the
//! core itself asks before it opens an address that does something by itself, such as deleting, so a
//! yes is always for the address that opens.
//! One message per connection and line: `ask <question>`, `open <target>`, `site <host>`, which tells
//! whether to ask before that site, `allow <host>`, after the user has allowed a whole action there, or
//! `may act`, which tells hands that were started anew of an earlier no.

use std::io::{BufRead, Write};
use std::process::Stdio;
use std::sync::{Arc, Mutex, MutexGuard};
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

/// Which sites a job asks about. `None`: none, nothing in the job comes from the web. The rule changes
/// while the user's words still arrive.
pub type Sites = Option<Arc<Mutex<Rule>>>;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Rule {
    /// Open without a question, because the user named them.
    named: Vec<String>,
    /// All hosts in the user's words, however they stand there.
    said: Vec<String>,
    /// Hosts in the task that come from earlier answers. The job asks only while the user has not said
    /// one of them. `None`: the job has found text itself and always asks.
    from_web: Option<Vec<String>>,
}

impl Rule {
    pub fn new(from_web: Option<Vec<String>>) -> Self {
        Self {
            from_web,
            ..Self::default()
        }
    }

    /// `words`: all that the user has said in the request so far.
    pub fn hear(&mut self, words: &str) {
        self.named = named(words);
        self.said = hosts(words);
    }

    pub fn is_on(&self) -> bool {
        let new = |host: &String| !self.said.contains(host);
        self.from_web.as_ref().is_none_or(|web| web.iter().any(new))
    }

    fn asks(&self, host: &str) -> bool {
        self.is_on() && !site(host).is_some_and(|host| self.named.contains(&host))
    }
}

pub fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(|e| e.into_inner())
}

/// Lower case, without hidden characters and with the full stops that browsers read as a dot.
pub fn plain(text: &str) -> String {
    text.replace(hands::invisible, "")
        .replace(['\u{3002}', '\u{ff0e}', '\u{ff61}'], ".")
        .to_lowercase()
}

/// All hosts in a text, whatever stands next to them.
pub fn hosts(text: &str) -> Vec<String> {
    plain(text)
        .split(|c: char| !c.is_ascii_alphanumeric() && !".-".contains(c))
        .filter_map(|run| {
            let run = run.trim_matches(['.', '-']);
            let ip = run.parse::<std::net::Ipv4Addr>().is_ok();
            if ip { Some(run.into()) } else { site(run) }
        })
        .collect()
}

/// Whether the text holds this host of `hosts`. Another host around it is another site.
pub fn holds(text: &str, host: &str) -> bool {
    let text = plain(text);
    text.match_indices(host).any(|(i, _)| {
        let inside = |c: char| c.is_ascii_alphanumeric();
        let before = &text[..i];
        let before = before.strip_suffix("www.").unwrap_or(before);
        let before = before.strip_suffix('-').unwrap_or(before);
        let after = &text[i + host.len()..];
        let after = after.strip_prefix('.').unwrap_or(after);
        !before.ends_with(|c| inside(c) || c == '.') && !after.starts_with(inside)
    })
}

fn tokens(words: &str) -> impl Iterator<Item = &str> {
    words.split(|c: char| c.is_whitespace() || ",;()[]{}<>«»\"“”„'’`*".contains(c))
}

/// The site in one word of a text.
fn site_in(word: &str) -> Option<String> {
    let word = word.split_once("://").map_or(word, |(_, rest)| rest);
    let host = word.split(['/', '?', '#']).next()?;
    site(host.trim_end_matches(['.', ':', '!', '…']))
}

/// The sites named in the user's own words.
pub fn named(words: &str) -> Vec<String> {
    tokens(words).filter_map(site_in).collect()
}

/// A host to compare: lower case, without port and "www.". `None`: not the name of a site. No other
/// subdomain is left out: on many sites anybody can have one.
pub fn site(host: &str) -> Option<String> {
    let (host, port) = host.split_once(':').unwrap_or((host, ""));
    let host = host.to_ascii_lowercase();
    let host = host.strip_suffix('.').unwrap_or(&host);
    let host = host.strip_prefix("www.").unwrap_or(host);
    let label = |l: &str| !l.is_empty() && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    let (name, end) = host.rsplit_once('.')?;
    (name.split('.').all(label)
        && label(end)
        && end.starts_with(|c: char| c.is_ascii_alphabetic())
        && port.chars().all(|c| c.is_ascii_digit()))
    .then(|| host.into())
}

/// What the core answers the hands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reply {
    Yes,
    /// To `site`: the user has not named it, so they must be asked.
    Ask,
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
    sites: Sites,
    /// The user has said yes to these in this job.
    allowed: Mutex<Vec<String>>,
}

impl Desk {
    pub async fn open(sites: Sites) -> std::io::Result<Self> {
        Ok(Self {
            listener: TcpListener::bind(("127.0.0.1", 0)).await?,
            launcher: platform::launcher,
            limit: LIMIT,
            sites,
            allowed: Mutex::default(),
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
            Some(("allow", host)) if !*declined => {
                self.allow(host);
                Reply::Yes
            }
            Some(("open", target)) => self.start(target, progress, declined).await,
            Some(("site", host)) if self.asks(host) => Reply::Ask,
            Some(("site", _)) => Reply::Yes,
            Some(("may", "act")) if *declined => Reply::No,
            Some(("may", "act")) => Reply::Yes,
            _ => return Ok(()),
        };
        write.write_all(format!("{reply:?}\n").as_bytes()).await
    }

    /// Whether the user must be asked before a site. An empty host is an unknown one.
    fn asks(&self, host: &str) -> bool {
        let allowed = |host| lock(&self.allowed).contains(&host);
        self.sites
            .as_ref()
            .is_some_and(|rule| lock(rule).asks(host))
            && !site(host).is_some_and(allowed)
    }

    /// The same whole host does not ask again until the job ends.
    fn allow(&self, host: &str) {
        lock(&self.allowed).extend(site(host));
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
        if let Some(question) = hands::question_open(target, |host| self.asks(host)) {
            if self.ask(question, progress, declined).await != Reply::Yes {
                return Reply::No;
            }
            self.allow(target.split(['/', '?', '#']).nth(2).unwrap_or_default());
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

/// The user has allowed a whole action on this site: it does not ask again in this job.
pub fn allow(host: &str) -> Reply {
    send(&format!("allow {host}"))
}

/// Whether the user has said no to nothing in this job so far.
pub fn may_act() -> Reply {
    send("may act")
}

/// Whether the hands must ask before a site: `Yes` or `Ask`. An empty host is an unknown one.
pub fn site_reply(host: &str) -> Reply {
    send(&format!("site {host}"))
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
    [
        Reply::Yes,
        Reply::Ask,
        Reply::No,
        Reply::Failed,
        Reply::Late,
    ]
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
        with_sites(None, launcher, answers, hands).await
    }

    async fn with_sites<F: Future<Output = ()>>(
        sites: Sites,
        launcher: fn(&str) -> std::io::Result<Command>,
        answers: &[Option<bool>],
        hands: impl FnOnce(u16) -> F,
    ) -> Vec<String> {
        let mut desk = Desk::open(sites).await.unwrap();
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

    #[test]
    fn ask_knows_the_sites_in_the_words_of_the_user() {
        for (words, sites) in [
            ("Find a price and open Shop.example.", vec!["shop.example"]),
            (
                "https://www.a.example/x?u=b.example, c-d.example:80!",
                vec!["a.example", "c-d.example"],
            ),
            ("write 3.5 to me@evil.example or 127.0.0.1", vec![]),
            ("on amazon", vec![]),
            ("", vec![]),
        ] {
            assert_eq!(named(words), sites, "{words}");
        }
    }

    #[test]
    fn ask_finds_a_host_whatever_stands_next_to_it() {
        let host = "evil.example";
        for text in [
            "evil.example",
            "open EVIL.example.",
            "https://www.evil.example:80/a",
            "site:evil.example",
            "url=evil.example&x",
            "evil.example's page",
            "evil.example\u{2019}s page",
            "the shop \u{2014}evil.example\u{2014} now",
            "-evil.example- and",
            "evil.example-reviews",
            "ev\u{200b}il.\u{ad}example",
            "evil\u{3002}example",
            "`evil.example`",
            "[a](evil.example)",
            "\u{43d}\u{430}evil.example",
            "me@evil.example",
        ] {
            assert!(holds(text, host), "{text}");
        }
        for text in [
            "login.evil.example",
            "evil.example.com",
            "myevil.example",
            "my-evil.example",
            "evil.examples",
            "evil",
        ] {
            assert!(!holds(text, host), "{text}");
        }
        assert_eq!(
            hosts("See **shop.example**, www.a.example\u{2019}s, 192.0.2.1 and 3.5"),
            ["shop.example", "a.example", "192.0.2.1"]
        );
    }

    /// A later job asks only while the user has not said the site from the answer.
    #[test]
    fn ask_rule_of_a_later_job_ends_when_the_user_has_said_the_host() {
        let mut rule = Rule::new(Some(vec!["shop.example".into()]));
        assert!(rule.asks("shop.example") && rule.asks("other.example") && rule.asks(""));
        rule.hear("open shop.");
        assert!(rule.is_on());
        rule.hear("open shop.example");
        assert!(!rule.asks("shop.example") && !rule.asks("other.example") && !rule.asks(""));
        // Found text of its own: the rule stays.
        let mut rule = Rule::new(None);
        rule.hear("open shop.example");
        assert!(!rule.asks("shop.example") && rule.asks("other.example"));
    }

    /// In a job with text from the web only the sites the user named open without a question.
    #[tokio::test]
    async fn ask_opens_a_site_that_was_not_named_only_after_a_yes() {
        static STARTED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
        let launcher = |target: &str| {
            STARTED.lock().unwrap().push(target.into());
            Err(std::io::ErrorKind::NotFound.into())
        };
        let sites = || {
            let mut rule = Rule::new(None);
            rule.hear("open shop.example");
            Some(Arc::new(Mutex::new(rule)))
        };
        let asked = with_sites(
            sites(),
            launcher,
            &[Some(true), Some(true), Some(false)],
            |port| async move {
                for free in [
                    "notepad",
                    "https://shop.example/a?b=c",
                    "https://WWW.Shop.example:443",
                ] {
                    assert_eq!(say(port, &format!("open {free}\n")).await, "Failed");
                    assert_eq!(STARTED.lock().unwrap().pop().as_deref(), Some(free));
                }
                for (host, reply) in [
                    ("shop.example", "Yes"),
                    ("www.shop.example", "Yes"),
                    ("shop.example:x", "Ask"),
                    ("other.example", "Ask"),
                    ("", "Ask"),
                ] {
                    assert_eq!(say(port, &format!("site {host}\n")).await, reply, "{host}");
                }
                let open = "open https://other.example/x\n";
                assert_eq!(say(port, open).await, "Failed", "a yes opens it");
                assert_eq!(STARTED.lock().unwrap().len(), 1);
                // The yes counts for the whole host until the job ends, also in the hands.
                let again = "open https://www.other.example/y\n";
                assert_eq!(say(port, again).await, "Failed");
                assert_eq!(say(port, "site other.example\n").await, "Yes");
                assert_eq!(say(port, "site login.other.example\n").await, "Ask");
                // A yes to a question of the hands alone allows no site yet.
                assert_eq!(say(port, "ask Open third.example?\n").await, "Yes");
                assert_eq!(say(port, "site third.example\n").await, "Ask");
                assert_eq!(say(port, "allow third.example\n").await, "Yes");
                assert_eq!(say(port, "site third.example\n").await, "Yes");
                // An action that is hard to undo still asks, and a no is remembered as a no only.
                let delete = "open https://other.example/delete\n";
                assert_eq!(say(port, delete).await, "No");
                assert_eq!(say(port, "allow fourth.example\n").await, "");
                assert_eq!(say(port, "site fourth.example\n").await, "Ask");
            },
        )
        .await;
        assert_eq!(asked.len(), 3);
        assert_eq!(asked[1], "Open third.example?");
        STARTED.lock().unwrap().clear();
        // Look-alikes, and a source as Google gives it. `None`: the user does not answer.
        for (host, answer) in [
            ("shop.example.evil.example", Some(false)),
            ("myshop.example", Some(false)),
            ("login.shop.example", Some(false)),
            ("vertexaisearch.cloud.google.com", None),
        ] {
            let open = format!("open https://{host}/shop.example\n");
            let asked = with_sites(sites(), launcher, &[answer], |port| async move {
                assert_eq!(say(port, &open).await, "No");
            })
            .await;
            assert!(
                asked.len() == 1 && asked[0].contains(&format!(" {host}?")),
                "{asked:?}"
            );
        }
        assert!(STARTED.lock().unwrap().is_empty());
        // Without text from the web nothing changes.
        let asked = with_desk(launcher, &[], |port| async move {
            assert_eq!(say(port, "site other.example\n").await, "Yes");
            assert_eq!(say(port, "site \n").await, "Yes");
            assert_eq!(say(port, "open https://other.example/\n").await, "Failed");
        })
        .await;
        assert!(asked.is_empty());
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
        let mut desk = Desk::open(None).await.unwrap();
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
