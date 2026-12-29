//! The orchestrator: one desktop job at a time, cancellable at any moment.
//! Dropping a worker's future kills its process tree, so cancel, replace and timeout are all "drop".
//! The drop blocks until the processes are gone, so each job has its own thread: the runtime's
//! threads also carry the audio and the connection of the talker.
//! One web search and one look into a folder can run beside the job: they do not touch the desktop.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde_json::{Value, json};
use tokio::runtime::Handle;
use tokio::sync::oneshot;

use crate::files::{Answer, Ask as FilesAsk, Lookup, What};
use crate::i18n;
use crate::search::{self, Found, Search};
use crate::workers::{Progress, Worker, ask};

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// For the worker.
    Task,
    /// A web search of its own. `Job::task` is the request.
    Search,
    /// A look into a folder or at the disks. `Job::task` is the place.
    Files,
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
    pub kind: Kind,
    pub task: String,
    pub state: JobState,
    /// The question the hands wait on: may they do this?
    pub confirm: Option<Question>,
    pub steps: Vec<Step>,
    /// The worker's summary, or the reason of a failure.
    pub result: String,
    /// What the search found, its own or the one in front of the task.
    pub found: Option<Arc<Found>>,
    /// What a look into a folder found.
    pub files: Option<Arc<Answer>>,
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
    /// What the user said when they asked for the last job, as far as it is known.
    words: String,
    /// What follows from them. The job has the same.
    sites: ask::Sites,
    /// The last job begins with a search.
    search_first: bool,
    /// What runs beside the job, at most one of each kind. Dropping the sender cancels it.
    beside: Vec<(Job, oneshot::Sender<()>)>,
}

struct Ask {
    id: u32,
    reply: oneshot::Sender<bool>,
    at: Instant,
}

