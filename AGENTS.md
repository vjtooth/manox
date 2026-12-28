# AGENTS.md — Manox

Manox is a Windows and macOS desktop app. Gemini Live is the voice that talks with the user, and a worker agent (Claude Code) operates the desktop through Manox's own MCP server (`src/hands.rs`). This file is the operating manual for every coding agent (Claude Code, Codex, others) working in this repository.

## Read first

| Doc | What it holds |
|---|---|
| [docs/PRD.md](docs/PRD.md) | Problem, user, goals, non-goals, success metrics |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | Stack, components, talker, orchestrator, workers |
| [docs/DESIGN.md](docs/DESIGN.md) | Capsule, panel, tray, voice UX |
| [docs/ROADMAP.md](docs/ROADMAP.md) | Milestones M0–M5, open questions |
| [docs/LOG.md](docs/LOG.md) | Dated change log |

## Rules

- Stack: one Rust binary with a [Rune](https://github.com/anomalyco/rune) UI. All logic lives in the core (`src/`). The UI (`src/ui/`) only displays state and sends user intents. Do not put voice, worker or job logic there, and keep Rune types out of the other modules. The core reaches the UI through the `UiSink` trait.
- The UI thread never waits for the core: UI handlers start work on the runtime and get the result through `AppHandle::update`. The voice actor may wait for the UI thread.
- Rune is pinned to one commit in `Cargo.toml`. An update is its own pull request that shows the old and new scene images.
- Cross-platform: every feature needs a plan for both Windows and macOS. Put platform-specific code behind `#[cfg(target_os = ...)]` in `src/platform/`.
- Secrets live in the OS keychain (`keyring`). Never write them to config files, logs, argv or the UI.
- Light footprint is a requirement (PRD §6). Do not add a heavy dependency, another UI library or a background polling loop without measuring the cost.
- Run one worker job at a time. Cancelling a job kills the whole process tree.
- The hands work in the background: no pointer, no focus. `hands.rs`, not the model, decides which actions ask the user: only those that are hard to undo (buy, send, delete, access, install). Ordinary ones do not ask. Only a press on a Manox button is a yes.
- Do not write application code until the user explicitly says to start.
- Docs after a change: update the affected doc (PRD, ARCHITECTURE, DESIGN or ROADMAP) when behaviour or structure changes. Add a dated entry to `docs/LOG.md` describing what was requested, what shipped and how it was verified, in the same commit or the next one.
- Use English for code, comments and docs. User-facing strings are localised, with Russian first.

## Checking Manox on real windows

Run `python scripts/scenarios/run.py --build <path to a manox-cli.exe>` in the background, `--fake` first (free): it waits until the owner is away and goes on by itself after an interruption.
Once per change to the hands, the worker or the talker, before the owner is asked to try it; if it was not run, say so. Details: ARCHITECTURE §8.

## Checking the UI without a screen

The cargo feature `ui-check` adds headless scenes: every capsule phase and every panel tab, prompt and error with fixed sample data (`src/ui/scenes.rs`). They need no display, microphone, key or network, and they never read the keychain or settings.

```sh
cargo test ui_                                  # names, cut-off text and window bounds in every scene
bash scripts/render-scenes.sh                   # every scene to ui-scenes/<scene>.png and .json
bash scripts/render-scenes.sh settings          # only the named scenes
cargo run --features ui-check -- --list-scenes  # names
```

The loop for a UI change: edit `src/ui/`, render the affected scene, look at the PNG, repeat, then run `cargo test ui_`. Add a scene for every new state. CI renders all scenes and uploads them as the artifact `ui-scenes`. There is no pixel comparison: a person or agent looks at the images. A build without `ui-check`, such as a release, ignores these options and starts the real app with the real settings.
