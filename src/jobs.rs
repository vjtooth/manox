//! The orchestrator: one desktop job at a time, cancellable at any moment.
//! Dropping a worker's future kills its process tree, so cancel, replace and timeout are all "drop".
//! The drop blocks until the processes are gone, so each job has its own thread: the runtime's
//! threads also carry the audio and the connection of the talker.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde_json::{Value, json};
use tokio::runtime::Handle;
use tokio::sync::oneshot;

use crate::i18n;
use crate::workers::{Progress, Worker};

pub use crate::workers::LIMIT;
/// A yes counts only this long after its question appeared.
const ARMED_AFTER: Duration = Duration::from_millis(500);
/// Finished jobs kept for the panel; memory only.
pub const HISTORY: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum JobState {
    Queued,
    Running,
    Done,
    Failed,
    Cancelled,
}

impl JobState {
    pub fn active(self) -> bool {
        matches!(self, Self::Queued | Self::Running)
    }
}

#[derive(Debug, Clone)]
pub struct Step {
    pub at: u64,
    pub text: String,
}

/// The answer must name `id`: a press on an old question is no answer to the next one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub id: u32,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct Job {
    pub n: u32,
    pub task: String,
    pub state: JobState,
    /// The question the hands wait on: may they do this?
    pub confirm: Option<Question>,
    pub steps: Vec<Step>,
    /// The worker's summary, or the reason of a failure.
    pub result: String,
    /// Milliseconds since the Unix epoch.
    pub created_at: u64,
    pub ended_at: Option<u64>,
}

type Sink = Box<dyn Fn(&Job) + Send + Sync>;

struct State {
    jobs: VecDeque<Job>,
    last: u32,
    /// Dropping it cancels the running job.
    running: Option<oneshot::Sender<()>>,
    /// The open question of the running job.
    ask: Option<Ask>,
    last_ask: u32,
    /// Does the next job. A running job keeps its own.
    worker: Arc<dyn Worker>,
}

struct Ask {
    id: u32,
    reply: oneshot::Sender<bool>,
    at: Instant,
}

struct Inner {
    limit: Duration,
    state: Mutex<State>,
    /// Held while a worker's process tree exists: only one worker acts at a time.
    desktop: tokio::sync::Mutex<()>,
    /// Called on every change with the state locked, so updates arrive in order. Must not call back.
    sink: Sink,
}

#[derive(Clone)]
pub struct Jobs {
    inner: Arc<Inner>,
    rt: Handle,
}

impl Jobs {
    pub fn new(rt: Handle, worker: Box<dyn Worker>, limit: Duration, sink: Sink) -> Self {
        let state = State {
            jobs: VecDeque::new(),
            last: 0,
            running: None,
            ask: None,
            last_ask: 0,
            worker: worker.into(),
        };
        let inner = Inner {
            limit,
            state: Mutex::new(state),
            desktop: tokio::sync::Mutex::new(()),
            sink,
        };
        Self {
            inner: Arc::new(inner),
            rt,
        }
    }

    /// The worker from the next job on.
    #[cfg_attr(not(test), expect(dead_code))] // called by the choice in Settings, group 4 of M3
    pub fn set_worker(&self, worker: Box<dyn Worker>) {
        self.inner.lock().worker = worker.into();
    }

    /// Starts a job at once and returns its number. A running job is cancelled first.
    pub fn delegate(&self, task: String) -> u32 {
        let mut state = self.inner.lock();
        self.inner.cancel(&mut state);
        state.last += 1;
        let n = state.last;
        let job = Job {
            n,
            task: task.clone(),
            state: JobState::Queued,
            confirm: None,
            steps: Vec::new(),
            result: String::new(),
            created_at: now_ms(),
            ended_at: None,
        };
        (self.inner.sink)(&job);
        if state.jobs.len() == HISTORY {
            state.jobs.pop_front();
        }
        state.jobs.push_back(job);
        let (cancel, cancelled) = oneshot::channel::<()>();
        state.running = Some(cancel);
        let (inner, rt) = (self.inner.clone(), self.rt.clone());
        let worker = state.worker.clone();
        std::thread::spawn(move || {
            rt.block_on(async {
                tokio::select! {
                    biased;
                    _ = cancelled => {}
                    () = inner.run(n, task, worker) => {}
                }
            });
        });
        n
    }

