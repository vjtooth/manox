# Tasks: M1 — voice

Requires `m0-skeleton` to be archived. Build and verify on Windows, and keep the macOS branches compiling. Use `agent-desktop` for the UI checks.

## 1. Settings

- [ ] 1.1 Implement `settings.rs`: serde defaults, atomic write, rename to `.bak` on a parse error, fields for model, voice, hotkey, listen mode, headphones mode and `voice_consent`. Unit test the defaults, the round-trip and the corrupt-file path. Verify that `cargo test settings` passes.
- [ ] 1.2 Add the talker fields to the Settings tab, plus the IPC commands `settings_get` and `settings_set`. Verify with `agent-desktop`: change the listen mode, restart the app, and the value persists. `settings.json` contains no key.

## 2. Audio I/O

- [ ] 2.1 Implement capture: default device, bounded channel, `rubato` to 16 kHz mono PCM16, 40 ms chunks. The stream is open only while capturing. Unit test the resampler output length for 44.1 and 48 kHz input. Verify with `cargo test audio`, and check that the Windows microphone indicator is off when not capturing.
- [ ] 2.2 Implement playback: 24 kHz to the device rate, ring buffer, flush on demand. Verify with a test binary or test that plays a 1 s generated tone through the speakers without clicks (manual listen once).
- [ ] 2.3 Add the echo gate state machine and the headphones bypass, unit tested (gate during playback plus 300 ms, open in headphones mode). Verify that `cargo test echo_gate` passes.
- [ ] 2.4 Handle device changes: rebuild the streams on the default-device change or on a stream error, and show the error "Нет микрофона" when no input exists. Verify manually: unplug or switch the default device while listening, and audio continues.
- [ ] 2.5 Emit levels at 20 Hz or less, only while listening or speaking. Verify that the UI event count is 0 over 10 s idle (temporary debug counter, or `RUST_LOG=debug`).

## 3. Talker session

- [ ] 3.1 Add the Live protocol serde types and the setup builder. Unit test them against JSON fixtures for setup, serverContent with audio, transcription, `turnComplete`, `interrupted`, `goAway` and `sessionResumptionUpdate`. Verify that `cargo test talker` passes.
- [ ] 3.2 Add the WebSocket client with send and receive loops. `turnComplete` keeps the session. The client reconnects with the resumption handle on close or `goAway`, with the spec backoff. Verify the reconnect: a unit test against a local mock WebSocket server closes the socket after the first turn, and the client resumes with the handle.
- [ ] 3.3 Add `manox --selftest voice [--json]` (headless text turn). Verify on this machine with a real key: it exits 0, and records `first_audio_ms`. Fix the default model id if the server rejects it.
- [ ] 3.4 Wire push-to-talk: global shortcut Pressed/Released to `activityStart`/`activityEnd` and opening or closing the microphone. Re-register safely on a settings change, and show "Сочетание занято" on a conflict. Verify manually with one spoken question in Russian, answered by voice.
- [ ] 3.5 Wire always-listening mode (server VAD, microphone open while listening). Verify with the TTS method (design decision 11) or manually: a hands-free question gets an answer.
- [ ] 3.6 Add the listening toggle (tray item plus a panel button), the missing-key flow (open Settings), and the consent dialog before the first session. Verify with `agent-desktop`:
  - with consent unset, starting listening shows the consent;
  - "Отмена" leaves the capsule idle with no session;
  - "Согласен" starts listening.

## 4. Capsule and transcript UI

- [ ] 4.1 Add the capsule phases listening, speaking and error, with accessible names "Manox: слушаю", "Manox: говорю" and the error text. Error accepts clicks and opens the panel. Reduced motion shows a static bar. Verify with `agent-desktop snapshot` while holding push-to-talk (or in always-listening mode) and while the talker speaks. Turn on Windows "Animation effects off" and check the static bar.
- [ ] 4.2 Add the Conversation tab (turns with times, cap 500, memory only) and the live caption. Verify with `agent-desktop`: after a spoken or TTS turn, the tab shows both turns. After a restart it is empty.

## 5. Docs

- [ ] 5.1 Update ARCHITECTURE §3 (talker as built: setup fields, session lifetime, events) and DESIGN §2 if the phases changed. Add a LOG entry with the self-test `first_audio_ms` and the 10-turn median latency. Verify that the docs match the code.

## 6. Integration check

- [ ] 6.1 Run the latency check: 10 push-to-talk turns, and record the median from hotkey release to first audio (log timestamps). Verify that the median is at most 1 s, and record it in LOG.
- [ ] 6.2 Run the end-to-end walkthrough with `agent-desktop` plus manual voice:
  - consent;
  - push-to-talk question, answer, transcript;
  - always-listening question;
  - kill the network for 20 s: "Нет связи", then recovery;
  - stop listening: idle, microphone off.

  Verify that idle CPU with listening on stays below 1 %. Record the results in LOG.

## Workflow follow-up

- Archive `m1-voice` before starting `m2-hands`.
