# Tasks: M4 — macOS

Requires `m3-worker-choice` to be archived. Groups 1 and 3.1 run on Windows (code plus CI). Tasks marked **[Mac]** need macOS 14+ and are verified with `agent-desktop` on macOS (AX) or manually.

## 1. Cross-platform groundwork

- [ ] 1.1 Add `.github/workflows/build.yml` (design decision 6). Verify that both matrix jobs are green on a pushed branch.
- [ ] 1.2 Implement `platform::open_url`, the per-OS hotkey defaults, and the Windows microphone-consent reader with the `Deny` → error mapping. Add the "Нет доступа к микрофону" phase and the panel button. Verify on Windows: turn the microphone privacy switch off, start listening, the capsule shows the error, and the button opens `ms-settings:privacy-microphone` (check with `agent-desktop`).

## 2. macOS platform

- [ ] 2.1 **[Mac]** Run `deskdive doctor --json` and `self-check` on macOS, and decide the permission source (design decision 2). Find out which app TCC attributes DeskDive's capture to when it is spawned through the worker. Record both in ARCHITECTURE.
- [ ] 2.2 Fill in `platform/macos.rs`: process-group kill (verified by the M2 `process_tree` test on CI macOS), `open -a` launch, the microphone status through AVFoundation, `animations_enabled` ("Reduce motion"; until then the menu bar icon stands still), and the DeskDive permission check. Verify that `cargo test` is green on the macOS CI job.
- [ ] 2.3 Add `Info.plist` (`NSMicrophoneUsageDescription` with the Russian text, `LSUIElement`), `ActivationPolicy::Accessory`, and the capsule collection behaviour and level. **[Mac]** Verify: there is no Dock icon, the menu bar icon works, and the capsule is visible over a full-screen app and on another Space.
- [ ] 2.4 Set the per-OS worker details: Claude `Bash(open:*)`, Codex and helium launching through `open`, and the self-test task using TextEdit. **[Mac]** Verify that `manox --selftest worker --worker <each> --json` passes for each worker installed on the Mac.

## 3. Diagnostics and permissions UX

- [ ] 3.1 Add the `mic_permission` check (both OSes) and the `deskdive_accessibility` and `deskdive_screen_recording` checks (macOS). Verify on Windows that `--diagnose --json` includes `mic_permission`, and that the switch off gives exit code 1.
- [ ] 3.2 **[Mac]** Run the permission walkthrough on a fresh user or after `tccutil reset Microphone com.manox.app`:
  - the first listen shows the Russian prompt;
  - deny: error plus the settings button;
  - grant: it works;
  - revoke DeskDive Screen Recording: the job fails with the named permission.

## 4. Parity check and docs

- [ ] 4.1 **[Mac]** Run the M0–M3 integration walkthroughs on macOS (shell, keys in Keychain, voice push-to-talk and always-listening, the jobs and cancel with no orphans, worker switch) with `agent-desktop` on macOS. Measure idle RAM and CPU. Record the results in LOG.
- [ ] 4.2 Update ARCHITECTURE (macOS notes: TCC attribution, the permission source, the signing choice for dev builds) and add a LOG entry. Verify that the docs match the code.

## Workflow follow-up

- Archive `m4-macos` before starting `m5-polish`. Do not archive while any **[Mac]** task is open.