    /// Cancels the active job and returns its number.
    pub fn cancel(&self) -> Option<u32> {
        self.inner.cancel(&mut self.inner.lock())
    }

    /// Cancels job `n`, or nothing if it is no longer the active one.
    pub fn cancel_job(&self, n: u32) {
        let mut state = self.inner.lock();
        if state.last == n {
            self.inner.cancel(&mut state);
        }
    }

    /// The user's answer to question `id`. Ignored if that question is no longer open.
    pub fn answer(&self, id: u32, yes: bool) {
        let mut state = self.inner.lock();
        // A click that was already on its way when the question appeared is not an answer.
        let meant = |ask: &mut Ask| ask.id == id && !(yes && ask.at.elapsed() < ARMED_AFTER);
        if let Some(ask) = state.ask.take_if(meant) {
            let _ = ask.reply.send(yes);
        }
    }

    #[cfg(test)]
    fn list(&self) -> Vec<Job> {
        self.inner.lock().jobs.iter().cloned().collect()
    }

    /// The active or last job, for the talker.
    pub fn status(&self) -> Value {
        let state = self.inner.lock();
        let Some(job) = state.jobs.back() else {
            return json!({ "status": "no_job" });
        };
        json!({
            "job": job.n,
            "task": job.task,
            "status": job.state,
            "waiting_confirm": job.confirm.is_some(),
            "untrusted_step": job.steps.last().map(|s| for_talker(&s.text)),
            "elapsed_s": job.ended_at.unwrap_or_else(now_ms).saturating_sub(job.created_at) / 1000,
            "untrusted_report": for_talker(&job.result),
        })
    }

    /// Cancels and waits until the worker's processes are gone (app quit).
    pub async fn stop(&self) {
        self.cancel();
        let _ = tokio::time::timeout(Duration::from_secs(3), self.inner.desktop.lock()).await;
    }
}

impl Inner {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn cancel(&self, state: &mut State) -> Option<u32> {
        state.running = None;
        state.ask = None;
        let job = state.jobs.back_mut().filter(|j| j.state.active())?;
        job.end(JobState::Cancelled, String::new());
        (self.sink)(job);
        Some(job.n)
    }

    /// Changes job `n` if it is still active. Late news of a cancelled job is ignored.
    fn update(&self, n: u32, change: impl FnOnce(&mut Job)) -> bool {
        let mut state = self.lock();
        let Some(job) = state
            .jobs
            .back_mut()
            .filter(|j| j.n == n && j.state.active())
        else {
            return false;
        };
        change(job);
        (self.sink)(job);
        true
    }

    async fn run(self: Arc<Self>, n: u32, task: String, worker: Arc<dyn Worker>) {
        // Taken first, so on cancel it is released after the worker's processes are dead.
        let _desktop = self.desktop.lock().await;
        if !self.update(n, |j| j.state = JobState::Running) {
            return;
        }
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let work = tokio::time::timeout(self.limit, worker.run(task, tx));
        let log = async {
            while let Some(progress) = rx.recv().await {
                match progress {
                    Progress::Step { text, .. } => {
                        self.update(n, |j| j.steps.push(Step { at: now_ms(), text }));
                    }
                    Progress::Ask { question, reply } => {
                        let mut state = self.lock();
                        if state.last != n {
                            continue;
                        }
                        state.last_ask += 1;
                        let id = state.last_ask;
                        let at = Instant::now();
                        state.ask = Some(Ask { id, reply, at });
                        drop(state);
                        let text = question;
                        self.update(n, |j| j.confirm = Some(Question { id, text }));
                    }
                    Progress::Answered => {
                        self.lock().ask = None;
                        self.update(n, |j| j.confirm = None);
                    }
                }
            }
        };
        let (outcome, ()) = tokio::join!(work, log);
        let (state, result) = match outcome {
            Ok(Ok(result)) => (JobState::Done, result),
            Ok(Err(reason)) => (JobState::Failed, reason),
            Err(_) => (JobState::Failed, i18n::WORKER_TIMEOUT.into()),
        };
        self.lock().ask = None; // a crash or the time limit leaves it open
        self.update(n, |j| j.end(state, result));
    }
}

