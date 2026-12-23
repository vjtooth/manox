# Proposal: M1 — voice

## Why

After M0, Manox has a shell but cannot hear or speak. The core of the product is a talker that answers by voice within about 1 s (PRD §4.1). This change adds the Gemini Live talk loop in Rust, with microphone, speaker, push-to-talk, always-listening mode and a visible transcript. This is change 2 of 6. It requires `m0-skeleton` to be archived first.

## What Changes

- Audio capture (16 kHz mono PCM16) and playback (24 kHz), with resampling, device changes, level metering and an echo gate.
- A Gemini Live WebSocket session (`v1beta` BidiGenerateContent) with a push-to-talk hotkey and an always-listening mode. The session survives `turn_complete`, resumes after disconnects and uses context-window compression.
- A first-use privacy consent: audio goes to Google.
- A non-secret settings file: talker model, voice, hotkey, listen mode, headphones mode.
- Capsule phases for listening, talker speaking and error, a live caption, and a tray toggle "Начать/Остановить прослушивание".
- A panel Conversation tab with user and talker turns.
- `manox --selftest voice` for automated verification of the Live connection.

## Capabilities

### New Capabilities
- `audio-io`: microphone capture, speaker playback, device handling, levels, echo gate.
- `voice-talker`: the Gemini Live conversation session, listening modes, latency, resilience, consent.
- `settings`: non-secret user preferences, persisted to a file and edited in the panel.
- `conversation-transcript`: showing what the user and the talker said.

### Modified Capabilities
- `app-shell`: adds the capsule listening, speaking and error phases, reduced motion, and the tray listening toggle.
- `diagnostics`: adds `manox --selftest voice`.

## Impact

- New Rust modules: `audio/`, `talker/`, `settings.rs`. New UI: the Conversation tab, the talker settings, and the capsule phases.
- New dependencies: `tokio-tungstenite` (rustls), `rubato`, `base64`, `tauri-plugin-global-shortcut`, `directories` (or the Tauri path API).
- Network: a WebSocket to `generativelanguage.googleapis.com` with the `x-goog-api-key` header.
- Docs: ARCHITECTURE §3 (talker as built), DESIGN (if the phases changed), LOG.
