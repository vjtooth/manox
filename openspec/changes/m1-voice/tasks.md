# Tasks: M1 — voice

Requires `m0-skeleton` to be archived. Build and verify on Windows, and keep the macOS branches compiling. Use `agent-desktop` for the UI checks.

## 1. Settings

- [x] 1.1 Implement `settings.rs`: serde defaults, atomic write, rename to `.bak` on a parse error, fields for model, voice, hotkey, listen mode, headphones mode and `voice_consent`. Unit test the defaults, the round-trip and the corrupt-file path. Verify that `cargo test settings` passes.
- [x] 1.2 Add the talker fields to the Settings tab, plus the IPC commands `settings_get` and `settings_set`. Verify with `agent-desktop`: change the listen mode, restart the app, and the value persists. `settings.json` contains no key.
  Done 2026-12-20: hotkey and headphones changed in the panel persisted across a restart; the Режим dropdown needs headed `agent-desktop`, so the mode was switched in the file and read back by the panel. No key in `settings.json`. 2026-12-21: the Режим dropdown itself, headed: "Слушать всегда" saved `listen_mode: always` and restarted the session in always-listening mode.

## 2. Audio I/O

- [x] 2.1 Implement capture: default device, bounded channel, `rubato` to 16 kHz mono PCM16, 40 ms chunks. The stream is open only while capturing. Unit test the resampler output length for 44.1 and 48 kHz input. Verify with `cargo test audio`, and check that the Windows microphone indicator is off when not capturing.
  Done 2026-12-20 with a streaming linear resampler instead of `rubato` (design decision 2): `cargo test audio` passes (44.1 and 48 kHz, odd buffer sizes). Microphone use read from the Windows CapabilityAccessManager store: in use while listening in always mode, released at stop.
- [ ] 2.2 Implement playback: 24 kHz to the device rate, ring buffer, flush on demand. Verify with a test binary or test that plays a 1 s generated tone through the speakers without clicks (manual listen once).
  Pending: implemented (`audio::Playback`). 2026-12-21: 13 live answers played through the speakers; nobody listened for clicks, so the manual listen is still open.
- [x] 2.3 Add the echo gate state machine and the headphones bypass, unit tested (gate during playback plus 300 ms, open in headphones mode). Verify that `cargo test echo_gate` passes.
- [ ] 2.4 Handle device changes: rebuild the streams on the default-device change or on a stream error, and show the error "Нет микрофона" when no input exists. Verify manually: unplug or switch the default device while listening, and audio continues.
  Pending: implemented (stream error → rebuild on the next 50 ms tick, mic retried every 1 s, "Нет микрофона"); the unplug test needs a person (2026-12-22: this machine has only the built-in speakers and microphone array, so it also needs a USB or Bluetooth headset).
- [x] 2.5 Emit levels at 20 Hz or less, only while listening or speaking. Verify that the UI event count is 0 over 10 s idle (temporary debug counter, or `RUST_LOG=debug`).
  Done 2026-12-22 with a temporary counter at the emit call (debug build, listening on, push-to-talk idle): 0 level events over 40 s. The rate limit is the 50 ms tick. By construction the level tick runs only while listening is on and emits only in the listening and speaking phases.

## 3. Talker session

- [x] 3.1 Add the Live protocol serde types and the setup builder. Unit test them against JSON fixtures for setup, serverContent with audio, transcription, `turnComplete`, `interrupted`, `goAway` and `sessionResumptionUpdate`. Verify that `cargo test talker` passes.
- [x] 3.2 Add the WebSocket client with send and receive loops. `turnComplete` keeps the session. The client reconnects with the resumption handle on close or `goAway`, with the spec backoff. Verify the reconnect: a unit test against a local mock WebSocket server closes the socket after the first turn, and the client resumes with the handle.
- [x] 3.3 Add `manox --selftest voice [--json]` (headless text turn). Verify on this machine with a real key: it exits 0, and records `first_audio_ms`. Fix the default model id if the server rejects it.
  Done 2026-12-21 with the owner's key: `manox-cli --selftest voice --json` passed 3 of 3 with the default model `gemini-live-1` (connect 400–493 ms, `first_audio_ms` 298–378), exit 0. Earlier: an invalid key prints `сервер отклонил сессию: 1007 API key not valid…` and exits 1; no key prints `ключ Gemini не задан`.
- [x] 3.4 Wire push-to-talk: global shortcut Pressed/Released to `activityStart`/`activityEnd` and opening or closing the microphone. Re-register safely on a settings change, and show "Сочетание занято" on a conflict. Verify manually with one spoken question in Russian, answered by voice.
  Done 2026-12-21: Ctrl+Alt+Space held while Windows TTS (Irina, ru-RU) asked "Сколько будет два плюс два?" through the speakers; the answer came by voice after release, and nothing came while the key was held. Earlier, headless: a hotkey held by another process gives "Сочетание занято", the field reverts and the saved hotkey stays.