struct Inner {
    search: Search,
    lookup: Lookup,
    worker: Box<dyn Worker>,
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
    pub fn new(
        rt: Handle,
        worker: Box<dyn Worker>,
        search: Search,
        lookup: Lookup,
        limit: Duration,
        sink: Sink,
    ) -> Self {
        let state = State {
            jobs: VecDeque::new(),
            last: 0,
            running: None,
            ask: None,
            last_ask: 0,
            words: String::new(),
            sites: None,
            search_first: false,
            beside: Vec::new(),
        };
        let inner = Inner {
            search,
            lookup,
            worker,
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

    #[cfg(test)]
    pub fn delegate(&self, task: String) -> u32 {
        self.delegate_after(None, task, Vec::new())
    }

    /// Starts a job at once and returns its number. A running job is cancelled first. The worker
    /// starts after the search `query` and gets what it found. Such a job asks before sites that the
    /// user has not named, and so does one with hosts `from_web` in its task.
    pub fn delegate_after(
        &self,
        query: Option<String>,
        task: String,
        from_web: Vec<String>,
    ) -> u32 {
        let mut state = self.inner.lock();
        self.inner.cancel(&mut state);
        state.last += 1;
        let n = state.last;
        let job = Job::new(n, Kind::Task, task.clone());
        (self.inner.sink)(&job);
        if state.jobs.len() == HISTORY {
            state.jobs.pop_front();
        }
        state.jobs.push_back(job);
        state.search_first = query.is_some();
        state.words.clear();
        let from_web = query.is_none().then_some(from_web);
        let asks = from_web.as_ref().is_none_or(|web| !web.is_empty());
        state.sites = asks.then(|| Arc::new(Mutex::new(ask::Rule::new(from_web))));
        let sites = state.sites.clone();
        let (cancel, cancelled) = oneshot::channel::<()>();
        state.running = Some(cancel);
        let (inner, rt) = (self.inner.clone(), self.rt.clone());
        std::thread::spawn(move || {
            rt.block_on(async {
                tokio::select! {
                    biased;
                    _ = cancelled => {}
                    () = inner.run(n, query, task, sites) => {}
                }
            });
        });
        n
    }

    /// Starts a web search beside the job and returns its number. A running search is cancelled.
    pub fn search(&self, query: String) -> u32 {
        let found = (self.inner.search)(query.clone());
        self.beside(Kind::Search, query, i18n::STEP_SEARCH, async move {
            let found = found.await?;
            Ok(move |job: &mut Job| {
                job.found = Some(found);
                String::new()
            })
        })
    }

    /// Starts a look into a folder beside the job and the search and returns its number. A running
    /// one is cancelled.
    pub fn look(&self, ask: FilesAsk) -> u32 {
        let title = ask.title();
        let step = match ask.what {
            What::Sizes => i18n::STEP_SIZES,
            What::List => i18n::STEP_LIST,
            What::Disks => i18n::STEP_DISKS,
        };
        let answer = (self.inner.lookup)(ask);
        self.beside(Kind::Files, title, step, async move {
            let answer = answer.await?;
            Ok(move |job: &mut Job| {
                let summary = answer.summary();
                job.files = Some(answer);
                summary
            })
        })
    }

    /// Runs `work` next to the worker. It gives what puts the answer into the job and returns the
    /// result line, or the reason of a failure.
    fn beside<F: FnOnce(&mut Job) -> String + Send + 'static>(
        &self,
        kind: Kind,
        task: String,
        step: &str,
        work: impl Future<Output = Result<F, String>> + Send + 'static,
    ) -> u32 {
        let mut state = self.inner.lock();
        self.inner.cancel_beside(&mut state, kind);
        state.last += 1;
        let n = state.last;
        let mut job = Job::new(n, kind, task);
        job.state = JobState::Running;
        job.step(step.into());
        (self.inner.sink)(&job);
        let (cancel, cancelled) = oneshot::channel::<()>();
        state.beside.push((job, cancel));
        let inner = self.inner.clone();
        self.rt.spawn(async move {
            let outcome = tokio::select! {
                biased;
                _ = cancelled => return,
                outcome = work => outcome,
            };
            let mut state = inner.lock();
            if let Some(at) = state.beside.iter().position(|(job, _)| job.n == n) {
                let (mut job, _) = state.beside.remove(at);
                match outcome {
                    Ok(put) => {
                        let result = put(&mut job);
                        job.end(JobState::Done, result);
                    }
                    Err(reason) => job.end(JobState::Failed, reason),
                }
                (inner.sink)(&job);
            }
        });
        n
    }

    /// Cancels the running search or lookup and returns its number.
    pub fn cancel_beside(&self, kind: Kind) -> Option<u32> {
        self.inner.cancel_beside(&mut self.inner.lock(), kind)
    }

    /// Cancels the active job and returns its number.
    pub fn cancel(&self) -> Option<u32> {
        self.inner.cancel(&mut self.inner.lock())
    }

    /// The user's own words in the request for job `n`; the transcript can come in pieces. They count
    /// also after the worker has started.
    pub fn hear(&self, n: u32, words: &str) {
        let mut state = self.inner.lock();
        if state.jobs.back().is_some_and(|j| j.n == n) {
            state.words.push_str(words);
            if let Some(rule) = &state.sites {
                ask::lock(rule).hear(&state.words);
            }
        }
    }

    /// The last job asks before sites that the user has not named.
    #[cfg(test)]
    pub fn asks_sites(&self) -> bool {
        let state = self.inner.lock();
        state.sites.as_ref().is_some_and(|r| ask::lock(r).is_on())
    }

    #[cfg(test)]
    pub fn words(&self) -> String {
        self.inner.lock().words.clone()
    }

    /// Cancels the active job if its own search has not ended yet, and returns its number.
    pub fn cancel_in_search(&self) -> Option<u32> {
        let mut state = self.inner.lock();
        let searching = state.search_first && state.jobs.back()?.found.is_none();
        searching.then(|| self.inner.cancel(&mut state)).flatten()
    }

    /// Cancels job, search or lookup `n`, or nothing if it has ended.
    pub fn cancel_job(&self, n: u32) {
        let mut state = self.inner.lock();
        if state.jobs.back().is_some_and(|j| j.n == n) {
            self.inner.cancel(&mut state);
        } else if let Some(kind) = state.beside.iter().find(|(j, _)| j.n == n) {
            let kind = kind.0.kind;
            self.inner.cancel_beside(&mut state, kind);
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

    /// The active or last job, the running search and the running lookup, for the talker.
    pub fn status(&self) -> Value {
        let state = self.inner.lock();
        let mut status = state
            .jobs
            .back()
            .map_or_else(|| json!({ "status": "no_job" }), Job::status);
        for (job, _) in &state.beside {
            let (kind, task) = match job.kind {
                Kind::Files => ("files", "place"),
                _ => ("search", "query"),
            };
            status[kind] = json!({ kind: job.n, task: job.task, "elapsed_s": job.seconds() });
        }
        status
    }

    /// The answer from the web that the last job has.
    pub fn web_answer(&self) -> Option<Arc<Found>> {
        self.inner.lock().jobs.back()?.found.clone()
    }

    /// Cancels and waits until the worker's processes are gone (app quit).
    pub async fn stop(&self) {
        self.cancel_beside(Kind::Search);
        self.cancel_beside(Kind::Files);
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

    fn cancel_beside(&self, state: &mut State, kind: Kind) -> Option<u32> {
        let at = state.beside.iter().position(|(job, _)| job.kind == kind)?;
        let (mut job, _) = state.beside.remove(at);
        job.end(JobState::Cancelled, String::new());
        (self.sink)(&job);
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

    async fn run(self: Arc<Self>, n: u32, query: Option<String>, task: String, sites: ask::Sites) {
        // Taken first, so on cancel it is released after the worker's processes are dead.
        let _desktop = self.desktop.lock().await;
        if !self.update(n, |j| j.state = JobState::Running) {
            return;
        }
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let work = tokio::time::timeout(self.limit, async {
            let task = match query {
                Some(query) => {
                    self.update(n, |j| j.step(i18n::search_step(&query)));
                    let found = (self.search)(query).await?;
                    self.update(n, |j| j.found = Some(found.clone()));
                    search::for_worker(&task, &found)
                }
                None => task,
            };
            self.worker.run(task, sites, tx).await
        });
        let log = async {
            while let Some(progress) = rx.recv().await {
                match progress {
                    Progress::Step { text, .. } => {
                        self.update(n, |j| j.step(text));
                    }
                    Progress::Ask { question, reply } => {
                        let mut state = self.lock();
                        if state.jobs.back().is_none_or(|j| j.n != n) {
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
    fn new(n: u32, kind: Kind, task: String) -> Self {
        Self {
            n,
            kind,
            task,
            state: JobState::Queued,
            confirm: None,
            steps: Vec::new(),
            result: String::new(),
            found: None,
            files: None,
            created_at: now_ms(),
            ended_at: None,
        }
    }

    fn step(&mut self, text: String) {
        self.steps.push(Step { at: now_ms(), text });
    }

    /// From its start to its end or now.
    fn seconds(&self) -> u64 {
        let end = self.ended_at.unwrap_or_else(now_ms);
        end.saturating_sub(self.created_at) / 1000
    }

    fn status(&self) -> Value {
        json!({
            "job": self.n,
            "task": self.task,
            "status": self.state,
            "waiting_confirm": self.confirm.is_some(),
            "untrusted_step": self.steps.last().map(|s| for_talker(&s.text)),
            "elapsed_s": self.seconds(),
            "untrusted_report": for_talker(&self.result),
        })
    }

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
    one_line(result, 400)
}

/// The same for text that may be longer.
pub fn one_line(text: &str, max: usize) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    line.replace(['[', ']'], "").chars().take(max).collect()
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
    use crate::files::{Found as InFolder, List};
    use crate::workers::{Outcome, Sites};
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
            _: Sites,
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
                // Below it is what a search found.
                match task.lines().next().unwrap_or_default() {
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

    /// `hang` never answers, `fail` fails.
    fn fake_search() -> Search {
        Box::new(|query| {
            Box::pin(async move {
                match query.as_str() {
                    "hang" => std::future::pending().await,
                    "fail" => Err("nothing".into()),
                    _ => Ok(Arc::new(Found {
                        text: format!("found {query}"),
                        partial: false,
                        query,
                        sources: Vec::new(),
                        google: Vec::new(),
                    })),
                }
            })
        })
    }

    /// `hang` never answers, `fail` fails.
    fn fake_lookup() -> Lookup {
        Box::new(|ask| {
            Box::pin(async move {
                match ask.title().as_str() {
                    "hang" => std::future::pending().await,
                    "fail" => Err("nothing".into()),
                    _ => Ok(Arc::new(Answer {
                        ask,
                        path: "/x".into(),
                        place: "x".into(),
                        home: None,
                        partial: false,
                        found: InFolder::List(List::default()),
                    })),
                }
            })
        })
    }

    fn jobs(limit: Duration) -> (Jobs, UnboundedReceiver<Job>, Arc<AtomicI32>) {
        let alive = Arc::new(AtomicI32::new(0));
        let (tx, rx) = unbounded_channel();
        let sink = Box::new(move |j: &Job| {
            let _ = tx.send(j.clone());
        });
        let worker = Box::new(Fake(alive.clone()));
        let jobs = Jobs::new(
            Handle::current(),
            worker,
            fake_search(),
            fake_lookup(),
            limit,
            sink,
        );
        (jobs, rx, alive)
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

    #[tokio::test]
    async fn jobs_search_runs_beside_a_job() {
        let (jobs, mut rx, _) = jobs(LIMIT);
        assert_eq!(jobs.cancel_beside(Kind::Search), None);
        jobs.delegate("confirm".into());
        let id = question(&mut rx).await;
        assert_eq!(jobs.search("hang".into()), 2);
        let status = jobs.status();
        assert_eq!(
            (&status["job"], &status["search"]["search"]),
            (&json!(1), &json!(2))
        );
        // A second search replaces the first one; the job and its question stay.
        assert_eq!(jobs.search("x".into()), 3);
        until(&mut rx, 2, JobState::Cancelled).await;
        let done = until(&mut rx, 3, JobState::Done).await;
        assert!(done.kind == Kind::Search && done.steps[0].text == i18n::STEP_SEARCH);
        assert_eq!(done.found.unwrap().text, "found x");
        assert!(jobs.status().get("search").is_none());
        tokio::time::sleep(ARMED_AFTER).await;
        jobs.answer(id, true);
        assert_eq!(until(&mut rx, 1, JobState::Done).await.result, "yes");
        jobs.search("fail".into());
        let failed = until(&mut rx, 4, JobState::Failed).await;
        assert_eq!((failed.result.as_str(), failed.found), ("nothing", None));
    }

    #[tokio::test]
    async fn jobs_question_works_after_a_search_took_the_next_number() {
        let (jobs, mut rx, _) = jobs(LIMIT);
        jobs.delegate("confirm".into());
        jobs.search("hang".into());
        let id = question(&mut rx).await;
        assert!(jobs.inner.lock().ask.as_ref().is_some_and(|a| a.id == id));
        jobs.cancel_job(1);
        assert_eq!(jobs.list()[0].state, JobState::Cancelled);
        assert!(!jobs.inner.lock().beside.is_empty(), "the search goes on");
        jobs.cancel_job(1); // ended: nothing happens
        jobs.cancel_job(2);
        assert!(jobs.inner.lock().beside.is_empty());
        until(&mut rx, 2, JobState::Cancelled).await;
        tokio::task::yield_now().await;
        assert!(rx.try_recv().is_err(), "no news after a cancel");
    }

    #[tokio::test]
    async fn jobs_lookup_runs_beside_a_job_and_a_search() {
        let (jobs, mut rx, _) = jobs(LIMIT);
        let look = |place: &str| jobs.look(FilesAsk::new("list", place).unwrap());
        jobs.delegate("hang".into());
        jobs.search("hang".into());
        assert_eq!(look("hang"), 3);
        let status = jobs.status();
        assert_eq!(status["job"], 1);
        assert_eq!(status["search"]["search"], 2);
        assert_eq!(
            (&status["files"]["files"], &status["files"]["place"]),
            (&json!(3), &json!("hang"))
        );
        // A second lookup replaces the first one only.
        assert_eq!(look("x"), 4);
        until(&mut rx, 3, JobState::Cancelled).await;
        let done = until(&mut rx, 4, JobState::Done).await;
        assert!(done.kind == Kind::Files && done.files.is_some() && done.found.is_none());
        assert!(!done.result.is_empty() && done.steps[0].text == i18n::STEP_LIST);
        let status = jobs.status();
        assert_eq!(
            (&status["job"], &status["search"]["search"]),
            (&json!(1), &json!(2))
        );
        assert!(status.get("files").is_none());
        look("fail");
        assert_eq!(until(&mut rx, 5, JobState::Failed).await.result, "nothing");
        look("hang");
        jobs.cancel_job(6);
        until(&mut rx, 6, JobState::Cancelled).await;
        assert_eq!(jobs.cancel_beside(Kind::Files), None);
        assert_eq!(jobs.cancel_beside(Kind::Search), Some(2));
        jobs.cancel();
    }

    #[tokio::test]
    async fn jobs_cancel_in_search_leaves_a_working_job_alone() {
        let (jobs, mut rx, _) = jobs(LIMIT);
        assert_eq!(jobs.cancel_in_search(), None);
        jobs.delegate_after(Some("hang".into()), "write it".into(), Vec::new());
        until(&mut rx, 1, JobState::Running).await;
        assert_eq!(jobs.cancel_in_search(), Some(1));
        until(&mut rx, 1, JobState::Cancelled).await;
        assert_eq!(jobs.cancel_in_search(), None, "ended");
        // The worker has begun: with the answer of the search, or without a search.
        jobs.delegate_after(Some("x".into()), "hang".into(), Vec::new());
        while until(&mut rx, 2, JobState::Running).await.steps.len() < 2 {}
        assert_eq!(jobs.cancel_in_search(), None);
        jobs.delegate("hang".into());
        until(&mut rx, 3, JobState::Running).await;
        assert_eq!(jobs.cancel_in_search(), None);
        jobs.cancel();
    }

    /// Keeps the tasks it gets.
    type Kept = (String, Option<ask::Rule>);
    struct Keeps(Arc<Mutex<Vec<Kept>>>);
    impl Worker for Keeps {
        fn run(
            &self,
            task: String,
            sites: Sites,
            _: UnboundedSender<Progress>,
        ) -> Pin<Box<dyn Future<Output = Outcome> + Send>> {
            let sites = sites.map(|s| ask::lock(&s).clone());
            self.0.lock().unwrap().push((task, sites));
            Box::pin(async { Ok("written".into()) })
        }
    }

    #[tokio::test]
    async fn jobs_worker_starts_after_the_search_with_its_answer() {
        let tasks = Arc::new(Mutex::new(Vec::new()));
        let (tx, mut rx) = unbounded_channel();
        let sink = Box::new(move |j: &Job| {
            let _ = tx.send(j.clone());
        });
        let worker = Box::new(Keeps(tasks.clone()));
        let jobs = Jobs::new(
            Handle::current(),
            worker,
            fake_search(),
            fake_lookup(),
            LIMIT,
            sink,
        );
        jobs.delegate_after(Some("rate".into()), "write it".into(), Vec::new());
        let done = until(&mut rx, 1, JobState::Done).await;
        assert!(done.kind == Kind::Task && done.task == "write it" && done.result == "written");
        assert_eq!(done.steps[0].text, i18n::search_step("rate"));
        let found = done.found.unwrap();
        assert_eq!(
            *tasks.lock().unwrap(),
            [(
                search::for_worker("write it", &found),
                Some(ask::Rule::new(None))
            )]
        );
        // Without an answer, or cancelled before it, the worker never starts.
        jobs.delegate_after(Some("fail".into()), "write it".into(), Vec::new());
        assert_eq!(until(&mut rx, 2, JobState::Failed).await.result, "nothing");
        jobs.delegate_after(Some("hang".into()), "write it".into(), Vec::new());
        until(&mut rx, 3, JobState::Running).await;
        jobs.cancel();
        until(&mut rx, 3, JobState::Cancelled).await;
        assert_eq!(tasks.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn jobs_tell_the_worker_which_sites_the_user_named() {
        let tasks = Arc::new(Mutex::new(Vec::new()));
        let (tx, mut rx) = unbounded_channel();
        let sink = Box::new(move |j: &Job| {
            let _ = tx.send(j.clone());
        });
        // The search ends when the test says so.
        let go = Arc::new(tokio::sync::Notify::new());
        let gate = go.clone();
        let search: Search = Box::new(move |query| {
            let (gate, found) = (gate.clone(), fake_search()(query));
            Box::pin(async move {
                gate.notified().await;
                found.await
            })
        });
        let worker = Box::new(Keeps(tasks.clone()));
        let jobs = Jobs::new(
            Handle::current(),
            worker,
            search,
            fake_lookup(),
            LIMIT,
            sink,
        );
        // Neither the task nor the found text names a site.
        let task = "open wording.example";
        let n = jobs.delegate_after(Some("source.example".into()), task.into(), Vec::new());
        jobs.hear(n, "find it and open shop.");
        jobs.hear(n, "example");
        jobs.hear(n + 1, " evil.example");
        go.notify_one();
        until(&mut rx, n, JobState::Done).await;
        // The next job starts without these words, and without a search every site is open.
        let n = jobs.delegate_after(Some("x".into()), task.into(), Vec::new());
        go.notify_one();
        until(&mut rx, n, JobState::Done).await;
        jobs.delegate(task.into());
        until(&mut rx, n + 1, JobState::Done).await;
        // With a host from an earlier answer.
        let web = vec!["wording.example".to_string()];
        jobs.delegate_after(None, task.into(), web.clone());
        until(&mut rx, n + 2, JobState::Done).await;
        let sites: Vec<_> = tasks.lock().unwrap().iter().map(|t| t.1.clone()).collect();
        let mut named = ask::Rule::new(None);
        named.hear("shop.example");
        let rules = [
            Some(named),
            Some(ask::Rule::new(None)),
            None,
            Some(ask::Rule::new(Some(web))),
        ];
        assert_eq!(sites, rules);
    }
}
