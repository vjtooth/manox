# Spec Delta

## ADDED Requirements

### Requirement: Permission checks
`manox --diagnose` SHALL include a `mic_permission` check on both OSes. On macOS it SHALL also include `deskdive_accessibility` and `deskdive_screen_recording`. Each check SHALL be `fail` when access is denied, and `warn` when it was not asked yet.

#### Scenario: All granted on macOS
- **WHEN** Manox has microphone access and DeskDive has Accessibility and Screen Recording access on macOS
- **THEN** all three permission checks are `ok`

#### Scenario: Windows microphone switch off
- **WHEN** the Windows microphone privacy switch is off
- **THEN** `mic_permission` is `fail` and the exit code is 1