- [x] 3.5 Wire always-listening mode (server VAD, microphone open while listening). Verify with the TTS method (design decision 11) or manually: a hands-free question gets an answer.
  Done 2026-12-21 with TTS: "Сколько будет шесть умножить на семь?" with no key held got "Шесть на семь будет сорок два" about 0.7 s after the speech ended. A second, unprompted turn followed ("Мы обучены замечать"): room or other audio reached the open microphone.
- [x] 3.6 Add the listening toggle (tray item plus a panel button), the missing-key flow (open Settings), and the consent dialog before the first session. Verify with `agent-desktop`:
  - with consent unset, starting listening shows the consent;
  - "Отмена" leaves the capsule idle with no session;
  - "Согласен" starts listening.
  Done 2026-12-20 with `agent-desktop` headless: consent shows first, "Отмена" leaves the capsule idle with nothing saved, "Согласен" stores consent and starts listening (with no key: panel on Settings with "Добавьте ключ Gemini"). The tray item was not clicked (the tray menu needs headed mode). 2026-12-21, headed: a left click on the tray icon opens the panel, and the tray menu's "Остановить прослушивание" stops listening.

## 4. Capsule and transcript UI

- [x] 4.1 Add the capsule phases listening, speaking and error, with accessible names "Manox: слушаю", "Manox: говорю" and the error text. Error accepts clicks and opens the panel. Reduced motion shows a static bar. Verify with `agent-desktop snapshot` while holding push-to-talk (or in always-listening mode) and while the talker speaks. Turn on Windows "Animation effects off" and check the static bar.
  Done 2026-12-21: snapshots show "Manox: слушаю" while the hotkey is held and "Manox: говорю" during the answer. With Windows client-area animation turned off (`SPI_SETCLIENTAREAANIMATION`) the waveform turned into the static bar at once; turned back on afterwards. Earlier: error phase ("Нет связи" with a rejected key) expands the capsule to 320×44, has the reason as its name, and a click opens the panel. Listening, speaking and reduced motion need a real key.
- [x] 4.2 Add the Conversation tab (turns with times, cap 500, memory only) and the live caption. Verify with `agent-desktop`: after a spoken or TTS turn, the tab shows both turns. After a restart it is empty.
  Done 2026-12-21: after 11 TTS turns the tab listed every question and answer with times (for example "Вы 00:09 Назови столицу Франции." / "Manox 00:09 Конечно, столица Франции — это Париж."). After an app restart it held only the new turns.

## 5. Docs

- [x] 5.1 Update ARCHITECTURE §3 (talker as built: setup fields, session lifetime, events) and DESIGN §2 if the phases changed. Add a LOG entry with the self-test `first_audio_ms` and the 10-turn median latency. Verify that the docs match the code.
  Done 2026-12-21: ARCHITECTURE §3 also describes the keep-alive ping; the LOG has the self-test numbers and the 10-turn median.

## 6. Integration check

- [x] 6.1 Run the latency check: 10 push-to-talk turns, and record the median from hotkey release to first audio (log timestamps). Verify that the median is at most 1 s, and record it in LOG.
  Done 2026-12-21: 10 push-to-talk TTS turns. Hotkey release (synthetic key-up) to first answer audio chunk: median 78 ms (45–141). The app's own measure, from the Released event: median 25 ms (17–84). The server has the answer ready before release, so the gap is mostly the 50 ms key-up poll.
- [x] 6.2 Run the end-to-end walkthrough with `agent-desktop` plus manual voice:
  - consent;
  - push-to-talk question, answer, transcript;
  - always-listening question;
  - kill the network for 20 s: "Нет связи", then recovery;
  - stop listening: idle, microphone off.

  Verify that idle CPU with listening on stays below 1 %. Record the results in LOG.
  Done 2026-12-21: push-to-talk and always-listening as in 3.4 and 3.5. Network cut by a Windows Firewall rule blocking manox.exe for 20 s: while idle in push-to-talk, "Нет связи" after 4 s, and back to idle 14 s after the rule was removed; a question then got an answer. The tray menu's "Остановить прослушивание" returns the capsule to idle. Idle CPU with listening on (push-to-talk): 0.076 % over 30 s. Earlier: stop listening releases the microphone; idle CPU 0.010 % with listening off.

## Workflow follow-up

- Archive `m1-voice` before starting `m2-hands`.
