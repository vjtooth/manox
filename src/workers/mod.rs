//! Workers run one desktop task each. No UI types here, so `manox-cli` can run them too.

use std::pin::Pin;

use tokio::sync::mpsc::UnboundedSender;

pub mod claude;
pub mod selftest;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Progress {
    /// A Russian step line. `action`: the worker called a tool, not just said something.
    Step { text: String, action: bool },
    /// DeskDive waits for the user to approve an action on screen, until the next `Step`.
    WaitingConfirm,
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
