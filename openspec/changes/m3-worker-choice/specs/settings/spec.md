# Spec Delta

## ADDED Requirements

### Requirement: Worker choice
Settings SHALL let the user choose the worker: Claude Code (default), Codex or helium. A change SHALL apply to the next job, and SHALL NOT affect a running job.

#### Scenario: Switch to helium mid-job
- **WHEN** a Claude Code job runs and the user selects helium
- **THEN** the running job continues on Claude Code, and the next job runs on helium

### Requirement: Worker readiness shown
For each worker, Settings SHALL show whether it is ready, with the reason when not: CLI not found, not signed in, or no OpenRouter key. A worker that is not ready SHALL stay selectable. Manox SHALL check this when Settings opens or a worker is selected, not periodically.

#### Scenario: Codex missing
- **WHEN** `codex` is not installed and the user opens Settings
- **THEN** the Codex option shows "не найден"

#### Scenario: Codex not signed in
- **WHEN** `codex` is installed but not signed in and the user opens Settings
- **THEN** the Codex option shows that a sign-in is needed

### Requirement: helium model id
Settings SHALL let the user set the OpenRouter model id the helium worker uses. The default is `google/gemini-helium`, and an empty field SHALL mean the default.

#### Scenario: Custom model
- **WHEN** the user sets the helium model to another OpenRouter model id
- **THEN** the next helium job requests that model
