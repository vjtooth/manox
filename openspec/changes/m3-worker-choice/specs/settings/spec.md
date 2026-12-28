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
