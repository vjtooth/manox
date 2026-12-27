//! The question "may I?" from the hands to the core, over a loopback connection. The hands run in
//! the worker's process tree, where the stdio pipes belong to the worker. The random token keeps
//! other programs from showing questions in Manox's name; it is only in the environment.

use std::io::{BufRead, Write};
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::oneshot;

use super::Progress;

/// `port:token`, for the hands.
pub const ENV: &str = "MANOX_ASK";
/// The user has this long to answer. After it the answer is no.
const LIMIT: Duration = Duration::from_secs(60);
const LINE_MAX: u64 = 4096;

pub struct Desk {
    listener: TcpListener,
    token: String,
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
        })
    }

    pub fn env(&self) -> std::io::Result<String> {
        Ok(format!(
            "{}:{}",
            self.listener.local_addr()?.port(),
            self.token
        ))
    }

    /// Passes questions on until it is dropped, one at a time.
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
        let Some(question) = line
            .strip_prefix(&self.token)
            .and_then(|q| q.strip_prefix(' '))
        else {
            return Ok(());
        };
        let (reply, answer) = oneshot::channel();
        let _ = progress.send(Progress::Ask {
            question: question.trim().into(),
            reply,
        });
        let yes = matches!(tokio::time::timeout(LIMIT, answer).await, Ok(Ok(true)));
        let _ = progress.send(Progress::Answered);
        write.write_all(if yes { b"yes\n" } else { b"no\n" }).await
    }
}

/// Asks from the hands' process and waits. Every failure is a no.
pub fn ask(question: &str) -> bool {
    fn answer(question: &str) -> Option<String> {
        let env = std::env::var(ENV).ok()?;
        let (port, token) = env.split_once(':')?;
        let mut stream = std::net::TcpStream::connect(("127.0.0.1", port.parse().ok()?)).ok()?;
        stream
            .set_read_timeout(Some(LIMIT + Duration::from_secs(10)))
            .ok()?;
        let line = question.replace(['\r', '\n'], " ");
        stream
            .write_all(format!("{token} {line}\n").as_bytes())
            .ok()?;
        let mut reply = String::new();
        std::io::BufReader::new(stream).read_line(&mut reply).ok()?;
        Some(reply)
    }
    answer(question).is_some_and(|r| r == "yes\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn ask_reaches_the_core_and_only_yes_is_yes() {
        let desk = Desk::open().await.unwrap();
        let env = desk.env().unwrap();
        let (port, token) = env.split_once(':').unwrap();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let send = |line: String| async move {
            let mut s = TcpStream::connect(format!("127.0.0.1:{port}"))
                .await
                .unwrap();
            s.write_all(line.as_bytes()).await.unwrap();
            let mut reply = String::new();
            s.read_to_string(&mut reply).await.unwrap();
            reply
        };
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
                send("wrong press?\n".into()).await,
                "",
                "no token, no question"
            );
            for expected in ["yes\n", "no\n", "no\n"] {
                assert_eq!(send(format!("{token} press?\n")).await, expected);
            }
        };
        tokio::select! {
            _ = async { tokio::join!(user, hands) } => {}
            () = desk.serve(&tx) => unreachable!(),
        }
    }
}
