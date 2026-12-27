//! Named UI states with fixed sample data, for the headless check (feature `ui-check`). A scene
//! never touches the keychain, settings, audio devices or the network.

use rune::{App, AppSpec};

use super::PANEL_SIZE;
use super::capsule::{self, Capsule};
use super::panel::{self, Panel, Tab};
use crate::i18n;
use crate::jobs::{Job, JobState, Question, Step};
use crate::settings::{ListenMode, Settings};
use crate::voice::{JobLine, Phase, PhaseInfo, Prompt, SettingsView, Turn};

#[allow(clippy::large_enum_variant)] // a few scenes, made once
pub enum Scene {
    Capsule(Capsule),
    Panel(Box<Panel>),
}

/// 2026-01-01 09:00 UTC; the clock shows it in the local time zone.
const AT: u64 = 1_767_258_000_000;

/// The Settings tab scrolls in the real window; scenes show it whole.
const SETTINGS_SIZE: (f32, f32) = (PANEL_SIZE.0, 1000.0);

fn phase(phase: Phase, reason: Option<&'static str>) -> PhaseInfo {
    PhaseInfo {
        phase,
        reason,
        detail: String::new(),
        hotkey: "Ctrl+Alt+Space".into(),
        job: None,
    }
}

fn asked(text: &str) -> Question {
    Question {
        id: 1,
        text: text.into(),
    }
}

fn with_job(mut info: PhaseInfo, step: &str, asks: bool) -> PhaseInfo {
    info.job = Some(JobLine {
        n: 2,
        step: step.into(),
        confirm: asks.then(|| asked(i18n::sample::ASK)),
    });
    info
}

/// A job that started 12 s before the time the panel shows.
fn job(n: u32, state: JobState, result: &str) -> Job {
    let step = |s: u64, text: &str| Step {
        at: AT + s * 1000,
        text: text.into(),
    };
    Job {
        n,
        task: i18n::sample::TASK.into(),
        state,
        confirm: None,
        steps: vec![
            step(2, i18n::STEP_OBSERVE),
            step(4, i18n::sample::LONG_STEP),
            step(9, i18n::STEP_TYPE),
        ],
        result: result.into(),
        created_at: AT,
        ended_at: (!state.active()).then_some(AT + 12_000),
    }
}

fn jobs_scene(jobs: impl IntoIterator<Item = Job>) -> Scene {
    panel_scene(|p| {
        p.tab = Tab::Jobs;
        p.now = AT + 12_000;
        for job in jobs {
            p.show_job(job);
        }
        p.open_steps.insert(2);
    })
}

fn capsule_scene(info: PhaseInfo) -> Scene {
    Scene::Capsule(Capsule {
        info,
        level: 0.8,
        ticks: 3,
        ..Default::default()
    })
}

fn panel_scene(change: impl FnOnce(&mut Panel)) -> Scene {
    let mut panel = Panel::default();
    change(&mut panel);
    Scene::Panel(Box::new(panel))
}

fn settings_scene(change: impl FnOnce(&mut SettingsView), more: impl FnOnce(&mut Panel)) -> Scene {
    let mut view = SettingsView {
        settings: Settings {
            voice_consent: true,
            worker_consent: true,
            ..Default::default()
        },
        damaged: false,
        unreadable: false,
        hotkey_taken: false,
    };
    change(&mut view);
    panel_scene(|p| {
        p.tab = Tab::Settings;
        p.show_settings(view);
        p.keys[0].saved = true;
        more(p);
    })
}

fn turns(p: &mut Panel) {
    for (who, text) in [
        ("user", i18n::sample::QUESTION),
        ("talker", i18n::sample::ANSWER),
        ("user", i18n::sample::REQUEST),
    ] {
        p.add_turn(Turn {
            who,
            text: text.into(),
            at: AT,
        });
    }
}

