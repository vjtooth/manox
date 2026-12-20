# Spec Delta

## ADDED Requirements

### Requirement: macOS menu bar app
On macOS, Manox SHALL run as a menu bar app: the tray icon appears in the menu bar, and Manox has no Dock icon and no app menu.

#### Scenario: Start on macOS
- **WHEN** Manox starts on macOS
- **THEN** its icon appears in the menu bar and nothing appears in the Dock

### Requirement: Capsule across Spaces
On macOS, the capsule SHALL be visible on every Space and above full-screen apps.

#### Scenario: Full-screen app
- **WHEN** the user switches to a full-screen app on macOS
- **THEN** the capsule stays visible at the bottom centre
