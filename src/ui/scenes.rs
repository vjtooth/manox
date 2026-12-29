//! Named UI states with fixed sample data, for the headless check (feature `ui-check`). A scene
//! never touches the keychain, settings, audio devices or the network.

use std::sync::Arc;

use rune::{App, AppSpec};

use super::PANEL_SIZE;
use super::capsule::{self, Capsule};
use super::panel::{self, Panel, Tab};
use crate::files::{self, Answer, Disk, Entry, Item, List, Sizes};
use crate::i18n;
use crate::jobs::{Job, JobState, Kind, Question, Step};
use crate::search::{Found, Source};
use crate::settings::{self, ListenMode, Settings};
use crate::voice::{GoogleLine, JobLine, Phase, PhaseInfo, Prompt, SearchLine, SettingsView, Turn};

#[allow(clippy::large_enum_variant)] // a few scenes, made once
pub enum Scene {
    Capsule(Capsule),
    Panel(Box<Panel>),
}

/// 2026-01-01 09:00 UTC; the clock shows it in the local time zone.
const AT: u64 = 1_767_258_000_000;

/// Settings and long lists scroll in the real window; scenes show them whole.
const TALL: (f32, f32) = (PANEL_SIZE.0, 1300.0);

fn phase(phase: Phase, reason: Option<&'static str>) -> PhaseInfo {
    PhaseInfo {
        phase,
        reason,
        detail: String::new(),
        hotkey: "Ctrl+Alt+Space".into(),
        job: None,
        search: None,
        files: None,
        google: None,
    }
}

fn with_search(mut info: PhaseInfo) -> PhaseInfo {
    info.search = Some(SearchLine {
        query: i18n::sample::SEARCH.into(),
        seconds: 14,
    });
    info
}

fn with_google(mut info: PhaseInfo) -> PhaseInfo {
    info.google = Some(GoogleLine {
        n: 3,
        first: Some(i18n::sample::SEARCH_GOOGLE[0].into()),
        more: 3,
    });
    info
}

fn found(sources: &[&str]) -> Arc<Found> {
    let source = |(i, title): (usize, &&str)| Source {
        title: (*title).into(),
        url: format!("https://{title}/{i}"),
    };
    Arc::new(Found {
        query: i18n::sample::SEARCH.into(),
        text: i18n::sample::SEARCH_ANSWER.into(),
        partial: false,
        sources: sources.iter().enumerate().map(source).collect(),
        google: i18n::sample::SEARCH_GOOGLE.map(String::from).into(),
    })
}

const SOURCES: [&str; 8] = [
    "idealo.de",
    "geizhals.de",
    "alternate.de",
    "saturn.de",
    "idealo.de",
    "mediamarkt.de",
    "kaufland.de",
    "office-partner.de",
];

fn search_job(n: u32, state: JobState, result: &str) -> Job {
    Job {
        kind: Kind::Search,
        task: i18n::sample::SEARCH.into(),
        steps: vec![Step {
            at: AT,
            text: i18n::STEP_SEARCH.into(),
        }],
        found: (state == JobState::Done).then(|| found(&SOURCES)),
        ..job(n, state, result)
    }
}

fn found_turn(n: u32, sources: &[&str]) -> Turn {
    Turn {
        who: "search",
        text: i18n::sample::SEARCH.into(),
        at: AT,
        found: Some((n, found(sources))),
        files: None,
    }
}

fn with_files(mut info: PhaseInfo) -> PhaseInfo {
    info.files = Some(SearchLine {
        query: i18n::known_folder("downloads").unwrap().into(),
        seconds: 9,
    });
    info
}

/// The answer to `what` about the downloads.
fn files_turn(what: &str, partial: bool, found: files::Found) -> Turn {
    let ask = files::Ask::new(what, "downloads").unwrap();
    let place = matches!(found, files::Found::Sizes(_) | files::Found::List(_));
    let path = if place { i18n::sample::FOLDER } else { "" };
    Turn {
        who: "files",
        text: ask.title(),
        at: AT,
        found: None,
        files: Some((
            4,
            Arc::new(Answer {
                ask,
                path: path.into(),
                place: "downloads".into(),
                home: None,
                partial,
                found,
            }),
        )),
    }
}

