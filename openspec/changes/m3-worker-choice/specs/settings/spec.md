# Spec Delta

## ADDED Requirements

### Requirement: Settings of a removed worker
A `settings.json` that names a worker Manox does not have, such as `codex`, SHALL load without a warning and with all other settings kept. The next job SHALL run on Claude Code. A consent for such a worker SHALL NOT count for Claude Code.

#### Scenario: Codex in the file
- **WHEN** `settings.json` holds `"worker": "codex"` and a consent for Claude Code, and Manox starts
- **THEN** hotkey, voice and consent are kept, no `settings.json.bak` appears, no message is shown, and the next job runs on Claude Code

#### Scenario: Consent for Codex only
- **WHEN** the only stored worker consent is for `codex` and a task is delegated
- **THEN** the panel shows the disclosure for Claude Code before the job starts

### Requirement: Worker choice
Settings SHALL let the user choose the worker: Claude Code (default) or helium. A change SHALL apply to the next job, and SHALL NOT affect a running job.

#### Scenario: Switch to helium mid-job
- **WHEN** a Claude Code job runs and the user selects helium
- **THEN** the running job continues on Claude Code, and the next job runs on helium

### Requirement: Worker readiness shown
For each worker, Settings SHALL show whether it is ready, with the reason when not: CLI not found, not signed in, or no OpenRouter key. A worker that is not ready SHALL stay selectable. Manox SHALL check this when Settings opens or a worker is selected, not periodically.

#### Scenario: Claude Code missing
- **WHEN** `claude` is not installed and the user opens Settings
- **THEN** the Claude Code option shows "не найден"

#### Scenario: No key for helium
- **WHEN** no OpenRouter key is stored and the user opens Settings
- **THEN** the helium option shows that a key is needed

### Requirement: helium model id
Settings SHALL let the user set the OpenRouter model id the helium worker uses. The default is `google/gemini-helium`, and an empty field SHALL mean the default.

#### Scenario: Custom model
- **WHEN** the user sets the helium model to another OpenRouter model id
- **THEN** the next helium job requests that model
