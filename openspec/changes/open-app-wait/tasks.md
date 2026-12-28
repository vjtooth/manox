# Tasks: open_app waits for its window

One pull request from `main`, after `vjtooth/m3-codex` is merged and the coordinator has given the start. Tests use a made-up desktop: no display, no real windows.

## 1. Hands

- [x] 1.1 `Window` gets `front` and `browser`, filled in on Windows. Verify with `cargo test hands_`.
- [x] 1.2 The comparison (decisions 1–4) as a function of the windows before, the windows now and the target. Verify with `cargo test hands_`: new window; existing one in front; restored one; new title in Explorer and in a browser; new title of another app ignored; splash screen closed and replaced; hidden app never named; nothing found.
- [x] 1.3 The wait in `serve` with the reading thread and the queue (decisions 5 and 6), and the new answers of `open_app`. Verify with `cargo test hands_`: `windows` is answered during the wait; a second `open_app` starts after the answer to the first; the end of input ends the wait; `Failed`, `Late`, `No` and `Lost` answer as before and without a wait; without a window list the answer comes at once.

## 2. Worker rules

- [x] 2.1 One sentence in the common rules: "Never open the same thing again if its window is not there yet: call windows." Adapt the sentence on `open_app` and its tool description to the new answer. Verify that the tests of the Claude Code and Codex commands pass.

## 3. Check and docs

- [ ] 3.1 `cargo fmt --check`, clippy and `cargo test` once at the end, and CI for Windows and macOS.
- [ ] 3.2 With the owner's consent, one live run each: Notepad, Explorer, a page in a browser that is already open, and an app with a splash screen. Verify in the log that each was started once, and that a cancel during the wait leaves no process of the job. If it is not run, write "not verified" in LOG and leave this task open.
- [x] 3.3 `docs/ARCHITECTURE.md` (hands and worker rules) and `docs/LOG.md`.