/// Folders first, every one half as large as the one before.
fn sizes(part: bool) -> Sizes {
    let entry = |(i, name): (usize, &&str)| Entry {
        name: (*name).into(),
        dir: i < 3,
        size: 48_000_000_000 >> i,
        part: part && i < 3,
        ..Default::default()
    };
    let names = i18n::sample::FILES;
    Sizes {
        total: 93_000_000_000,
        free: Some(210_000_000_000),
        files: 1240,
        folders: 87,
        entries: names.iter().enumerate().map(entry).collect(),
        more: 340,
        largest: names.iter().enumerate().skip(3).map(entry).collect(),
        ..Default::default()
    }
}

fn files_job(n: u32, state: JobState, result: &str) -> Job {
    Job {
        kind: Kind::Files,
        task: i18n::known_folder("downloads").unwrap().into(),
        steps: vec![Step {
            at: AT,
            text: i18n::STEP_SIZES.into(),
        }],
        ..job(n, state, result)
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
        kind: Kind::Task,
        found: None,
        files: None,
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
            worker_consents: vec![settings::CLAUDE.into()],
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
            found: None,
            files: None,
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
    let mut speaking_google = Capsule {
        info: with_google(speaking.info.clone()),
        level: 0.8,
        ticks: 3,
        ..Default::default()
    };
    speaking_google.set_caption(i18n::sample::ANSWER);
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
        ("capsule-job-speaking", Scene::Capsule(speaking_job)),
        (
            "capsule-job-no-network",
            capsule_scene(with_job(
                phase(Phase::Error, Some("no_network")),
                i18n::STEP_OBSERVE,
                false,
            )),
        ),
        ("capsule-search", capsule_scene(with_search(idle()))),
        (
            "capsule-search-job",
            capsule_scene(with_search(with_job(
                phase(Phase::Listening, None),
                i18n::STEP_TYPE,
                false,
            ))),
        ),
        ("capsule-google", capsule_scene(with_google(idle()))),
        ("capsule-google-speaking", Scene::Capsule(speaking_google)),
        (
            "capsule-google-confirm",
            capsule_scene(with_google(with_job(idle(), "", true))),
        ),
        ("capsule-files", capsule_scene(with_files(idle()))),
        (
            "capsule-files-job",
            capsule_scene(with_files(with_search(with_job(
                phase(Phase::Listening, None),
                i18n::STEP_TYPE,
                false,
            )))),
        ),
        (
            "capsule-files-answer",
            capsule_scene({
                let mut info = idle();
                info.google = Some(GoogleLine {
                    n: 4,
                    first: None,
                    more: 0,
                });
                info
            }),
        ),
        ("panel-empty", panel_scene(|_| {})),
        (
            "panel-files-sizes",
            panel_scene(|p| {
                p.add_turn(files_turn(
                    "sizes",
                    false,
                    files::Found::Sizes(sizes(false)),
                ));
            }),
        ),
        (
            "panel-files-partial",
            panel_scene(|p| {
                let sizes = Sizes {
                    denied: 2,
                    cloud: 4_300_000_000,
                    cloud_folders: 1,
                    ..sizes(true)
                };
                p.add_turn(files_turn("sizes", true, files::Found::Sizes(sizes)));
            }),
        ),
        (
            "panel-files-list",
            panel_scene(|p| {
                let item = |(i, name): (usize, &&str)| Item {
                    name: (*name).into(),
                    dir: i < 3,
                    link: i == 5,
                    size: 48_000_000 >> i,
                    changed: AT - 86_400_000 * i as u64,
                };
                let items: Vec<_> = i18n::sample::FILES.iter().enumerate().map(item).collect();
                let list = List {
                    files: 340,
                    folders: 3,
                    links: 1,
                    hidden: 2,
                    items,
                    newest: Vec::new(),
                };
                p.add_turn(files_turn("list", false, files::Found::List(list)));
                p.add_turn(files_turn(
                    "list",
                    false,
                    files::Found::List(List::default()),
                ));
            }),
        ),
        (
            "panel-files-disks",
            panel_scene(|p| {
                let disk = |name: &str, free| Disk {
                    name: name.into(),
                    free,
                    total: 1_000_000_000_000,
                };
                let disks = vec![disk("C:", 81_000_000_000), disk("D:", 640_000_000_000)];
                p.add_turn(files_turn("disks", false, files::Found::Disks(disks)));
            }),
        ),
        (
            "panel-files-several",
            panel_scene(|p| {
                let places = i18n::sample::SAME_NAME.map(|path| (String::new(), path.into()));
                let found = files::Found::Several(places.into());
                p.add_turn(Turn {
                    text: i18n::sample::NAME.into(),
                    ..files_turn("sizes", false, found)
                });
            }),
        ),
        (
            "panel-files-several-many",
            panel_scene(|p| {
                let name = i18n::sample::NAME;
                let places = (1..=23).map(|i| (String::new(), format!("D:\\{name} {i}")));
                let found = files::Found::Several(places.collect());
                p.add_turn(Turn {
                    text: name.into(),
                    ..files_turn("sizes", false, found)
                });
            }),
        ),
        (
            "panel-search",
            panel_scene(|p| {
                turns(p);
                p.add_turn(found_turn(3, &SOURCES));
            }),
        ),
        (
            "panel-search-no-sources",
            panel_scene(|p| p.add_turn(found_turn(3, &[]))),
        ),
        (
            "panel-search-partial",
            panel_scene(|p| {
                let mut found = Found::clone(&found(&SOURCES));
                found.partial = true;
                p.add_turn(Turn {
                    found: Some((3, Arc::new(found))),
                    ..found_turn(3, &[])
                });
            }),
        ),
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
            "jobs-search",
            jobs_scene([
                job(1, JobState::Running, ""),
                search_job(2, JobState::Cancelled, ""),
                search_job(3, JobState::Done, ""),
                search_job(4, JobState::Running, ""),
                Job {
                    kind: Kind::Task,
                    task: i18n::sample::TASK_SHORT.into(),
                    ..search_job(5, JobState::Done, i18n::sample::JOB_RESULT)
                },
            ]),
        ),
        (
            "jobs-files",
            jobs_scene([
                job(1, JobState::Running, ""),
                files_job(2, JobState::Cancelled, ""),
                files_job(
                    3,
                    JobState::Done,
                    &i18n::files_total(&files::size(93_000_000_000), 1240, 87),
                ),
                files_job(4, JobState::Failed, i18n::FILES_NOT_FOUND),
                files_job(5, JobState::Failed, i18n::FILES_NETWORK),
                files_job(6, JobState::Running, ""),
            ]),
        ),
        (
            "jobs-search-errors",
            jobs_scene(
                [
                    i18n::error_text("no_key"),
                    i18n::SEARCH_KEY_REFUSED,
                    i18n::SEARCH_PAID,
                    i18n::SEARCH_QUOTA,
                    i18n::SEARCH_NO_NETWORK,
                    i18n::SEARCH_TIMEOUT,
                    i18n::SEARCH_NOTHING,
                    i18n::SEARCH_FAILED,
                ]
                .into_iter()
                .zip(1..)
                .map(|(reason, n)| search_job(n, JobState::Failed, reason)),
            ),
        ),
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
                    v.settings.worker_consents.clear();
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
    let size = capsule::size(&state.info);
    let spec = AppSpec::new("Manox", size, Capsule::default, capsule::view);
    (App::new(spec).with_state(state), size)
}

