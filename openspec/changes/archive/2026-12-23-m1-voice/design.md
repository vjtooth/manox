# Design: M1 — voice

## Context

M0 gives the shell, the keychain and diagnostics. The Python prototype (`bridge.py`) proved that the Live API works for this, and taught two lessons (ARCHITECTURE §3, §7): `turn_complete` is not a disconnect, and the SDK's Live API version returned 404. So Manox talks to the WebSocket directly on `v1beta`. The verifying agent cannot speak into the microphone, so automated checks need a path that does not depend on the microphone (the self-test).

## Goals / Non-Goals

**Goals:**
- A talk loop that holds latency within 1 s, survives disconnects and stays light when idle.
- Every phase is observable through accessible names and the self-test.

**Non-Goals:**
- No worker tools (`delegate_task` and the rest). Those come in M2.
- No wake word (PRD §5). No transcript persistence.
- No device picker. Manox always follows the OS default device.

## Decisions

1. **Threading.** `cpal` callbacks run on audio threads and must not block. Capture pushes `f32` frames into a bounded `tokio::sync::mpsc` channel (it drops the oldest frames on overflow). Playback pulls from a lock-free ring buffer (`ringbuf`, or a `Mutex<VecDeque>` sized for 2 s if `ringbuf` adds weight). Everything else runs on the Tauri tokio runtime.
2. **Resampling** uses a streaming linear resampler in `audio/`, built for the actual device rate (as built: `rubato` 5 needs the `audioadapter` crates, and speech into a 16 kHz model does not need its filter quality; switch back if users report harsh audio). Capture goes to 16 kHz mono, sent in 40 ms chunks (640 samples) as `realtimeInput.audio` (base64 PCM16, `audio/pcm;rate=16000`). Playback goes from 24 kHz to the device rate.
3. **Live protocol.** Raw JSON over `tokio-tungstenite` with rustls, endpoint `wss://generativelanguage.googleapis.com/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent`, header `x-goog-api-key`. The `setup` message contains:
   - `model: models/<setting>`;
   - `generationConfig.responseModalities: ["AUDIO"]` and the `speechConfig` voice (omitted when the setting is "default");
   - `systemInstruction` (Russian, short answers);
   - `inputAudioTranscription: {}` and `outputAudioTranscription: {}`;
   - `sessionResumption: {handle?}` and `contextWindowCompression: {slidingWindow: {}}`;
   - `realtimeInputConfig`: in push-to-talk, `automaticActivityDetection.disabled: true` with explicit `activityStart` and `activityEnd`; in always-listening, server VAD.

   Serde types cover only the fields Manox uses. Unknown fields are ignored.
4. **Session lifetime.** Listening on opens the session, and listening off closes it. In push-to-talk mode the session stays open between presses, to save the connect time (a few hundred ms) on each turn, while the microphone stays closed. A change of listen mode or model needs a new `setup`, so the session is reconnected.
5. **Receive loop.** A `serverContent.turnComplete` only resets per-turn state. On `goAway`, socket close or error, the session reconnects with the latest `sessionResumptionUpdate.newHandle`. The backoff follows the spec. On `interrupted`, the playback queue is cleared.
6. **Echo gate.** A small state machine in `audio/` (`Open | GatedUntil(instant)`) is driven by playback start and drain. It is a pure function and unit tested.
7. **Hotkey.** `tauri-plugin-global-shortcut` with `Pressed`/`Released` events. Re-registering on a settings change unregisters the old shortcut only after the new one registers successfully.
8. **Core → UI events.** These are `talker://phase` (`idle|listening|speaking|error` plus a reason), `talker://caption`, `transcript://turn` and `audio://level` (throttled to 20 Hz, only in listening or speaking). The UI keeps no state except what these events give it.
9. **Settings.** `settings.rs` holds a serde struct with `#[serde(default)]`, stored in the Tauri `app_config_dir()/settings.json`. Writes are atomic (temp file plus rename). The consent flag `voice_consent: bool` lives here too.
10. **Self-test** (`--selftest voice`) reuses the talker client headless. It sends `clientContent` with the text turn, collects audio and transcription, and never opens an output device. It is handled in `main()` before the Tauri builder, like `--diagnose`.
11. **Speech-in verification (optional).** On a machine with speakers and a microphone in always-listening mode, the agent can speak through Windows TTS (`System.Speech.Synthesis.SpeechSynthesizer`, a Russian voice if installed). Then it checks the Conversation tab with `agent-desktop`. If that is not possible, the user runs the manual checklist in tasks 6.2.

## Risks / Trade-offs

- [The exact model id `gemini-live-1` or the voice names differ from the docs] → The model is a setting, and the self-test prints the server's error. Fix the default during the tasks if the self-test fails with "model not found".
- [Latency over 1 s with an always-open session] → Measure first audio in the self-test and in the 10-turn check. Tuning knobs: chunk size (40 → 20 ms) and the playback prebuffer (none).
- [rustls certificate store on corporate machines] → Use `rustls-native-certs` (OS store) rather than bundled roots.
- [A WebSocket held open in push-to-talk mode costs idle CPU] → It only sends pings. Check that idle CPU stays under 1 % with listening on.

## Open Questions

- The default voice name. The server default is used until the user picks one, so this does not block anything.
