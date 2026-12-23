//! Named UI states with fixed sample data, for the headless check (feature `ui-check`). A scene
//! never touches the keychain, settings, audio devices or the network.

use rune::{App, AppSpec};

use super::PANEL_SIZE;
use super::capsule::{self, Capsule};
use super::panel::{self, Panel, Tab};
use crate::i18n;
use crate::settings::{ListenMode, Settings};
use crate::voice::{Phase, PhaseInfo, SettingsView, Turn};

pub enum Scene {
    Capsule(Capsule),
    Panel(Box<Panel>),
}

/// The Settings tab scrolls in the real window; scenes show it whole.
const SETTINGS_SIZE: (f32, f32) = (PANEL_SIZE.0, 1000.0);

fn phase(phase: Phase, reason: Option<&'static str>) -> PhaseInfo {
    PhaseInfo {
        phase,
        reason,
        detail: String::new(),
        hotkey: "Ctrl+Alt+Space".into(),
    }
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
    // 2026-01-01 09:00 UTC; the clock shows it in the local time zone.
    let at = 1_767_258_000_000;
    for (who, text) in [
        ("user", i18n::sample::QUESTION),
        ("talker", i18n::sample::ANSWER),
        ("user", i18n::sample::REQUEST),
    ] {
        p.add_turn(Turn {
            who,
            text: text.into(),
            at,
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
    vec![
        ("capsule-idle", capsule_scene(phase(Phase::Idle, None))),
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
        ("panel-consent", panel_scene(|p| p.consent = true)),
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
    let size = if state.info.phase == Phase::Idle {
        capsule::IDLE
    } else {
        capsule::EXPANDED
    };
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
    if name == "capsule-reduced-motion" {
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
            ("capsule-idle", i18n::CAPSULE_IDLE),
            ("capsule-listening", i18n::CAPSULE_LISTENING),
            ("capsule-speaking", i18n::CAPSULE_SPEAKING),
            ("capsule-no-network", i18n::reason_text(Some("no_network"))),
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
