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
- **WHEN** Claude Code and DeskDive work on this machine
- **THEN** Notepad shows "hello", and the command prints `ok` with `first_action_ms` and `total_ms` and exits 0
