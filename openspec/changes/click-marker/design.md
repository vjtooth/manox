# Design: click marker

## Context

What exists (main at `7e08df3`):

- The worker's hands are a process of their own, `manox --mcp-hands`, in the process tree of the job. This is also the plan for Codex and helium (`m3-worker-choice`).
- `platform/windows/hands.rs` acts through UI Automation patterns, window messages to one control, and nothing else. There is no pointer, no point on the screen, and no double click, right click or drag. "Clicks by position" is an open question in the ROADMAP.
- `picture` uses `PrintWindow`: it asks one window to draw itself and does not read the screen.
- `windows` leaves out tool windows and everything of Manox.
- `act` sleeps 250 ms after each action and `quietly` 50 ms more, so an action takes at least 300 ms.
- The hands set per-monitor DPI awareness (v2) at the start, so UI Automation gives physical pixels.

Read for comparison, nothing run and no code taken:

- Opensky `aba3708` (MIT): a full-screen click-through window with its own pointer. It glides to the place, and the action waits 220 ms, or 720 ms in slow mode. The pointer goes 0.9 s after the last step. The window is kept out of screen captures, because Opensky takes pictures of the screen.
- Freefall `9c899c0` (MIT), macOS app: a click-through panel per screen, a character that flies to the place, and a ring of 26 points that grows for 0.6 s. Its Windows client has no overlay. `licenses/freefall-MIT.txt` covers the parts that Manox took earlier; this change adds none.

## Goals / Non-Goals

**Goals:** the real place, no delay, no way to disturb the action, little code.

**Non-Goals:** new actions, an overlay framework, a setting, a mark while a question is open.

## Decisions

1. **A frame around the control, not a pointer.** The hands act on a control, not on a point. A pointer would show a click in the middle that never happened. A frame is also easy to find on a wide row or a large field.

   | Action | What is seen |
   |---|---|
   | Press | Frame around the control |
   | Key | The same frame around the control that gets the key |
   | Typing | Frame and a text cursor at its left edge |
   | Scroll | Frame around the scrolling area and an arrow up or down in its middle |
   | Look, picture, open an app | Nothing |

   - Line: 3 px of Manox orange `#ff5a1f` with 1.5 px of white outside, 4 px away from the control, corners of 6 px, all times the scale. The inside stays empty, so the content can be read. Same colours in light and dark: what is below belongs to another app. Orange already means "job running" in the tray.
   - No words on the frame. The capsule names the step, also for screen readers.
   - When the actions exist one day: double click two frames, one inside the other; right click a frame with a filled upper right corner; drag a thin frame at the start, a line, and a full frame with an arrow at the end. Until then nothing of this is built.

2. **The hands draw it, in a plain Win32 window** (`platform/windows/mark.rs`), not Rune in the core.
   - The hands have the place in physical pixels. Nothing has to be sent or converted.
   - The window dies with the process tree. "Gone when the job is stopped" needs no code.
   - It works for each worker without a change to `Progress` or `ask.rs`, which pull requests 10 and 11 rewrite.
   - Alternative: a Rune overlay in the core, as the capsule. It needs a new message, a rule for the end of the job, and conversion to Rune's points. For a place off the main display Rune's own documentation says "exact only where displays share a scale" (`OverlayPlacement::Rect`, pinned commit), and Manox already works around one DPI fault of an idle overlay.
   - This is drawing outside `src/ui/`. It contains no state, no text and no input, and is part of the desktop backend like `picture`. ARCHITECTURE gets a sentence about it.

3. **The window.** Styles `WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW`, `WS_POPUP`, no owner (an owner in another process would couple the input of both). `UpdateLayeredWindow` sets place, size and picture in one step, in physical pixels. A scale message of Windows is ignored, since the size is already right.

4. **Directly above the target window, not always on top.** Manox often works behind the user's window. A frame on top of everything would then point at a button of the wrong program. `SetWindowPos` puts it after the window above the target (`GW_HWNDPREV`), so whatever covers the control covers the frame. Since an app can come to the front on a press, `quietly` places the frame again after the action.
   - Alternative: always on top, and only if the control is visible. It needs a test of visibility and still draws over a window that covers half the control.

5. **Order of an action.** `act` has done all checks and questions by then.
   1. Read the rectangle (`CurrentBoundingRectangle`) and "out of view". For scrolling, of the area found by `scroll_now`.
   2. Cut the frame to the visible bounds of the target window (`DWMWA_EXTENDED_FRAME_BOUNDS`). Empty means no frame.
   3. Give rectangle, kind and target window to the thread of the frame.
   4. Act at once. On an error hide the frame.

   The rectangle must be read before, because a press can close the window. Every error in 1 to 3 is ignored.

6. **One thread with a message loop**, started with the first action. It draws, shows and hides. The hands' main thread only posts to it and never waits. A Windows timer ends the second, and a timer of 16 ms runs only during the fade, which changes one alpha value and draws nothing. Without a frame the thread sleeps in `GetMessage`: no polling.
   - The border is drawn by one function `(size, scale, kind) -> pixels`, with smooth edges from the distance to a rounded rectangle, about 40 lines and no library. Only pixels at the border and in the sign are computed. The bitmap of a full 4K window takes 33 MB for about 1.25 s and is then freed.

7. **Reduced animation** is read per frame with the existing `animations_enabled()`: no fade then.

8. **Pictures need no protection.** `PrintWindow` draws only the target window. The frame is therefore not hidden from captures in general: in a screen recording or a shared screen the user's audience sees it too, which is useful and shows nothing private. If `picture` ever reads the screen, the frame must first get `WDA_EXCLUDEFROMCAPTURE`; the test of the requirement would catch it.

9. **Cost.** On the way of the action there are three to five reads and one posted message; the drawing is on the other thread. Expected are a few milliseconds on top of at least 300 ms, so it should not be noticeable. This is an estimate, nothing was measured; task 2.3 does it. Opensky's glide would add 220 ms or more per action, which is why there is none here.

10. **macOS, with M4.** An `NSPanel` without activation, `ignoresMouseEvents`, ordered above the target window by its window number (`order(.above, relativeTo:)`). Pictures of a single window by ScreenCaptureKit leave other windows out. Open there: AppKit needs the main thread, on which the hands read their input. The `Desktop` trait does not change, so M4 can decide this on its own.

## Risks / Trade-offs

- [`SetWindowPos` next to a window of another process behaves differently with topmost windows or menus] → Task 1.1 tries it first, with test windows only. If it fails: always on top, and no frame if `WindowFromPoint` at the middle of the control finds another window.
- [The page changes right after the press, and the frame stands on something else for a second] → Accepted. The frame says "it was here". Following the control would need polling.
- [The user moves the window within that second] → Accepted, as above.
- [An app reports a wrong rectangle, mostly old programs without DPI awareness] → Cutting to the window limits the damage. Task 2.2 has such a window.
- [A frame flickers when an app comes to the front] → At most 50 ms, until it is placed again.
- [Many actions make the screen restless] → One frame at a time, no movement, only a fade.
- [`manox-cli --selftest worker` also shows frames] → Wanted: it is the easiest way to see them.

## Migration Plan

None. To go back, revert the commit.

## Open Questions

For the owner; the tasks assume the recommended answer:

- Work behind another window: no frame (recommended), or a sign on the edge of the screen? The capsule shows the step in any case.