fn panel_app(state: Panel) -> (App<Panel>, (f32, f32)) {
    let long = state.jobs.len() > 3
        || state
            .turns
            .iter()
            .any(|t| t.found.is_some() || t.files.is_some());
    let size = if state.tab == Tab::Settings || long {
        TALL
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

    fn press<S>(rt: &mut Runtime<S>, wanted: impl Fn(&rune::ElementInfo) -> bool) {
        let elements = rt.elements();
        let [x, y, w, h] = elements.iter().find(|e| wanted(e)).expect("element").rect;
        let (x, y) = (x + w / 2.0, y + h / 2.0);
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0);
    }

    /// Nothing opens before a press, and then the address of the pressed link.
    #[test]
    fn ui_links_of_a_search_open_on_a_press() {
        let query = i18n::sample::SEARCH_GOOGLE[0];
        let google = crate::search::google_url(query);
        let (app, size) = capsule_app(Capsule {
            info: with_google(phase(Phase::Idle, None)),
            ..Default::default()
        });
        let mut rt = app.headless_runtime(size, Env::new(true, 1.0));
        rt.frame(1.0);
        assert!(rt.take_url_requests().is_empty());
        press(&mut rt, |e| e.key.as_deref() == Some("google-query"));
        assert_eq!(rt.take_url_requests(), [google.as_str()]);

        let mut turn = found_turn(1, &["shop.example", "file.example"]);
        let mut found = Found::clone(&turn.found.as_ref().unwrap().1);
        found.sources[1].url = "file:///C:/x".into();
        turn.found = Some((1, Arc::new(found)));
        let mut panel = Panel::default();
        panel.add_turn(turn);
        let (app, size) = panel_app(panel);
        let mut rt = app.headless_runtime(size, Env::new(true, 1.0));
        rt.frame(1.0);
        assert!(rt.take_url_requests().is_empty());
        for (label, expected) in [
            ("file.example", None),
            ("shop.example", Some("https://shop.example/0")),
            (query, Some(google.as_str())),
        ] {
            press(&mut rt, |e| {
                e.role == "link" && e.text.as_deref() == Some(label)
            });
            assert_eq!(rt.take_url_requests(), expected.as_slice(), "{label}");
        }
    }

    #[test]
    fn ui_list_of_same_names_has_an_end() {
        let (_, scene) = scenes()
            .into_iter()
            .find(|(name, _)| *name == "panel-files-several-many")
            .unwrap();
        let Scene::Panel(panel) = scene else { panic!() };
        let (_, tree) = check(panel_app(*panel), true);
        assert_eq!(tree.matches("D:").count(), files::SEVERAL);
        assert!(tree.contains(&i18n::search_more(3)));
    }

    /// From the capsule the panel shows the beginning of the answer, wherever it was.
    #[test]
    fn ui_panel_scrolls_to_an_answer() {
        let mut panel = Panel::default();
        for _ in 0..5 {
            turns(&mut panel);
        }
        panel.add_turn(found_turn(7, &SOURCES));
        for _ in 0..5 {
            turns(&mut panel);
        }
        let spec = AppSpec::new("Manox", PANEL_SIZE, Panel::default, panel::view);
        let app = App::new(spec).with_state(panel);
        let mut rt = app.headless_runtime(PANEL_SIZE, Env::new(true, 1.0));
        rt.frame(1.0);
        rt.update(|s, tx| s.show_found(7, tx));
        for _ in 0..60 {
            rt.frame(1.0 / 30.0);
        }
        let elements = rt.elements();
        let head = elements
            .iter()
            .find(|e| e.key.as_deref() == Some("found-7"));
        let y = head.expect("the answer").rect[1];
        assert!((100.0..PANEL_SIZE.1).contains(&y), "{y}");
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
                _: crate::workers::Sites,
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
        let search = Box::new(|_| Box::pin(std::future::pending()) as _);
        let lookup = Box::new(|_| Box::pin(std::future::pending()) as _);
        let rt = tokio.handle().clone();
        let jobs = Jobs::new(rt, Box::new(Asks), search, lookup, limit, sink);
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
            press(&mut rt, |e| e.key.as_deref() == Some(key));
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
