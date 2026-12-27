# Tasks: click marker

Start after pull requests 10 and 11 are merged. Tests that open windows open only their own, without activating them.

## 1. The frame

- [ ] 1.1 In `platform/windows/mark.rs` create the click-through window on its own thread and place it directly above a given window. Verify with a test on two overlapping test windows, one topmost case included: the order is target, frame, covering window (`GetWindow`), the foreground window is unchanged, and `WindowFromPoint` on the frame finds the target. If the order cannot be kept, use the fallback from the risks and update the design.
- [ ] 1.2 Add the drawing function for the three kinds at a given size and scale. Verify with unit tests at 100, 150 and 200 %: the inside is transparent, the line has the right width, controls of 1 px and of 3840×2160 work.
- [ ] 1.3 Add the time: 1 s, fade of 0.25 s or none with reduced animation, replacement, hiding at once. Verify with a unit test of the state by time, and that the thread uses no CPU time when no frame is shown.

## 2. The actions

- [ ] 2.1 In `platform/windows/hands.rs` show the frame before press, write, key and scroll, place it again at the end of `quietly`, and hide it on an error. Verify with tests on an own test window: the frame surrounds the control to within 2 px; a refused password field, a control out of view and a failed action leave none; `windows` does not list it; the picture of the window is the same with and without it; the content of a text gives no difference.
- [ ] 2.2 Check the place by hand, with the owner's consent and at a time that suits them: 100, 125, 150 and 200 %, two monitors with different scales, one of them left of the main one, a maximized window, Edge, Notepad and an old program without DPI awareness. Record the results in LOG. If there is no second monitor, say so in LOG and leave this task open.
- [ ] 2.3 Measure 100 presses on an own test window with and without the frame, release build. Verify the limits of the spec (10 ms median, 30 ms at 95 %) and record both numbers, the CPU time and the memory of the hands in LOG.

## 3. Whole path and docs

- [ ] 3.1 With the owner's consent run one real job: a press, a text, a scroll, a question, and a cancel while a frame is visible. Verify that the frame is gone with the job, that typing in another window is not disturbed, and that it looks like `mockup/`. Repeat one action with animations turned off in Windows.
- [ ] 3.2 Update DESIGN (new surface, reduced motion), ARCHITECTURE (`mark.rs`, why it is not in `src/ui/`), the M4 plan (decision 10) and LOG. Verify that `openspec validate --all --strict` passes.
