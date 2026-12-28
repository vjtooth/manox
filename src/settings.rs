//! Non-secret preferences in `settings.json` in the per-user config directory. Never holds keys.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const DEFAULT_MODEL: &str = "gemini-live-1";
/// Claude Code in `worker_consents`.
pub const CLAUDE: &str = "claude";
/// Ctrl+Option+Space on macOS: the plugin maps Alt to Option.
pub const DEFAULT_HOTKEY: &str = "Ctrl+Alt+Space";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ListenMode {
    #[default]
    PushToTalk,
    Always,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub model: String,
    /// Prebuilt voice name; empty means the server default.
    pub voice: String,
    pub hotkey: String,
    pub listen_mode: ListenMode,
    pub headphones: bool,
    /// The user accepted that microphone audio goes to Google.
    pub voice_consent: bool,
    /// The workers whose receiver of window contents the user accepted. Strings, because a file can
    /// name a worker that is gone. The flag `worker_consent` of older versions is not read: Manox asks
    /// once more.
    pub worker_consents: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            model: DEFAULT_MODEL.into(),
            voice: String::new(),
            hotkey: DEFAULT_HOTKEY.into(),
            listen_mode: ListenMode::default(),
            headphones: false,
            voice_consent: false,
            worker_consents: Vec::new(),
        }
    }
}

impl Settings {
    /// The user accepted that window contents go to Anthropic.
    pub fn worker_consent(&self) -> bool {
        self.worker_consents.iter().any(|w| w == CLAUDE)
    }
}

/// `<config dir>/com.manox.app/settings.json`, the same directory as Tauri's `app_config_dir()`.
pub fn default_path() -> Option<PathBuf> {
    #[cfg(windows)]
    let base = std::env::var_os("APPDATA").map(PathBuf::from);
    #[cfg(target_os = "macos")]
    let base =
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"));
    #[cfg(not(any(windows, target_os = "macos")))]
    let base = std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config"));
    base.map(|b| b.join("com.manox.app").join("settings.json"))
}

/// What went wrong while loading `settings.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadIssue {
    None,
    /// Invalid JSON; the file was moved to `settings.json.bak`.
    Damaged,
    /// The file exists but could not be read (permissions, a lock, a directory). Saving must be
    /// refused, or the user's settings would be overwritten with defaults.
    Unreadable,
}

/// Loads settings; missing fields and a missing file give defaults.
pub fn load(path: &Path) -> (Settings, LoadIssue) {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return (Settings::default(), LoadIssue::None);
        }
        Err(_) => return (Settings::default(), LoadIssue::Unreadable),
    };
    match serde_json::from_str(&text) {
        Ok(s) => (s, LoadIssue::None),
        Err(_) => {
            let _ = std::fs::rename(path, path.with_extension("json.bak"));
            (Settings::default(), LoadIssue::Damaged)
        }
    }
}

/// Atomic write: a temp file next to the target, then rename over it.
pub fn save(path: &Path, settings: &Settings) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(settings)?)?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("manox-settings-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn settings_defaults() {
        let s = Settings::default();
        assert_eq!(s.model, "gemini-live-1");
        assert_eq!(s.hotkey, "Ctrl+Alt+Space");
        assert_eq!(s.listen_mode, ListenMode::PushToTalk);
        assert!(s.voice.is_empty() && !s.headphones && !s.voice_consent);
        assert!(s.worker_consents.is_empty());
        // Missing fields fall back to defaults.
        let partial: Settings = serde_json::from_str(r#"{"headphones":true}"#).unwrap();
        assert_eq!(
            partial,
            Settings {
                headphones: true,
                ..Settings::default()
            }
        );
    }

    #[test]
    fn settings_missing_file_is_default() {
        let dir = temp_dir("missing");
        assert_eq!(
            load(&dir.join("settings.json")),
            (Settings::default(), LoadIssue::None)
        );
        assert!(!dir.exists(), "loading never writes");
    }

    #[test]
    fn settings_of_an_older_version_load_without_a_worker_consent() {
        let dir = temp_dir("older");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        let old = r#"{"model":"gemini-live-1","voice":"Puck","hotkey":"Ctrl+Alt+K",
            "listen_mode":"always","headphones":true,"voice_consent":true,"worker_consent":true}"#;
        std::fs::write(&path, old).unwrap();
        let expected = Settings {
            voice: "Puck".into(),
            hotkey: "Ctrl+Alt+K".into(),
            listen_mode: ListenMode::Always,
            headphones: true,
            voice_consent: true,
            ..Settings::default()
        };
        assert!(expected.worker_consents.is_empty());
        assert_eq!(load(&path), (expected, LoadIssue::None));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn settings_of_a_removed_worker_load() {
        let dir = temp_dir("removed-worker");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        for (consents, given) in [(r#"["claude","codex"]"#, true), (r#"["codex"]"#, false)] {
            let old = format!(
                r#"{{"voice":"Puck","hotkey":"Ctrl+Alt+K","worker":"codex",
                "helium_model":"x","worker_consents":{consents}}}"#
            );
            std::fs::write(&path, old).unwrap();
            let (s, issue) = load(&path);
            assert_eq!(issue, LoadIssue::None);
            assert_eq!(
                (s.voice.as_str(), s.hotkey.as_str()),
                ("Puck", "Ctrl+Alt+K")
            );
            assert_eq!(s.worker_consent(), given);
            save(&path, &s).unwrap();
            let text = std::fs::read_to_string(&path).unwrap();
            assert!(!text.contains("\"worker\"") && !text.contains("helium_model"));
        }
        assert!(!path.with_extension("json.bak").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn settings_round_trip() {
        let dir = temp_dir("roundtrip");
        let path = dir.join("settings.json");
        let s = Settings {
            listen_mode: ListenMode::Always,
            voice: "Puck".into(),
            voice_consent: true,
            worker_consents: vec![CLAUDE.into()],
            ..Settings::default()
        };
        save(&path, &s).unwrap();
        assert_eq!(load(&path), (s, LoadIssue::None));
        assert!(!path.with_extension("json.tmp").exists());
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"listen_mode\": \"always\""));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn settings_corrupt_file_moves_to_bak() {
        let dir = temp_dir("corrupt");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        std::fs::write(&path, "{not json").unwrap();
        assert_eq!(load(&path), (Settings::default(), LoadIssue::Damaged));
        assert!(!path.exists());
        assert_eq!(
            std::fs::read_to_string(dir.join("settings.json.bak")).unwrap(),
            "{not json"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn settings_unreadable_file_is_not_replaced() {
        // A directory where the file should be: exists, but cannot be read as a file.
        let dir = temp_dir("unreadable");
        let path = dir.join("settings.json");
        std::fs::create_dir_all(&path).unwrap();
        assert_eq!(load(&path), (Settings::default(), LoadIssue::Unreadable));
        assert!(path.is_dir(), "nothing was moved or replaced");
        assert!(!dir.join("settings.json.bak").exists());
        let _ = std::fs::remove_dir_all(dir);
    }
}
