# app-shell Specification

## Purpose

The desktop surfaces of Manox (tray, capsule and panel) and the rules for how the app starts, stays single, quits, speaks Russian first, stays accessible and stays light.

## Requirements

### Requirement: Single instance
Manox SHALL run as at most one process per user session. A second launch SHALL NOT start another instance. It SHALL show the panel of the running instance, and then the second launch SHALL exit.

#### Scenario: Second launch opens the panel
- **WHEN** Manox is running with the panel hidden and the user starts Manox again
- **THEN** the panel of the running instance becomes visible and focused
- **AND** only one Manox core process exists

### Requirement: Tray menu
Manox SHALL show a tray icon (Windows notification area, macOS menu bar) whose menu contains "Открыть панель", "Настройки" and "Выход".

#### Scenario: Open settings from tray
- **WHEN** the user picks "Настройки" in the tray menu
- **THEN** the panel opens on the Settings tab

#### Scenario: Open panel from tray
- **WHEN** the user picks "Открыть панель" in the tray menu
- **THEN** the panel becomes visible and focused

### Requirement: Capsule window
The capsule SHALL be a borderless window at the bottom centre of the primary display's work area. It SHALL always be on top, have no taskbar or Dock entry, and never take keyboard focus when it appears.

#### Scenario: Capsule on start
- **WHEN** Manox starts
- **THEN** the capsule is visible at the bottom centre of the primary display above other windows
- **AND** the previously focused application keeps keyboard focus

### Requirement: Idle capsule is click-through
In the idle phase the capsule SHALL be a collapsed, dimmed pill that passes mouse input to the windows beneath it. Its accessible name SHALL state the phase, for example "Manox: ожидание".

#### Scenario: Click passes through idle capsule
- **WHEN** the capsule is idle and the user clicks on it
- **THEN** the click reaches the window under the capsule

### Requirement: Panel window
The panel SHALL open from the tray or a second launch. It SHALL hide when the user presses Esc or closes it. Hiding the panel SHALL NOT quit Manox.

#### Scenario: Esc hides the panel
- **WHEN** the panel is focused and the user presses Esc
- **THEN** the panel is hidden
- **AND** the Manox process and the capsule keep running

### Requirement: Quit
Choosing "Выход" SHALL end the Manox process and every child process it started.

#### Scenario: Quit from tray
- **WHEN** the user picks "Выход" in the tray menu
- **THEN** no Manox process and no child process started by Manox remains

### Requirement: Russian-first localisation
Every user-facing string in the UI, the tray and the CLI output SHALL come from a locale table. Russian SHALL be the default and only shipped locale in v1.

#### Scenario: Russian UI
- **WHEN** Manox starts on a system with any OS language
- **THEN** the tray menu, capsule and panel texts are in Russian

### Requirement: Accessible controls
Every interactive control SHALL expose a role and a non-empty accessible name through the OS accessibility tree (UI Automation on Windows, AX on macOS). Every control SHALL work from the keyboard.

#### Scenario: Controls visible to agent-desktop
- **WHEN** `agent-desktop snapshot --app Manox -i` runs while the panel is open
- **THEN** every button and input of the panel appears with a non-empty name

#### Scenario: Keyboard only
- **WHEN** the user operates the panel with Tab, Shift+Tab, Enter, Space and Esc only
- **THEN** every panel action can be reached and triggered

### Requirement: Idle footprint
With the panel hidden and nothing running, Manox (core plus its webview processes) SHALL use less than 120 MB RAM and less than 1 % CPU averaged over 60 s on the reference machine.

#### Scenario: Idle measurement
- **WHEN** Manox has been idle with the panel hidden for 60 s
- **THEN** the summed working set of the Manox process tree is below 120 MB
- **AND** its average CPU over the next 60 s is below 1 %
