# settings Specification

## Purpose

Non-secret user preferences: where they are stored, how they recover from damage, and which of them the user can edit in the panel.

## Requirements

### Requirement: Settings file
Manox SHALL store non-secret preferences in `settings.json` in the OS per-user config directory. It SHALL load them at start and use defaults for missing fields.

#### Scenario: First start
- **WHEN** no settings file exists
- **THEN** Manox runs with default settings and writes the file on the first change

### Requirement: Damaged settings file
If `settings.json` cannot be parsed, Manox SHALL rename it to `settings.json.bak`, continue with defaults and show a warning in the panel.

#### Scenario: Corrupt file
- **WHEN** `settings.json` contains invalid JSON at start
- **THEN** Manox starts with defaults, `settings.json.bak` holds the old content, and the panel shows a warning

### Requirement: No secrets in settings
The settings file SHALL NOT contain API keys or other secrets.

#### Scenario: Inspect the file
- **WHEN** keys are saved and settings are changed
- **THEN** `settings.json` contains no key values

### Requirement: Talker settings in the panel
The Settings tab SHALL let the user edit the talker model, voice, hotkey, listen mode (push-to-talk or always-listening) and headphones mode. Changes SHALL apply without restarting Manox.

#### Scenario: Change the hotkey
- **WHEN** the user sets the hotkey to Ctrl+Shift+F12
- **THEN** the new hotkey starts push-to-talk at once and the old one does nothing

#### Scenario: Hotkey taken
- **WHEN** the chosen hotkey cannot be registered because another app owns it
- **THEN** Settings shows "Сочетание занято" and the previous hotkey stays active
