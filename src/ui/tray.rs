//! The tray icon: the Manox mark, whose colour and movement follow the voice and the job.
//! `scripts/icons.py` draws the images.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rune::{Tray, TrayIcon};

use crate::platform;
use crate::voice::{Phase, PhaseInfo};

/// An image and how long it stays, in milliseconds.
type Frame = (&'static [u8], u64);

macro_rules! frame {
    ($name:literal, $ms:literal) => {
        (
            include_bytes!(concat!("../../icons/tray/", $name, ".png")) as &[u8],
            $ms,
        )
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Face {
    Idle,
    Listen,
    Speak,
    Work,
    Confirm,
    Error,
}

impl Face {
    /// What the user must know first wins: an error, then an open question.
    pub fn of(info: &PhaseInfo) -> Self {
        match (info.phase, &info.job) {
            (Phase::Error, _) => Self::Error,
            (_, Some(job)) if job.confirm.is_some() => Self::Confirm,
            (Phase::Listening, _) => Self::Listen,
            (Phase::Speaking, _) => Self::Speak,
            (Phase::Idle, Some(_)) => Self::Work,
            (Phase::Idle, None) => Self::Idle,
        }
    }

    /// The first frame is also the still image. One frame: no movement.
    fn frames(self) -> &'static [Frame] {
        match self {
            Self::Idle => &[frame!("idle", 0)],
            Self::Listen => &[frame!("listen-0", 2400), frame!("listen-1", 150)],
            Self::Speak => &[
                frame!("speak-0", 180),
                frame!("speak-1", 180),
                frame!("speak-2", 180),
                frame!("speak-1", 180),
            ],
            Self::Work => &[
                frame!("work-0", 250),
                frame!("work-1", 250),
                frame!("work-2", 250),
                frame!("work-3", 250),
            ],
            Self::Confirm => &[frame!("confirm-0", 500), frame!("confirm-1", 500)],
            Self::Error => &[frame!("error", 0)],
        }
    }
}

pub fn icon(face: Face) -> TrayIcon {
    decode(face.frames()[0].0)
}

fn decode(png: &[u8]) -> TrayIcon {
    TrayIcon::from_png(png).expect("tray icon")
}

/// Shows the face and moves it. A thread runs only while a moving face is shown.
pub struct Animator {
    tray: Arc<Mutex<Option<Tray>>>,
    face: Face,
    /// Counts the changes of the face; a thread of an older one ends.
    current: Arc<AtomicU32>,
}

impl Animator {
    pub fn new(tray: Arc<Mutex<Option<Tray>>>) -> Self {
        Self {
            tray,
            face: Face::Idle,
            current: Arc::default(),
        }
    }

    pub fn show(&mut self, face: Face) {
        if self.face == face {
            return;
        }
        self.face = face;
        let mine = {
            // Under the lock, so a frame of the old face cannot follow.
            let tray = self.tray.lock().unwrap();
            if let Some(tray) = &*tray {
                let _ = tray.set_icon(icon(face));
            }
            self.current.fetch_add(1, Ordering::Relaxed) + 1
        };
        let frames = face.frames();
        if frames.len() < 2 || !platform::animations_enabled() {
            return;
        }
        let (tray, current) = (self.tray.clone(), self.current.clone());
        // Without the thread the icon stands still, which is fine.
        let _ = std::thread::Builder::new()
            .name("tray-icon".into())
            .spawn(move || {
                let icons: Vec<_> = frames.iter().map(|(png, ms)| (decode(png), *ms)).collect();
                for i in 0.. {
                    let (icon, ms) = &icons[i % icons.len()];
                    {
                        let tray = tray.lock().unwrap();
                        if current.load(Ordering::Relaxed) != mine {
                            return;
                        }
                        if let Some(tray) = &*tray {
                            let _ = tray.set_icon(icon.clone());
                        }
                    }
                    std::thread::sleep(Duration::from_millis(*ms));
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voice::JobLine;

    #[test]
    fn tray_face_follows_phase_and_job() {
        let face = |phase, waiting: Option<bool>| {
            Face::of(&PhaseInfo {
                phase,
                reason: None,
                detail: String::new(),
                hotkey: String::new(),
                job: waiting.map(|waiting| JobLine {
                    n: 1,
                    step: String::new(),
                    confirm: waiting.then(|| crate::jobs::Question {
                        id: 1,
                        text: String::new(),
                    }),
                }),
                search: None,
                files: None,
                google: None,
            })
        };
        assert_eq!(face(Phase::Idle, None), Face::Idle);
        assert_eq!(face(Phase::Idle, Some(false)), Face::Work);
        assert_eq!(face(Phase::Listening, Some(false)), Face::Listen);
        assert_eq!(face(Phase::Speaking, None), Face::Speak);
        assert_eq!(face(Phase::Speaking, Some(true)), Face::Confirm);
        assert_eq!(face(Phase::Error, Some(true)), Face::Error);
    }

    #[test]
    fn tray_images_decode_and_move() {
        use Face::*;
        for face in [Idle, Listen, Speak, Work, Confirm, Error] {
            let frames = face.frames();
            for (png, ms) in frames {
                decode(png);
                // A zero here would be a busy loop.
                assert!(frames.len() == 1 || *ms >= 100, "{face:?}");
            }
        }
    }
}
