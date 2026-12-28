//! The capsule: a pill at the bottom centre of the screen that shows the voice phase and the job.
//! Hidden while there is neither.

use rune::{AppHandle, Color, Cx, El, TextStyle, Tx, col, el, row, text};
use rune_kit::{Button, ButtonVariant, Kit, Loader};

use super::{Panel, open_found, open_panel, open_web};
use crate::i18n;
use crate::jobs::Jobs;
use crate::jobs::Question;
use crate::search;
use crate::voice::{GoogleLine, JobLine, Phase, PhaseInfo};

pub const ONE_LINE: (f32, f32) = (320.0, 44.0);
/// Wider, so the line with the Google query says something.
const WIDE: f32 = 420.0;
/// Added by every line after the first.
const LINE: f32 = 24.0;
/// Added below the lines while a question is open.
const BUTTONS: f32 = 56.0;
const ROW: f32 = 18.0;
const ROWS_MAX: usize = 11;
const AMBER: u32 = 0xffb340;

/// Only the end of a long answer is shown.
const CAPTION_MAX: usize = 60;
const BARS: usize = 5;

/// The voice phase, the job, the search, the look into a folder and the way to the answer take one text line each. Without a
/// line the capsule is hidden.
pub fn lines(info: &PhaseInfo) -> u8 {
    u8::from(info.phase != Phase::Idle)
        + u8::from(info.job.is_some())
        + u8::from(info.search.is_some())
        + u8::from(info.files.is_some())
        + u8::from(info.google.is_some())
}

pub fn size(info: &PhaseInfo) -> (f32, f32) {
    let mut h = ONE_LINE.1 + LINE * f32::from(lines(info).saturating_sub(1));
    let rows = rows(info);
    if rows > 0 {
        h += BUTTONS + rows as f32 * ROW;
    }
    let wide = info.google.is_some();
    (if wide { WIDE } else { ONE_LINE.0 }, h)
}

/// Only while something can be pressed; otherwise clicks reach the window below.
pub fn takes_clicks(info: &PhaseInfo) -> bool {
    info.phase == Phase::Error || rows(info) > 0 || info.google.is_some()
}

/// Text rows the question needs, 0 without one. It must never be cut: it says what is allowed.
pub fn rows(info: &PhaseInfo) -> usize {
    let question = info.job.as_ref().and_then(|j| j.confirm.as_ref());
    question.map_or(0, |q| {
        q.text.chars().count().div_ceil(28).clamp(2, ROWS_MAX)
    })
}

pub struct Capsule {
    pub info: PhaseInfo,
    pub caption: String,
    /// 0 to 1.
    pub level: f32,
    pub ticks: u32,
    /// The panel to open on a click; `None` in scenes.
    pub panel: Option<AppHandle<Panel>>,
    /// Takes the answers; `None` in scenes.
    pub jobs: Option<(Jobs, tokio::runtime::Handle)>,
}

impl Default for Capsule {
    fn default() -> Self {
        Self {
            info: PhaseInfo {
                phase: Phase::Idle,
                reason: None,
                detail: String::new(),
                hotkey: String::new(),
                job: None,
                search: None,
                files: None,
                google: None,
            },
            caption: String::new(),
            level: 0.0,
            ticks: 0,
            panel: None,
            jobs: None,
        }
    }
}

impl Capsule {
    pub fn set_phase(&mut self, info: PhaseInfo) {
        if info.phase != Phase::Speaking {
            self.caption.clear();
        }
        self.info = info;
    }

    pub fn set_caption(&mut self, text: &str) {
        let chars = text.chars().count();
        self.caption = if chars > CAPTION_MAX {
            let tail = text.chars().skip(chars - CAPTION_MAX + 1);
            std::iter::once('…').chain(tail).collect()
        } else {
            text.into()
        };
    }

    pub fn set_level(&mut self, mic: f32, out: f32) {
        let raw = if self.info.phase == Phase::Speaking {
            out
        } else {
            mic
        };
        self.level = (raw * 6.0).min(1.0);
        self.ticks = self.ticks.wrapping_add(1);
    }

    fn answer(&self, question: u32, yes: bool) {
        if let Some((jobs, rt)) = &self.jobs {
            let jobs = jobs.clone();
            rt.spawn(async move { jobs.answer(question, yes) });
        }
    }

    /// Bar height from 0 to 1. Each bar has its own jitter, so the waveform moves even at a
    /// steady level.
    fn bar(&self, i: usize) -> f32 {
        let jitter = (self.ticks as usize * 37 + i * 61) % 100;
        self.level * (0.5 + jitter as f32 / 200.0)
    }
}

