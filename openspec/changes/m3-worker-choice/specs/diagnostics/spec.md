# Spec Delta

## ADDED Requirements

### Requirement: Codex check
`manox --diagnose` SHALL include a `codex` check that reports `ok` with the version when `codex --version` succeeds. It SHALL report `fail` when Codex is the selected worker and it is missing, and `warn` otherwise.

#### Scenario: Codex installed
- **WHEN** Codex CLI is on PATH
- **THEN** the `codex` check is `ok` with the version

### Requirement: OpenRouter key check by selection
The `openrouter_key` check SHALL be `fail` when helium is the selected worker and no key is stored, and `warn` otherwise.

#### Scenario: helium without key
- **WHEN** helium is selected and no OpenRouter key is stored
- **THEN** `openrouter_key` is `fail` and the exit code is 1

### Requirement: Self-test worker selection
`manox --selftest worker` SHALL accept `--worker claude|codex|helium` to test a worker other than the selected one.

#### Scenario: Test helium explicitly
- **WHEN** `manox --selftest worker --worker helium --json` runs with an OpenRouter key stored
- **THEN** the helium worker runs the self-test task and the result reports `"worker":"helium"`
