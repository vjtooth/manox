# Spec Delta

## ADDED Requirements

### Requirement: Codex check
`manox --diagnose` SHALL include a `codex` check that reports `ok` with the version when Codex is installed and signed in. Otherwise it SHALL report the reason, as `fail` when Codex is the selected worker and as `warn` when it is not.

#### Scenario: Codex installed
- **WHEN** Codex CLI is on PATH and signed in
- **THEN** the `codex` check is `ok` with the version

#### Scenario: Codex missing but not selected
- **WHEN** Codex is not installed and Claude Code is the selected worker
- **THEN** the `codex` check is `warn` and does not change the exit code

### Requirement: Self-test worker selection
`manox --selftest worker` SHALL accept `--worker claude|codex|helium` to test a worker other than the selected one. The report SHALL name the worker. An unknown name SHALL print the usage and exit with 2.

#### Scenario: Test helium explicitly
- **WHEN** `manox --selftest worker --worker helium --json` runs with an OpenRouter key stored
- **THEN** the helium worker runs the self-test task and the result reports `"worker":"helium"`

## MODIFIED Requirements

### Requirement: Diagnose checks
The diagnose command SHALL check: a default microphone exists (`microphone`), the Gemini key is set (`gemini_key`), the OpenRouter key is set (`openrouter_key`; when missing, `fail` if helium is the selected worker and `warn` otherwise), and the hands (`hands`). The `hands` check passes when Manox can reach the windows of this desktop.

#### Scenario: DeskDive available
- **WHEN** DeskDive is installed and `manox --diagnose` runs
- **THEN** the report does not mention it, because Manox does not use it

#### Scenario: DeskDive missing
- **WHEN** no `deskdive` executable is on PATH
- **THEN** the `hands` check is still `ok` on Windows, with the number of windows

#### Scenario: helium without key
- **WHEN** helium is selected and no OpenRouter key is stored
- **THEN** `openrouter_key` is `fail` and the exit code is 1