pub fn view(c: &Capsule, cx: &mut Cx<Capsule>) -> El {
    let phase = c.info.phase;
    let hotkey = &c.info.hotkey;
    let (label, line, tint) = match phase {
        Phase::Idle => ("Manox", String::new(), Color::TRANSPARENT),
        Phase::Listening => (
            i18n::CAPSULE_LISTENING,
            format!("{} {hotkey}", i18n::LISTENING).trim_end().into(),
            Color::srgb(0x6ea8ff),
        ),
        Phase::Speaking => (
            i18n::CAPSULE_SPEAKING,
            c.caption.clone(),
            Color::srgb(0x7ee0b0),
        ),
        Phase::Error => {
            let reason = i18n::reason_text(c.info.reason);
            (reason, reason.into(), Color::srgb(0xff5a4f))
        }
    };
    let job = c.info.job.as_ref();
    let mut name = label.to_owned();
    if let Some(job) = job {
        name = format!("{name}, {}", i18n::capsule_job(job.n, step(job)));
    }
    if let Some(search) = &c.info.search {
        // Without the seconds: a screen reader would read every one of them.
        name = format!("{name}, {}", i18n::search_step(&search.query));
    }
    if let Some(files) = &c.info.files {
        name = format!("{name}, {}", i18n::capsule_files(&files.query));
    }
    let mut root = col()
        .key("capsule")
        .role("status")
        .label(name)
        .w_full()
        .h_full()
        .justify_center()
        .gap(4.0)
        .px(16.0)
        .fill(Color::srgb(0x141418).alpha(0.85))
        .radius(ONE_LINE.1 / 2.0)
        .border(
            1.0,
            if phase == Phase::Error {
                tint
            } else if job.is_some_and(|j| j.confirm.is_some()) {
                Color::srgb(AMBER)
            } else {
                Color::srgb(0xffffff).alpha(0.18)
            },
        );
    if phase != Phase::Idle {
        root = root.child(voice_line(c, cx, line, tint));
    }
    if let Some(job) = job {
        root = root.child(job_line(job));
        if let Some(question) = &job.confirm {
            root = root.child(question_box(question));
        }
    }
    if let Some(search) = &c.info.search {
        let line = i18n::capsule_search(&search.query);
        root = root.child(running_line("search", line, search.seconds));
    }
    if let Some(files) = &c.info.files {
        let line = i18n::capsule_files(&files.query);
        root = root.child(running_line("files", line, files.seconds));
    }
    if let Some(google) = &c.info.google {
        root = root.child(google_line(google));
    }
    if phase != Phase::Error {
        return root;
    }
    // Clicks reach the capsule only when `takes_clicks`.
    root.on_press(|c: &mut Capsule, _: &mut Tx| {
        if let Some(panel) = &c.panel {
            open_panel(panel, false);
        }
    })
}

fn line_text(line: impl Into<String>, weight: f32) -> El {
    text(line.into())
        .font(TextStyle::new(14.0, weight))
        .color(Color::srgb(0xf2f2f5))
        .a11y_hidden()
}

fn voice_line(c: &Capsule, cx: &mut Cx<Capsule>, line: String, tint: Color) -> El {
    let phase = c.info.phase;
    let sign = if phase == Phase::Error {
        el().size(4.0, 20.0).radius(2.0).fill(tint)
    } else if cx.is_reduced_motion() {
        // A static level bar instead of the moving waveform.
        el().size(40.0, 6.0)
            .radius(3.0)
            .fill(Color::srgb(0xffffff).alpha(0.2))
            .child(el().size(40.0 * c.level, 6.0).radius(3.0).fill(tint))
    } else {
        row()
            .h(24.0)
            .center_y()
            .gap(3.0)
            .children((0..BARS).map(|i| {
                el().key(format!("bar{i}"))
                    .size(4.0, 4.0 + 20.0 * c.bar(i))
                    .radius(2.0)
                    .fill(tint)
            }))
    };
    let mut line = line_text(line, 400.0).key("line");
    if phase == Phase::Speaking {
        line = line.truncate().elide_head().shrink();
    }
    row()
        .key("voice")
        .w_full()
        .center_y()
        .gap(10.0)
        .child(sign.key("sign").a11y_hidden())
        .child(line)
}

fn step(job: &JobLine) -> &str {
    if job.confirm.is_some() {
        i18n::JOB_CONFIRM
    } else if job.step.is_empty() {
        i18n::JOB_STARTING
    } else {
        &job.step
    }
}

fn job_line(job: &JobLine) -> El {
    let ring = if job.confirm.is_some() {
        el().size(14.0, 14.0).radius(7.0).fill(Color::srgb(AMBER))
    } else {
        ring()
    };
    row()
        .key("job")
        .w_full()
        .center_y()
        .gap(10.0)
        .child(ring.key("ring").a11y_hidden())
        .child(line_text(format!("#{}", job.n), 600.0).key("job-n"))
        .child(
            line_text(step(job), 400.0)
                .key("job-step")
                .truncate()
                .shrink(),
        )
}

