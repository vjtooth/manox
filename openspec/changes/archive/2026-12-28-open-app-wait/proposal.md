# Proposal: open_app waits for its window

## Why

Manox opens folders and apps twice. `open_app` answers "started; call windows" without waiting for the window or naming it. In the log the worker asked for the windows 10 ms later, did not see the new one yet and started the app again. Notepad opened twice in the same way.

## What Changes

- `open_app` remembers the windows before the start, then waits up to 3 s for a new or changed one and answers with its number and title.
- If none appears, it answers with the list of open windows and tells the worker not to start again but to check `windows`.
- It also recognises an app that was already open and came to the front, and a tab in an existing window of Explorer or the browser. It does not stop at a splash screen that closes at once.
- Other calls to the hands are answered during the wait, and a cancelled job ends it.
- One sentence is added to the worker rules: do not open the same thing again.

Not in this change: paths to folders in `open_app` (design decision 7), a block on repeated starts (the user may want two Notepads), and any change to what may be started or what asks the user.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-hands`: new requirements for the answer of a start and for calls during the wait.
- `claude-worker`: the worker instructions gain one rule. Codex gets the same instructions.

## Impact

- Code: `src/hands.rs` (start, wait, reading of requests), `src/platform/windows/hands.rs` (two more facts about a window), the rules text in `src/workers/`. No new dependency, no UI change.
- Docs: `docs/ARCHITECTURE.md` (hands), `docs/LOG.md`.
- Other branches: the code starts from `main` after `vjtooth/m3-codex` is merged, because that branch moves the start of apps into the core and the rules into `workers/mod.rs`. `vjtooth/folder-info` is not touched: it names the repeated opening as separate work and relies on `open_app` refusing paths, which stays so.
