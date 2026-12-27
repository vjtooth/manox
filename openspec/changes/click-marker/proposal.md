# Proposal: click marker

## Why

The hands of Manox press and type without the pointer, so on the screen things change with no visible cause. The owner wants to see what Manox does and where. This is the next feature after `job-history`: that change says what happens and why, this one shows the place.

## What Changes

- Just before each action on a control (press, typing, key, scroll) Manox draws an orange frame around it. The frame stays for one second and fades in a quarter of a second.
- Typing adds a text cursor at the left edge of the frame, scrolling an arrow with the direction. Neither shows what was typed.
- The frame lies directly above the window it belongs to. Where another window covers the control, it covers the frame too.
- The frame takes no clicks and no focus, is not in the pictures for the model, and the action does not wait for it.
- It disappears at once when the job ends early, and with animations off in Windows it does not fade.

Not in this change:

- New actions. The hands have no double click, right click or drag today; `design.md` fixes how each would look when it comes.
- A pointer that flies to the target, a mark during a question, a mark for reading a window or opening an app, sound, a setting.
- macOS. The hands do not work there before M4; the plan is in the design.

## Capabilities

### New Capabilities

- `click-marker`: what the user sees on the screen at the place where Manox acts.

### Modified Capabilities

None. `m2-hands` (not archived) requires work without pointer and focus, and stays valid word for word.

## Impact

- Code: new `src/platform/windows/mark.rs`; calls to it in `src/platform/windows/hands.rs`. `src/hands.rs`, with the rules on when Manox asks, `src/jobs.rs`, `src/workers/` and `src/ui/` stay as they are.
- `job-history` lists such a mark under "not in this change". The two share no code and can be built in either order.
- Order: after pull requests 10 and 11. Pull request 11 also changes `platform/windows/hands.rs`.
- No new dependency, process, setting, permission or network traffic.
- Size: one small to medium pull request. Mockups: `mockup/`.