/// Stands still under reduced motion. 15 fps: the capsule is drawn by the CPU.
fn ring() -> El {
    Loader::new()
        .size(14.0)
        .color(Color::srgb(0x6ea8ff))
        .fps(15.0)
        .build(&Kit::neutral(true))
}

/// What runs beside the job.
fn running_line(key: &'static str, line: String, seconds: u64) -> El {
    row()
        .key(key)
        .w_full()
        .center_y()
        .gap(10.0)
        .child(ring().key("beside-ring").a11y_hidden())
        .child(
            line_text(line, 400.0)
                .key("beside-text")
                .truncate()
                .shrink(),
        )
        .child(line_text(i18n::job_elapsed(seconds), 400.0).key("beside-time"))
}

/// The way to the whole answer, for a search with the line about Google.
fn google_line(line: &GoogleLine) -> El {
    let small = |line: &str| {
        text(line.to_owned())
            .font(TextStyle::new(12.0, 400.0))
            .color(Color::srgb(0xf2f2f5).alpha(0.75))
    };
    // The padding makes the target high enough to hit.
    let link = |line: &str| {
        small(line)
            .role("link")
            .color(Color::srgb(0x6ea8ff))
            .py(5.0)
    };
    let mut root = row().key("google").w_full().center_y().gap(6.0);
    if let Some(query) = &line.first {
        let url = search::google_url(query);
        root = root
            .child(small(i18n::SEARCH_LINE.trim_end()).key("google-label"))
            .child(
                link(query)
                    .key("google-query")
                    .truncate()
                    .shrink()
                    .on_press(move |_: &mut Capsule, tx: &mut Tx| open_web(&url, tx)),
            );
    }
    if line.first.is_none() {
        root = root.child(small(i18n::ANSWER_READY).key("answer-ready"));
    }
    if line.more > 0 {
        root = root.child(small(&i18n::search_more(line.more)).key("google-more"));
    }
    let n = line.n;
    root.child(el().grow(1.0)).child(
        link(i18n::SEARCH_OPEN)
            .key("answer")
            .role("button")
            .label(i18n::SEARCH_OPEN_LABEL)
            .on_press(move |c: &mut Capsule, _: &mut Tx| {
                if let Some(panel) = &c.panel {
                    open_found(panel, n);
                }
            }),
    )
}

fn question_box(question: &Question) -> El {
    let id = question.id;
    let k = Kit::neutral(true);
    let button = |label: &'static str, yes: bool| {
        Button::new(label)
            .variant(if yes {
                ButtonVariant::Contrast
            } else {
                ButtonVariant::Neutral
            })
            .on_press(move |c: &mut Capsule| c.answer(id, yes))
            .build(&k)
            .key(if yes { "allow" } else { "deny" })
    };
    col()
        .key("question")
        .role("alertdialog")
        .label(question.text.clone())
        .w_full()
        .gap(8.0)
        .child(
            line_text(&question.text, 400.0)
                .key("question-text")
                .wrap_anywhere()
                .max_lines(ROWS_MAX)
                .w_full(),
        )
        .child(
            row()
                .gap(8.0)
                .child(button(i18n::ASK_ALLOW, true))
                .child(button(i18n::ASK_DENY, false)),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voice::SearchLine;

    #[test]
    fn capsule_caption_keeps_the_end() {
        let mut c = Capsule::default();
        c.set_caption("short");
        assert_eq!(c.caption, "short");
        c.set_caption(&format!("{}end", "é".repeat(CAPTION_MAX)));
        assert_eq!(c.caption.chars().count(), CAPTION_MAX);
        assert!(c.caption.starts_with("…é") && c.caption.ends_with("end"));
    }

    #[test]
    fn capsule_grows_with_its_lines() {
        let mut info = Capsule::default().info;
        assert_eq!(lines(&info), 0, "hidden");
        info.job = Some(JobLine {
            n: 1,
            step: String::new(),
            confirm: None,
        });
        assert_eq!(size(&info), ONE_LINE);
        info.phase = Phase::Speaking;
        assert_eq!(size(&info), (320.0, 68.0));
        info.search = Some(SearchLine {
            query: "x".into(),
            seconds: 1,
        });
        assert_eq!(size(&info), (320.0, 92.0));
        assert!(!takes_clicks(&info), "nothing to press");
        info.search = None;
        info.google = Some(GoogleLine {
            n: 2,
            first: Some("x".into()),
            more: 0,
        });
        assert_eq!(size(&info), (WIDE, 92.0));
        assert!(takes_clicks(&info));
    }

    #[test]
    fn capsule_level_follows_the_phase() {
        let mut c = Capsule::default();
        c.set_level(0.1, 1.0);
        assert!((c.level - 0.6).abs() < 1e-6, "microphone while listening");
        c.info.phase = Phase::Speaking;
        c.set_level(0.1, 1.0);
        assert_eq!(c.level, 1.0, "output while speaking, capped");
        assert!((0..BARS).all(|i| (0.5..=1.0).contains(&c.bar(i))));
    }
}
