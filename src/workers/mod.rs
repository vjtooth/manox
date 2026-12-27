//! Workers run one desktop task each. No UI types here, so `manox-cli` can run them too.

use std::pin::Pin;
use std::time::Duration;

use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::oneshot;

pub mod ask;
pub mod claude;
pub mod selftest;

/// The longest a job may take.
pub const LIMIT: Duration = Duration::from_secs(600);

#[derive(Debug)]
pub enum Progress {
    /// A Russian step line. `action`: the worker called a tool, not just said something.
    Step { text: String, action: bool },
    /// The hands wait for the user's permission. A dropped `reply` is a no.
    Ask {
        question: String,
        reply: oneshot::Sender<bool>,
    },
    /// The question is settled: answered or timed out.
    Answered,
}

/// `Ok`: the 1-3 sentence result. `Err`: a short Russian reason.
pub type Outcome = Result<String, String>;

pub trait Worker: Send + Sync {
    /// Runs one task to its end. Dropping the future kills everything the worker started.
    fn run(
        &self,
        task: String,
        progress: UnboundedSender<Progress>,
    ) -> Pin<Box<dyn Future<Output = Outcome> + Send>>;
}
