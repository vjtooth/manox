# diagnostics Specification

## Purpose

A command-line check, `manox --diagnose`, that tells the user (or a verifying agent) whether this machine has everything Manox needs.

## Requirements

### Requirement: Diagnose command
`manox --diagnose` SHALL run its checks, print one line per check with status `ok`, `warn` or `fail` and a short Russian detail, then exit. It SHALL NOT open windows, create a tray icon, or hand off to a running instance.

#### Scenario: Diagnose while Manox is running
- **WHEN** Manox is running and the user runs `manox --diagnose` in a terminal
- **THEN** the check results print in that terminal and the command exits
- **AND** the running instance shows no panel

### Requirement: Diagnose checks
The diagnose command SHALL check: a default microphone exists (`microphone`), the Gemini key is set (`gemini_key`), the OpenRouter key is set (`openrouter_key`, `warn` when missing), and the hands (`hands`). The `hands` check passes when Manox can reach the windows of this desktop.

#### Scenario: DeskDive available
- **WHEN** DeskDive is installed and `manox --diagnose` runs
- **THEN** the report does not mention it, because Manox does not use it

#### Scenario: DeskDive missing
- **WHEN** no `deskdive` executable is on PATH
- **THEN** the `hands` check is still `ok` on Windows, with the number of windows

### Requirement: Bounded check time
Each check SHALL finish or fail within 5 s, so the whole command never hangs.

#### Scenario: Hanging DeskDive
- **WHEN** a check does not answer within 5 s
- **THEN** it is `fail` with detail "таймаут"

### Requirement: Machine-readable output and exit code
With `--json`, the command SHALL print exactly one JSON object `{"checks":[{"id","status","detail"}],"ok":bool}` instead of lines. The exit code SHALL be 0 when no check is `fail`, and 1 otherwise.

#### Scenario: JSON for agents
- **WHEN** `manox --diagnose --json` runs with all checks passing
- **THEN** stdout parses as JSON with `"ok": true` and the exit code is 0

#### Scenario: Missing Gemini key
- **WHEN** no Gemini key is stored
- **THEN** the `gemini_key` check is `fail` and the exit code is 1

### Requirement: No secrets in diagnose output
The diagnose command SHALL report only whether keys exist, never their values or any part of them.

#### Scenario: Key value not printed
- **WHEN** keys are stored and `manox --diagnose --json` runs
- **THEN** the output contains no substring of any stored key

### Requirement: Voice self-test
`manox --selftest voice [--json]` SHALL open a talker session with the stored key and send the text turn "Скажи: тест пройден". It SHALL pass when audio and a non-empty output transcript arrive within 10 s. It SHALL report the time to the first audio, play nothing, and exit with 0 on pass and 1 on fail.

#### Scenario: Self-test passes
- **WHEN** a valid Gemini key is stored and the network is up
- **THEN** `manox --selftest voice --json` prints `{"ok":true,"first_audio_ms":N,"transcript":"..."}` and exits 0

#### Scenario: Invalid key
- **WHEN** the stored Gemini key is rejected by the server
- **THEN** the self-test prints a failure with the server's reason (without the key) and exits 1

### Requirement: Claude Code check
`manox --diagnose` SHALL include a `claude` check that reports `ok` with the version when `claude --version` succeeds. It SHALL report `fail` when Claude Code is the selected worker and the CLI is missing, and `warn` when it is missing but not selected.

#### Scenario: Claude Code installed
- **WHEN** Claude Code is on PATH
- **THEN** the `claude` check is `ok` and shows the version

### Requirement: Worker self-test
`manox --selftest worker [--json]` SHALL run one job with the selected worker for the task "Открой Блокнот и напечатай hello" (TextEdit on macOS). It SHALL pass when the job ends `done` within 120 s, and SHALL report the time to the first action and the total duration. It SHALL exit 0 on pass and 1 on fail.

#### Scenario: Self-test passes
- **WHEN** Claude Code works on this machine
- **THEN** Notepad shows "hello", and the command prints `ok` with `first_action_ms` and `total_ms` and exits 0
