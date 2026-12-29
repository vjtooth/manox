# Manox — roadmap

> v1 ships in six milestones, from an empty app to a cross-platform voice + hands assistant.

| # | Milestone | Done when |
|---|---|---|
| M0 | Skeleton | The app starts with a tray and a capsule, stores keys in the keychain, and `manox --diagnose` reports mic, keys and the hands |
| M1 | Voice | A Gemini Live talk loop in Rust works with mic, speaker and push-to-talk, and the transcript appears in the panel |
| M2 | Hands | The orchestrator and the Claude Code worker run `delegate_task` / `cancel_task` / `task_status`, with progress in the capsule |
| M3 | One safe worker | The core starts apps and asks about addresses itself, Claude Code is the only worker, and a job log without content shows where a job failed |
| M4 | macOS | The macOS build runs with mic and accessibility permissions, and with the hands on macOS |
| M5 | Polish | Fast path `open_app`, themes, and installers for both platforms are done |

Each milestone is an OpenSpec change in `openspec/changes/` (`m0-skeleton`, `m1-voice`, `m2-hands`, `m3-worker-choice`, `m4-macos`, `m5-polish`). Apply and archive them in this order.

## Open questions

- Postponed 2026-12-28 by the owner: helium as a worker. Its speed and accuracy are not measured, each task costs money, and Claude Code does the job. The plan is in git (`5b8c34e`, `m3-worker-choice`).
- Settled 2026-12-27: Manox has its own hands and does not use DeskDive. The plan of M3 is revised (2026-12-27). The plans of M4 and M5 were written for DeskDive; revise each before it starts.
- Hands, open: keyboard shortcuts and clicks by position (both need the pointer or the focus), apps that offer nothing to UI Automation, and real apps beyond Notepad and Edge.
- Rune (`ui-rune`, between M1 and M2) replaced the Tauri WebView UI and settled the idle RAM question. Open: it changes daily and has no stable release, so the build uses one pinned commit from our fork (`github.com/vjtooth/rune`). It has not run on macOS yet; M4 measures RAM and the capsule over full-screen apps first.
- M1 follow-ups, open after archiving `m1-voice`. Both need a person: listen once to talker playback for clicks (task 2.2), and unplug a USB or Bluetooth headset while listening to check that audio moves to the new default device within 2 s (task 2.4).
- M2 follow-ups, open after archiving `m2-hands`. All but the last need a person at the real app.
  - The rule "ask only before what is hard to undo" (task 8.8). The owner started the build of `aecfd2f` and had PR 12 merged, but gave no separate result. To check: a folder and a document in Explorer open without a question; an installer and a shortcut ask, also through "Open" and with hidden endings; filling a basket does not ask; an order asks at the last button; a mail asks at "Send". The dialogs of Explorer for permissions and BitLocker were never seen live.
  - By voice: a new task replaces the running one, and "что ты делаешь?" names the step (4.2).
  - Moving the mouse during a job does not stop it (5.3). The owner has checked typing.
  - No capsule after start, a held hotkey gets an answer, and a tapped turn ends by itself (5.7).
  - The tray icon in every state, and the CPU use while it moves (5.9).
  - `--diagnose` and `--selftest voice` were not run on the final code. The hands were not tried in Chrome, Firefox or the Microsoft Store.
  - A test of the Claude Code worker with a fake `claude` script that emits a recorded stream (2.2).
- `confirm-gaps` (PR 19), open: at the real app, a checkbox on a checkout page is switched without a question; no order is placed.
- Programs from the desktop shell, a change of its own, not planned in detail yet:
  - The Start menu and the Windows search lack the check that Explorer has. A list of installed apps (`shell:AppsFolder`) can tell those apart. Needed first: a standard Windows, to see how entries tell documents and settings. A replacement of the Start menu can look different.
  - The Run dialog of Windows: its button should ask like Enter in its field.
  - Spotlight on macOS, when M4 plans the hands there.
- `open-app-wait` follow-ups, open after archiving. The owner had PR 14 merged but gave no result for the build of `bf5cd7a`.
  - At the real desktop (task 3.2), with one start each in the log: Notepad closed and already open; Explorer with a new window and with a tab; a page in a browser that is already open; an app with a splash screen; a cancel during the wait.
  - Whether folders and apps still open twice, and how fast Claude Code feels after M3.
  - CI on GitHub, with the macOS build (3.1): it did not start because of the billing of the account.
- Web search (`web-search`, PR 15), open:
  - A release build and the size of the exe (task 2.1).
  - Twelve phrases by voice with the owner (5.1). Also check there that a site named by voice opens without a question, how often other sites ask, and whether links in Chrome, Edge and Firefox tell their address.
  - CI on GitHub, with the macOS build.
  - Google's terms for the search suggestions. Settle them before Manox is given to others.
- Folder information (`folder-info`), open:
  - OneDrive files that are only online (task 1.2): there were none to try. The rules for files and for folders rest on the documentation.
  - Six questions by voice with the owner (4.1).
  - A run on a Mac (M4), and CI on GitHub with the macOS build: the macOS side has never been compiled.
- `ui-rune` follow-ups, open after archiving. Details are in LOG, 2026-12-23.
  - Reconnecting after a network cut takes about 44 s. Gemini refuses the resumption handle twice with `1008 … session is already connected to an existing client` before the client starts a fresh session.
  - One push-to-talk turn of 24 got neither a transcript nor an answer. The cause is unknown.
  - Not tested: a run on macOS (M4), a physical key press, a second monitor, a device change (also M1 task 2.4), a failing tray icon, and a UI thread blocked for more than 2 s while a hotkey is registered.
  - Rendering the scenes in CI sometimes crashes with an access violation, seen only on GitHub's Intel runners. The cause is unknown. `scripts/render-scenes.sh` tries a crashed scene once more and shows a warning.
  - The GitHub Actions in `.github/workflows/` are pinned to tags or branches, not to commit SHAs.