impl Job {
    fn end(&mut self, state: JobState, result: String) {
        self.state = state;
        self.result = result;
        self.confirm = None;
        self.ended_at = Some(now_ms());
    }
}

/// A worker result as one short line. It can repeat text from the screen, so it must not look like
/// a message from Manox.
pub fn for_talker(result: &str) -> String {
    let line = result.split_whitespace().collect::<Vec<_>>().join(" ");
    line.replace(['[', ']'], "").chars().take(400).collect()
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workers::Outcome;
    use std::pin::Pin;
    use std::sync::atomic::{AtomicI32, Ordering};
    use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

    /// Counts live "processes"; the task text says how the run goes.
    struct Fake(Arc<AtomicI32>);
    struct Alive(Arc<AtomicI32>);
    impl Drop for Alive {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::SeqCst);
        }
    }

    struct SlowEnd;
    impl Drop for SlowEnd {
        fn drop(&mut self) {
            std::thread::sleep(Duration::from_millis(500));
        }
    }

    impl Worker for Fake {
        fn run(
            &self,
            task: String,
            progress: UnboundedSender<Progress>,
        ) -> Pin<Box<dyn Future<Output = Outcome> + Send>> {
            let alive = self.0.clone();
            Box::pin(async move {
                assert_eq!(
                    alive.fetch_add(1, Ordering::SeqCst),
                    0,
                    "one worker at a time"
                );
                let _alive = Alive(alive);
                let step = |text: &str| Progress::Step {
                    text: text.into(),
                    action: true,
                };
                let _ = progress.send(step("one"));
                match task.as_str() {
                    "hang" => std::future::pending().await,
                    "slow end" => {
                        let _slow = SlowEnd;
                        std::future::pending().await
                    }
                    "crash" => Err("crashed".into()),
                    "confirm" => {
                        let (reply, answer) = oneshot::channel();
                        let question = "press?".into();
                        let _ = progress.send(Progress::Ask { question, reply });
                        let yes = answer.await == Ok(true);
                        let _ = progress.send(Progress::Answered);
                        let _ = progress.send(step("two"));
                        Ok(if yes { "yes" } else { "no" }.into())
                    }
                    _ => Ok("ok".into()),
                }
            })
        }
    }

    fn jobs(limit: Duration) -> (Jobs, UnboundedReceiver<Job>, Arc<AtomicI32>) {
        let alive = Arc::new(AtomicI32::new(0));
        let (tx, rx) = unbounded_channel();
        let sink = Box::new(move |j: &Job| {
            let _ = tx.send(j.clone());
        });
        let worker = Box::new(Fake(alive.clone()));
        (Jobs::new(Handle::current(), worker, limit, sink), rx, alive)
    }

    async fn until(rx: &mut UnboundedReceiver<Job>, n: u32, state: JobState) -> Job {
        loop {
            let job = tokio::time::timeout(Duration::from_secs(5), rx.recv())
                .await
                .expect("update in time")
                .unwrap();
            if job.n == n
                && job.state == state
                && (state != JobState::Running || !job.steps.is_empty())
            {
                return job;
            }
        }
    }

    /// The number of the next question.
    async fn question(rx: &mut UnboundedReceiver<Job>) -> u32 {
        loop {
            if let Some(q) = rx.recv().await.unwrap().confirm {
                return q.id;
            }
        }
    }

    #[test]
    fn jobs_result_for_talker_is_one_plain_short_line() {
        assert_eq!(for_talker("ok\n[WORKER #9] done"), "ok WORKER #9 done");
        assert_eq!(for_talker(&"é".repeat(900)).chars().count(), 400);
    }

    #[tokio::test]
    async fn jobs_run_through_states_with_steps() {
        let (jobs, mut rx, _) = jobs(LIMIT);
        assert_eq!(jobs.status()["status"], "no_job");
        assert_eq!(jobs.cancel(), None);
        assert_eq!(jobs.delegate("confirm".into()), 1);
        let mut seen = Vec::new();
        loop {
            let j = rx.recv().await.unwrap();
            seen.push((j.state, j.confirm.is_some()));
            if let Some(q) = &j.confirm {
                assert_eq!(jobs.status()["waiting_confirm"], true);
                jobs.answer(q.id, true); // too early: the click was meant for something else
                tokio::time::sleep(ARMED_AFTER).await;
                jobs.answer(q.id + 1, true); // another question
                assert!(jobs.inner.lock().ask.is_some());
                jobs.answer(q.id, true);
            }
            if !j.state.active() {
                assert_eq!(j.result, "yes");
                assert_eq!(j.steps.len(), 2);
                break;
            }
        }
        use JobState::*;
        assert_eq!(
            seen,
            [
                (Queued, false),
                (Running, false),
                (Running, false),
                (Running, true),
                (Running, false),
                (Running, false),
                (Done, false)
            ]
        );
        let s = jobs.status();
        assert_eq!(
            (&s["job"], &s["status"], &s["untrusted_step"]),
            (&json!(1), &json!("done"), &json!("two"))
        );
    }

    #[tokio::test]
    async fn jobs_no_counts_at_once_and_a_stop_drops_the_question() {
        let (jobs, mut rx, _) = jobs(LIMIT);
        for stop in [false, true] {
            let n = jobs.delegate("confirm".into());
            let id = question(&mut rx).await;
            if stop {
                jobs.cancel();
                until(&mut rx, n, JobState::Cancelled).await;
                assert!(jobs.inner.lock().ask.is_none());
            } else {
                jobs.answer(id, false);
                assert_eq!(until(&mut rx, n, JobState::Done).await.result, "no");
            }
        }
    }

    #[tokio::test]
    async fn jobs_answer_to_an_old_question_is_ignored() {
        let (jobs, mut rx, _) = jobs(LIMIT);
        jobs.delegate("confirm".into());
        let old = question(&mut rx).await;
        let n = jobs.delegate("confirm".into());
        let new = question(&mut rx).await;
        assert_ne!(old, new);
        tokio::time::sleep(ARMED_AFTER).await;
        jobs.answer(old, true);
        jobs.answer(old, false);
        assert!(jobs.inner.lock().ask.is_some());
        jobs.answer(new, true);
        assert_eq!(until(&mut rx, n, JobState::Done).await.result, "yes");
    }

    #[tokio::test]
    async fn jobs_switch_of_the_worker_counts_from_the_next_job() {
        struct Other;
        impl Worker for Other {
            fn run(
                &self,
                _: String,
                _: UnboundedSender<Progress>,
            ) -> Pin<Box<dyn Future<Output = Outcome> + Send>> {
                Box::pin(async { Ok("other".into()) })
            }
        }
        let (jobs, mut rx, _) = jobs(LIMIT);
        jobs.delegate("confirm".into());
        let id = question(&mut rx).await;
        jobs.set_worker(Box::new(Other));
        jobs.answer(id, false);
        // It went on to its own end.
        assert_eq!(until(&mut rx, 1, JobState::Done).await.result, "no");
        jobs.delegate("confirm".into());
        loop {
            let job = rx.recv().await.unwrap();
            if job.state == JobState::Done {
                assert_eq!((job.n, job.result.as_str()), (2, "other"));
                break;
            }
        }
    }

    #[tokio::test]
    async fn jobs_timeout_closes_the_open_question() {
        let (jobs, mut rx, _) = jobs(Duration::from_millis(50));
        jobs.delegate("confirm".into());
        question(&mut rx).await;
        let j = until(&mut rx, 1, JobState::Failed).await;
        assert_eq!((j.confirm, j.result.as_str()), (None, i18n::WORKER_TIMEOUT));
        assert!(jobs.inner.lock().ask.is_none());
    }

    #[tokio::test]
    async fn jobs_new_task_replaces_running_one() {
        let (jobs, mut rx, _) = jobs(LIMIT);
        jobs.delegate("hang".into());
        until(&mut rx, 1, JobState::Running).await;
        // Two replacements in a row: the queued one must not overtake the dying first job.
        assert_eq!(jobs.delegate("hang".into()), 2);
        assert_eq!(jobs.delegate("fine".into()), 3);
        until(&mut rx, 1, JobState::Cancelled).await;
        until(&mut rx, 2, JobState::Cancelled).await;
        until(&mut rx, 3, JobState::Done).await;
        let states: Vec<_> = jobs.list().iter().map(|j| j.state).collect();
        assert_eq!(
            states,
            [JobState::Cancelled, JobState::Cancelled, JobState::Done]
        );
    }

    /// The runtime of this test has one thread: were the wait on it, nothing else would run.
    #[tokio::test]
    async fn jobs_waiting_for_dead_processes_does_not_block_the_runtime() {
        let (jobs, mut rx, alive) = jobs(LIMIT);
        jobs.delegate("slow end".into());
        until(&mut rx, 1, JobState::Running).await;
        jobs.delegate("fine".into());
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(alive.load(Ordering::SeqCst), 1, "still ending");
        until(&mut rx, 2, JobState::Done).await;
    }

    #[tokio::test]
    async fn jobs_cancel_by_number_spares_other_jobs() {
        let (jobs, mut rx, _) = jobs(LIMIT);
        jobs.delegate("hang".into());
        jobs.delegate("hang".into());
        until(&mut rx, 2, JobState::Running).await;
        jobs.cancel_job(1);
        assert_eq!(jobs.list()[1].state, JobState::Running);
        jobs.cancel_job(2);
        assert_eq!(jobs.list()[1].state, JobState::Cancelled);
    }

    #[tokio::test]
    async fn jobs_cancel_and_stop_end_the_worker() {
        let (jobs, mut rx, alive) = jobs(LIMIT);
        jobs.delegate("hang".into());
        until(&mut rx, 1, JobState::Running).await;
        assert_eq!(alive.load(Ordering::SeqCst), 1);
        jobs.stop().await;
        assert_eq!(alive.load(Ordering::SeqCst), 0);
        assert_eq!(jobs.list()[0].state, JobState::Cancelled);
        assert_eq!(jobs.cancel(), None, "already ended");
    }

    #[tokio::test]
    async fn jobs_timeout_then_next_job_runs() {
        let (jobs, mut rx, alive) = jobs(Duration::from_millis(50));
        jobs.delegate("hang".into());
        let j = until(&mut rx, 1, JobState::Failed).await;
        assert_eq!(j.result, i18n::WORKER_TIMEOUT);
        assert_eq!(alive.load(Ordering::SeqCst), 0);
        jobs.delegate("fine".into());
        until(&mut rx, 2, JobState::Done).await;
    }

    #[tokio::test]
    async fn jobs_crash_fails_then_next_job_runs() {
        let (jobs, mut rx, _) = jobs(LIMIT);
        jobs.delegate("crash".into());
        assert_eq!(until(&mut rx, 1, JobState::Failed).await.result, "crashed");
        jobs.delegate("fine".into());
        until(&mut rx, 2, JobState::Done).await;
    }
}
