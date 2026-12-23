# Manox — roadmap

> v1 ships in six milestones, from an empty Tauri app to a cross-platform voice + hands assistant.

| # | Milestone | Done when |
|---|---|---|
| M0 | Skeleton | The Tauri 2 app starts with a tray and a capsule, stores keys in the keychain, and `manox --diagnose` reports mic, keys and DeskDive |
| M1 | Voice | A Gemini Live talk loop in Rust works with mic, speaker and push-to-talk, and the transcript appears in the panel |
| M2 | Hands | The orchestrator and the warm Claude Code worker run `delegate_task` / `cancel_task` / `task_status`, with progress in the capsule |
| M3 | Choice | The Codex adapter, the helium loop and the worker picker work |
| M4 | macOS | The macOS build runs with mic and accessibility permissions and DeskDive on macOS |
| M5 | Polish | Fast path `open_app`, themes, and installers for both platforms are done |

Each milestone is an OpenSpec change in `openspec/changes/` (`m0-skeleton`, `m1-voice`, `m2-hands`, `m3-worker-choice`, `m4-macos`, `m5-polish`). Apply and archive them in this order.

## Open questions

- Does Codex have a long-lived streaming mode comparable to Claude Code `stream-json`?
- Should the talker voice every progress line or only milestones (current choice: milestones, see DESIGN §4)?
- Should Manox bundle DeskDive, or require the user to install it?
- Idle RAM (PRD §6, < 120 MB): M0 measured 366.5 MB working set / 147.1 MB private for the capsule alone on WebView2 (LOG 2026-12-20). How to reach the target, or whether to restate it, is decided in M5.
- M4 note: the transparent capsule on macOS needs `app.macOSPrivateApi: true` in `tauri.conf.json` plus the `macos-private-api` feature of the `tauri` crate. M0 sets neither, so on macOS the capsule is not transparent yet.
- M1 follow-ups, open after archiving `m1-voice`. Both need a person: listen once to talker playback for clicks (task 2.2), and unplug a USB or Bluetooth headset while listening to check that audio moves to the new default device within 2 s (task 2.4).
- Proposed, waiting for the owner's approval: OpenSpec change `ui-rune` replaces the WebView UI with Rune after M1 and before M2, behind a stop/go gate. It would also settle the idle RAM question above.
