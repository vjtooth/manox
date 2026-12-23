//! The capsule: a pill at the bottom centre of the screen that shows the voice phase.

use rune::{AppHandle, Color, Cx, El, TextStyle, Tx, el, row, text};

use super::{Panel, open_panel};
use crate::i18n;
use crate::voice::{Phase, PhaseInfo};

pub const IDLE: (f32, f32) = (96.0, 24.0);
pub const EXPANDED: (f32, f32) = (320.0, 44.0);

/// Only the end of a long answer is shown.
const CAPTION_MAX: usize = 60;
const BARS: usize = 5;

pub struct Capsule {
    pub info: PhaseInfo,
    pub caption: String,
    /// 0 to 1.
    pub level: f32,
    pub ticks: u32,
    /// The panel to open on a click; `None` in scenes.
    pub panel: Option<AppHandle<Panel>>,
}

impl Default for Capsule {
    fn default() -> Self {
        Self {
            info: PhaseInfo {
                phase: Phase::Idle,
                reason: None,
                detail: String::new(),
                hotkey: String::new(),
            },
            caption: String::new(),
            level: 0.0,
            ticks: 0,
            panel: None,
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
        Phase::Idle => (i18n::CAPSULE_IDLE, String::new(), Color::TRANSPARENT),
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
    let root = row()
        .key("capsule")
        .role("status")
        .label(label)
        .w_full()
        .h_full()
        .center_y()
        .gap(10.0)
        .px(16.0)
        .fill(Color::srgb(0x141418).alpha(if phase == Phase::Idle { 0.55 } else { 0.85 }))
        .border(
            1.0,
            if phase == Phase::Error {
                tint
            } else {
                Color::srgb(0xffffff).alpha(0.18)
            },
        );
    if phase == Phase::Idle {
        return root.radius(IDLE.1 / 2.0);
    }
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
    let mut line = text(line)
        .key("line")
        .font(TextStyle::new(14.0, 400.0))
        .color(Color::srgb(0xf2f2f5))
        .a11y_hidden();
    if phase == Phase::Speaking {
        line = line.truncate().elide_head().shrink();
    }
    let root = root
        .radius(EXPANDED.1 / 2.0)
        .child(sign.key("sign").a11y_hidden())
        .child(line);
    if phase != Phase::Error {
        return root;
    }
    // Clicks reach the capsule only in the error phase; the sink turns click-through off then.
    root.on_press(|c: &mut Capsule, _: &mut Tx| {
        if let Some(panel) = &c.panel {
            open_panel(panel, false);
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capsule_caption_keeps_the_end() {
        let mut c = Capsule::default();
        c.set_caption("Коротко");
        assert_eq!(c.caption, "Коротко");
        c.set_caption(&format!("{}конец", "я".repeat(CAPTION_MAX)));
        assert_eq!(c.caption.chars().count(), CAPTION_MAX);
        assert!(c.caption.starts_with("…я") && c.caption.ends_with("конец"));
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
