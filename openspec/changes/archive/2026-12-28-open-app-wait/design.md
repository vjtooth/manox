# Design: open_app waits for its window

## Context

- The hands are one process per job, started by the worker, and answer one request after the other (`hands::serve`). A plain wait there would hold every other call for 3 s. The core, the voice and the UI are not involved.
- With `vjtooth/m3-codex` the core starts the app and answers `Yes`, `No`, `Failed`, `Late` or `Lost`. These answers and their texts stay. The wait begins only after `Yes`.
- `press` and the other actions already compare the windows before and after and list new ones.

## Goals / Non-Goals

**Goals:** the worker knows after one call what has opened, and has no reason to call again.

**Non-Goals:** proving which process owns the window; refusing a repeated start; shortening the start itself, which can still take up to 60 s in the core.

## Decisions

1. **Compare lists, do not follow the process.** Browsers, Explorer and Store apps hand the start to a process that already runs, so the started process often owns no window. `windows()` is read right before the start and then every 100 ms, for 3 s at most. This runs only after a start, so it is no background polling.
2. **What counts.** A new number; an open window that is now in front or no longer minimized; a new title, but only for a window of the started app (its name equals the target without `.exe`, ignoring case) or, for a page, of a browser or an app built on one. Titles of other windows change all the time. `Window` gets two facts for this: `front` (`GetForegroundWindow`) and `browser` (the window class check that `target` already has). The order of the list is not enough for "in front", because windows that are always on top come first.
3. **Splash screens.** The answer comes when windows of the started app are found and have not changed for 500 ms, or after 3 s. Only windows that are still open are named. A splash screen that stays longer is named; the answer says what to do if it closes.
4. **Foreign windows.** A messenger can pop up while the app still starts, so windows of other apps do not end the wait. They are named apart, as "may be unrelated", and not dropped: the window of `calc` belongs to `applicationframehost`. For a page, the known browsers count as the started app (`BROWSERS`), because Slack or Discord have the same window class. An app with another name or an unknown browser therefore takes the full 3 s. Titles are clipped and quoted by `list`, as everywhere.
5. **The wait does not block.** A thread reads stdin and passes the lines through a channel. The main thread keeps the waiting start (request id, windows before, deadline) and takes the next line with a timeout of 100 ms, so the desktop stays on one thread. MCP answers carry the id and may come in another order. A second `open_app` waits in a queue; otherwise its window would count for the first one.
6. **Cancel.** Cancelling kills the process tree and the hands with it. The end of stdin also ends the wait. The app runs outside the tree and stays open.
7. **No folder paths for now.** `open_app` refuses every path on purpose: a check on the disk would already contact the server of a network path and send the user's credentials, and a path could start a program. Accepting existing folders only is possible but not a matter of a few lines. It would have to exclude mapped network drives and links to them, Windows shell folders with a class id in the name, a program with the same name next to the folder, and on macOS app bundles, which are folders. The check runs in the hands, the core and `--launch`. Worth its own change if the owner wants it; the fix here does not depend on it.
8. **macOS.** The hands have no window list there until `m4-macos`, so no wait: the answer comes at once. The logic is in `hands.rs` and works there as soon as `windows` does; `m4-macos` only has to fill in `front` and `browser`.

Rejected: waiting in the core. It does not know which windows the hands may show, and it answers one message at a time.

## Risks / Trade-offs

- A window that the user opens or brings to the front in these 3 s is named too, also one that changed during a question about the address. The answer names app and title, so the worker can tell them apart.
- Apps built on a browser have the same window class. If one of them changes its title while a page opens, it is named among the unrelated ones.
- A press during the wait can ask the user. The answer to the start then comes only after that question.
- The same page opened as a second tab changes nothing visible. The worker then gets the list and the words not to start again.
- A start takes at least 0.5 s longer, and 3 s if no window under its name is found. It saves a call to `windows`.
- A worker can still ignore the rule. The answer repeats it where it matters.
