# Spec Delta

## ADDED Requirements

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

## MODIFIED Requirements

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