pub fn scenes() -> Vec<(&'static str, Scene)> {
    let mut speaking = Capsule {
        info: phase(Phase::Speaking, None),
        level: 0.8,
        ticks: 3,
        ..Default::default()
    };
    speaking.set_caption(i18n::sample::ANSWER);
    let mut speaking_job = Capsule {
        info: with_job(speaking.info.clone(), i18n::STEP_TYPE, false),
        level: 0.8,
        ticks: 3,
        ..Default::default()
    };
    speaking_job.set_caption(i18n::sample::ANSWER);
    let idle = || phase(Phase::Idle, None);
    vec![
        (
            "capsule-listening",
            capsule_scene(phase(Phase::Listening, None)),
        ),
        (
            "capsule-reduced-motion",
            capsule_scene(phase(Phase::Listening, None)),
        ),
        ("capsule-speaking", Scene::Capsule(speaking)),
        (
            "capsule-no-network",
            capsule_scene(phase(Phase::Error, Some("no_network"))),
        ),
        (
            "capsule-no-mic",
            capsule_scene(phase(Phase::Error, Some("no_mic"))),
        ),
        (
            "capsule-no-speaker",
            capsule_scene(phase(Phase::Error, Some("no_speaker"))),
        ),
        (
            "capsule-no-key",
            capsule_scene(phase(Phase::Error, Some("no_key"))),
        ),
        (
            "capsule-job-starting",
            capsule_scene(with_job(idle(), "", false)),
        ),
        (
            "capsule-job",
            capsule_scene(with_job(idle(), i18n::sample::LONG_STEP, false)),
        ),
        (
            "capsule-job-reduced-motion",
            capsule_scene(with_job(idle(), i18n::STEP_OBSERVE, false)),
        ),
        (
            "capsule-job-confirm",
            capsule_scene(with_job(idle(), i18n::STEP_CLICK, true)),
        ),
        (
            "capsule-job-confirm-speaking",
            capsule_scene(with_job(phase(Phase::Listening, None), "", true)),
        ),
        (
            "capsule-job-confirm-long",
            capsule_scene({
                let mut info = with_job(idle(), "", true);
                info.job.as_mut().unwrap().confirm = Some(asked(i18n::sample::ASK_LONG));
                info
            }),
        ),
        (
            "capsule-job-confirm-frames",
            capsule_scene({
                let mut info = with_job(idle(), "", true);
                info.job.as_mut().unwrap().confirm = Some(asked(i18n::sample::ASK_FRAMES));
                info
            }),
        ),
        (
            "capsule-job-confirm-site",
            capsule_scene({
                let mut info = with_job(idle(), "", true);
                info.job.as_mut().unwrap().confirm = Some(asked(i18n::sample::ASK_SITE));
                info
            }),
        ),
        ("capsule-job-speaking", Scene::Capsule(speaking_job)),
        (
            "capsule-job-no-network",
            capsule_scene(with_job(
                phase(Phase::Error, Some("no_network")),
                i18n::STEP_OBSERVE,
                false,
            )),
        ),
        ("panel-empty", panel_scene(|_| {})),
        (
            "panel-conversation",
            panel_scene(|p| {
                p.listening = true;
                p.phase = Some(phase(Phase::Listening, None));
                p.latency = Some(840);
                turns(p);
            }),
        ),
        (
            "panel-consent",
            panel_scene(|p| p.consent = vec![Prompt::Consent]),
        ),
        (
            "panel-worker-consent",
            panel_scene(|p| p.consent = vec![Prompt::WorkerConsent]),
        ),
        ("jobs-empty", jobs_scene([])),
        (
            "jobs-queued",
            jobs_scene([Job {
                steps: Vec::new(),
                ..job(1, JobState::Queued, "")
            }]),
        ),
        (
            "jobs-running",
            jobs_scene([
                job(1, JobState::Cancelled, ""),
                job(2, JobState::Running, ""),
            ]),
        ),
        (
            "jobs-confirm",
            jobs_scene([Job {
                confirm: Some(asked(i18n::sample::ASK)),
                ..job(1, JobState::Running, "")
            }]),
        ),
        (
            "jobs-ended",
            jobs_scene([
                Job {
                    task: i18n::sample::TASK_SHORT.into(),
                    ..job(1, JobState::Failed, i18n::WORKER_CLAUDE_LOGIN)
                },
                job(2, JobState::Done, i18n::sample::JOB_RESULT),
                job(3, JobState::Cancelled, ""),
            ]),
        ),
        (
            "panel-offline",
            panel_scene(|p| {
                p.listening = true;
                p.phase = Some(PhaseInfo {
                    detail: "Unable to connect to the remote server".into(),
                    ..phase(Phase::Error, Some("no_network"))
                });
                turns(p);
            }),
        ),
        ("settings", settings_scene(|_| {}, |_| {})),
        (
            "settings-always",
            settings_scene(
                |v| {
                    v.settings.listen_mode = ListenMode::Always;
                    v.settings.headphones = true;
                    v.settings.voice = "Puck".into();
                    v.settings.voice_consent = false;
                    v.settings.worker_consent = false;
                },
                |_| {},
            ),
        ),
        (
            "settings-no-key",
            settings_scene(
                |_| {},
                |p| {
                    p.keys[0].saved = false;
                    p.error = Some(i18n::error_text("no_key"));
                },
            ),
        ),
        (
            "settings-keychain-error",
            settings_scene(|_| {}, |p| p.error = Some(i18n::error_text("keychain"))),
        ),
        (
            "settings-damaged",
            settings_scene(|v| v.damaged = true, |_| {}),
        ),
        (
            "settings-unreadable",
            settings_scene(|v| v.unreadable = true, |_| {}),
        ),
        (
            "settings-hotkey-taken",
            settings_scene(|v| v.hotkey_taken = true, |_| {}),
        ),
    ]
}

