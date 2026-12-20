# Spec Delta

## ADDED Requirements

### Requirement: Voice self-test
`manox --selftest voice [--json]` SHALL open a talker session with the stored key and send the text turn "Скажи: тест пройден". It SHALL pass when audio and a non-empty output transcript arrive within 10 s. It SHALL report the time to the first audio, play nothing, and exit with 0 on pass and 1 on fail.

#### Scenario: Self-test passes
- **WHEN** a valid Gemini key is stored and the network is up
- **THEN** `manox --selftest voice --json` prints `{"ok":true,"first_audio_ms":N,"transcript":"..."}` and exits 0

#### Scenario: Invalid key
- **WHEN** the stored Gemini key is rejected by the server
- **THEN** the self-test prints a failure with the server's reason (without the key) and exits 1
