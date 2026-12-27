# Tasks: M5 — polish

Requires `m4-macos` to be archived. Implement and verify on Windows. Tasks marked **[Mac]** need macOS 14+.

## 1. Fast path

- [ ] 1.1 Implement `fast_path.rs`: the lazy app index (Windows `.lnk` plus the `Get-StartApps` fallback; macOS `.app` dirs), normalise and match (exact, prefix, substring, shortest), rebuild on a miss. Unit test the matching on a fixture list ("Chrome" vs "Chrome Remote Desktop", "блокнот", a miss). Verify that `cargo test fast_path` passes.
- [ ] 1.2 Add the launch through `platform` (ShellExecute, or `open -a`), the `open_app` tool declaration and the immediate `toolResponse`, and the instruction to fall back to `delegate_task` on `not_found`. The fast path does not touch the orchestrator. Verify by voice or TTS:
  - "Открой Блокнот": Notepad is in the foreground;
  - an unknown app becomes a job;
  - Calculator opened during a running job leaves the job running (Jobs tab).
- [ ] 1.3 Measure: 10 runs of "Открой Блокнот", with the stage timestamps logged. Verify that the median from speech end to the window appearing is at most 1 s (`agent-desktop wait` for the Notepad window, plus log times). Record it in LOG.

## 2. Appearance

- [ ] 2.1 Add the themes (system, light, dark), the settings field, and a live apply on the capsule and the panel. Render every scene in both themes. Check the AA contrast of every text and accent pair (a small script or a manual contrast check; record the ratios). Verify with `agent-desktop`: switch the theme in Settings, and screenshot the capsule and the panel in each theme.
- [ ] 2.2 Add the capsule position setting (bottom centre or top centre) with a live move. Verify with `agent-desktop`: after switching, the capsule window bounds are at the top centre of the work area.

## 3. Distribution

- [ ] 3.1 Add the installer scripts (NSIS per user, universal dmg), with the files of `licenses/` in both packages, and the single-source version 1.0.0. Add `manox --version` and the version line in Settings. Verify on Windows:
  - the installer script produces the NSIS `.exe` under 15 MB;
  - `manox --version` prints `1.0.0`;
  - Settings shows it (`agent-desktop`).
- [ ] 3.2 Add the DeskDive-missing notice with the install link in the panel. Verify by temporarily removing `deskdive` from PATH: the notice is visible through `agent-desktop`.
- [ ] 3.3 Run an install test on Windows as a standard (non-admin) user: install, launch from the Start menu, uninstall, reinstall, and the keys are still present. Verify the result and record it in LOG.
- [ ] 3.4 **[Mac]** Build the universal dmg (CI `macos-latest` artifact, or locally). Verify it is under 15 MB, install by drag, and launch on the Mac.

## 4. v1 verification and docs

- [ ] 4.1 Measure all PRD §6 metrics on Windows (and **[Mac]** on macOS):
  - talker first audio;
  - warm Claude first action;
  - `open_app` end to end;
  - idle RAM and CPU;
  - installer size;
  - the simple-task 10-run success rate.

  Verify that each meets its target, or that the deviation is explained in LOG.
- [ ] 4.2 Update README (install, requirements: DeskDive plus a worker CLI or OpenRouter key, the unsigned-build warning), ROADMAP (M0–M5 done, open questions resolved: Codex streaming, progress voicing, DeskDive not bundled), PRD §6 with the measured values, ARCHITECTURE §6 as built, and a LOG entry. Verify that the links and commands in the README work as written.

## Workflow follow-up

- Archive `m5-polish`, then tag `v1.0.0`.