fn capsule_app(state: Capsule) -> (App<Capsule>, (f32, f32)) {
    let size = capsule::size(capsule::lines(&state.info), capsule::rows(&state.info));
    let spec = AppSpec::new("Manox", size, Capsule::default, capsule::view);
    (App::new(spec).with_state(state), size)
}

fn panel_app(state: Panel) -> (App<Panel>, (f32, f32)) {
    let size = if state.tab == Tab::Settings {
        SETTINGS_SIZE
    } else {
        PANEL_SIZE
    };
    let spec = AppSpec::new("Manox", size, Panel::default, panel::view);
    (App::new(spec).with_state(state), size)
}

/// Handles `--list-scenes` and `--scene NAME [--snap out.png] [--tree out.json] ...`; Rune reads
/// the options after the name. Returns whether the command line asked for one of them.
#[cfg(feature = "ui-check")]
pub fn run(args: &[String]) -> bool {
    if args.iter().any(|a| a == "--list-scenes") {
        for (name, _) in scenes() {
            println!("{name}");
        }
        return true;
    }
    let Some(i) = args.iter().position(|a| a == "--scene") else {
        return false;
    };
    let wanted = args.get(i + 1).map_or("", String::as_str);
    let Some((name, scene)) = scenes().into_iter().find(|(name, _)| *name == wanted) else {
        eprintln!("no scene {wanted:?}; see --list-scenes");
        std::process::exit(2);
    };
    let mut argv: Vec<String> = args[..i].iter().chain(&args[i + 2..]).cloned().collect();
    argv.push("--settle".into());
    if name.ends_with("reduced-motion") {
        argv.extend(["--prefer".into(), "reduce-motion".into()]);
    }
    match scene {
        Scene::Capsule(state) => capsule_app(state).0.args(argv).run(),
        Scene::Panel(state) => panel_app(*state).0.args(argv).run(),
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Cx, El, Env, Runtime, el, row, text};

    /// Missing names, cut-off text and elements outside the window, one line each.
    fn problems<S>(rt: &mut Runtime<S>, (w, h): (f32, f32)) -> Vec<String> {
        for _ in 0..30 {
            rt.frame(1.0 / 60.0);
        }
        let mut found: Vec<String> = rt
            .a11y_audit()
            .iter()
            .map(|i| {
                format!(
                    "{:?} {} {}: {}",
                    i.rule,
                    i.role,
                    i.key.as_deref().unwrap_or("-"),
                    i.detail
                )
            })
            .collect();
        found.extend(rt.overflow_warnings().into_iter().map(|o| o.message));
        for e in rt.elements() {
            let [x, y, ew, eh] = e.rect;
            if x < -1.0 || y < -1.0 || x + ew > w + 1.0 || y + eh > h + 1.0 {
                found.push(format!("outside the window: {} {:?}", e.path, e.rect));
            }
        }
        found
    }

    fn check<S>((app, size): (App<S>, (f32, f32)), dark: bool) -> (Vec<String>, String) {
        let mut rt = app.headless_runtime(size, Env::new(dark, 1.0));
        let found = problems(&mut rt, size);
        (found, format!("{:?}", rt.accessibility_tree()))
    }

    #[test]
    fn ui_scenes_have_names_and_fit() {
        let mut failed = Vec::new();
        for dark in [true, false] {
            for (name, scene) in scenes() {
                let (found, _) = match scene {
                    Scene::Capsule(s) => check(capsule_app(s), dark),
                    Scene::Panel(s) => check(panel_app(*s), dark),
                };
                failed.extend(found.into_iter().map(|p| format!("{name}: {p}")));
            }
        }
        assert!(failed.is_empty(), "{}", failed.join("\n"));
    }

    #[test]
    fn ui_capsule_names() {
        let expected = [
            ("capsule-listening", i18n::CAPSULE_LISTENING.to_string()),
            ("capsule-speaking", i18n::CAPSULE_SPEAKING.into()),
            (
                "capsule-no-network",
                i18n::reason_text(Some("no_network")).into(),
            ),
            (
                "capsule-job-starting",
                format!("Manox, {}", i18n::capsule_job(2, i18n::JOB_STARTING)),
            ),
            (
                "capsule-job-confirm",
                format!("Manox, {}", i18n::capsule_job(2, i18n::JOB_CONFIRM)),
            ),
            (
                "capsule-job-speaking",
                format!(
                    "{}, {}",
                    i18n::CAPSULE_SPEAKING,
                    i18n::capsule_job(2, i18n::STEP_TYPE)
                ),
            ),
        ];
        for (name, scene) in scenes() {
            let Some((_, label)) = expected.iter().find(|(n, _)| *n == name) else {
                continue;
            };
            let Scene::Capsule(state) = scene else {
                panic!("{name} is a capsule scene")
            };
            let (_, tree) = check(capsule_app(state), true);
            assert!(tree.contains(label), "{name}: {tree}");
        }
    }

    /// The buttons of the capsule reach the worker that asked.
    #[test]
    fn ui_capsule_buttons_answer_the_question() {
        use crate::jobs::Jobs;
        use crate::workers::{Outcome, Progress, Worker};
        use std::pin::Pin;
        use std::sync::mpsc::channel;
        use std::time::Duration;
        use tokio::sync::mpsc::UnboundedSender;

        struct Asks;
        impl Worker for Asks {
            fn run(
                &self,
                _: String,
                progress: UnboundedSender<Progress>,
            ) -> Pin<Box<dyn Future<Output = Outcome> + Send>> {
                Box::pin(async move {
                    let (reply, answer) = tokio::sync::oneshot::channel();
                    let question = i18n::sample::ASK.into();
                    let _ = progress.send(Progress::Ask { question, reply });
                    Ok(format!("{:?}", answer.await))
                })
            }
        }
        let tokio = tokio::runtime::Runtime::new().unwrap();
        let (tx, rx) = channel();
        let sink = Box::new(move |j: &Job| tx.send(j.clone()).unwrap());
        let limit = Duration::from_secs(10);
        let jobs = Jobs::new(tokio.handle().clone(), Box::new(Asks), limit, sink);
        for (key, result) in [("deny", "Ok(false)"), ("allow", "Ok(true)")] {
            jobs.delegate("x".into());
            let question = loop {
                if let Some(q) = rx.recv_timeout(limit).unwrap().confirm {
                    break q;
                }
            };
            std::thread::sleep(Duration::from_millis(600)); // a yes right away does not count
            let mut info = with_job(phase(Phase::Idle, None), "", true);
            info.job.as_mut().unwrap().confirm = Some(question);
            let (app, size) = capsule_app(Capsule {
                info,
                jobs: Some((jobs.clone(), tokio.handle().clone())),
                ..Default::default()
            });
            let mut rt = app.headless_runtime(size, Env::new(true, 1.0));
            rt.frame(1.0);
            let elements = rt.elements();
            let button = elements.iter().find(|e| e.key.as_deref() == Some(key));
            let [x, y, w, h] = button.expect(key).rect;
            let (x, y) = (x + w / 2.0, y + h / 2.0);
            rt.pointer_move(x, y);
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(1.0);
            let done =
                std::iter::from_fn(|| rx.recv_timeout(limit).ok()).find(|j| !j.state.active());
            assert_eq!(done.unwrap().result, result, "{key}");
        }
    }

    #[test]
    fn ui_only_an_active_job_can_be_cancelled() {
        for (name, scene) in scenes() {
            let Some(active) = [("jobs-running", true), ("jobs-ended", false)]
                .iter()
                .find_map(|(n, active)| (*n == name).then_some(*active))
            else {
                continue;
            };
            let Scene::Panel(state) = scene else {
                panic!("{name} is a panel scene")
            };
            let (_, tree) = check(panel_app(*state), true);
            assert_eq!(tree.contains(&i18n::job_cancel_of(2)), active, "{name}");
            assert!(!tree.contains(&i18n::job_cancel_of(1)), "{name}");
            // The log of job 2 is open, the one of job 1 is not.
            assert_eq!(tree.matches(i18n::sample::LONG_STEP).count(), 1, "{name}");
        }
    }

    #[test]
    fn ui_typed_key_is_not_in_the_tree() {
        let mut p = Panel {
            tab: Tab::Settings,
            ..Default::default()
        };
        p.keys[0].input.replace_str("dummy-secret");
        p.model.replace_text("plain-text");
        let (_, tree) = check(panel_app(p), true);
        // A plain field does show its text, so the tree would show a leak.
        assert!(tree.contains(i18n::GEMINI_KEY) && tree.contains("plain-text"));
        assert!(!tree.contains("dummy-secret"));
    }

    /// The check itself must notice a missing name and text that does not fit.
    #[test]
    fn ui_check_finds_bad_views() {
        fn unnamed(_: &(), _: &mut Cx<()>) -> El {
            row().child(
                el().key("icon")
                    .role("button")
                    .focusable(true)
                    .size(32.0, 32.0),
            )
        }
        fn long(_: &(), _: &mut Cx<()>) -> El {
            row()
                .w_full()
                .child(text("a line that is too long ".repeat(5)).key("line"))
        }
        let size = (200.0, 60.0);
        let run = |view| {
            check(
                (App::new(AppSpec::new("bad", size, || (), view)), size),
                true,
            )
            .0
        };
        assert!(run(unnamed).iter().any(|p| p.contains("icon")));
        assert!(run(long).iter().any(|p| p.contains("line")));
    }
}
