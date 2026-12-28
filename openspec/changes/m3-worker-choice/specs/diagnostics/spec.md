# Spec Delta

## MODIFIED Requirements

### Requirement: Claude Code check
`manox --diagnose` SHALL include a `claude` check that reports `ok` with the version when `claude --version` succeeds, and `fail` otherwise, because Claude Code is the only worker.

#### Scenario: Claude Code installed
- **WHEN** Claude Code is on PATH
- **THEN** the `claude` check is `ok` and shows the version

#### Scenario: Claude Code missing
- **WHEN** Claude Code is not on PATH
- **THEN** the `claude` check is `fail` with the detail "Claude Code не найден", and the exit code is 1

### Requirement: Worker self-test
`manox --selftest worker [--json]` SHALL run one job with Claude Code that types "hello" in a new empty tab of Notepad (TextEdit on macOS). It SHALL pass when the job ends `done` within 120 s, and SHALL report the time to the first action and the total duration. It SHALL exit 0 on pass and 1 on fail. With any other argument it SHALL start no job, print its usage and exit 2.

#### Scenario: Self-test passes
- **WHEN** Claude Code works on this machine
- **THEN** Notepad shows "hello", and the command prints `ok` with `first_action_ms` and `total_ms` and exits 0

#### Scenario: Option of an older version
- **WHEN** `manox --selftest worker --worker codex` runs
- **THEN** no job starts, the usage is printed and the exit code is 2
