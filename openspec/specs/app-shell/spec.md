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
The capsule SHALL be a borderless window at the bottom centre of the primary display's work area. It SHALL be visible only while there is a voice phase other than idle or an active job. It SHALL always be on top, have no taskbar or Dock entry, and never take keyboard focus when it appears.

#### Scenario: Capsule on start
- **WHEN** Manox starts and nobody speaks and no job runs
- **THEN** the tray icon is present and no capsule is visible

#### Scenario: Capsule appears
- **WHEN** the user presses the push-to-talk hotkey
- **THEN** the capsule is visible at the bottom centre of the primary display above other windows
- **AND** the previously focused application keeps keyboard focus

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
With the panel hidden and nothing running, Manox (all of its processes together) SHALL use less than 60 MB RAM after a start and less than 100 MB RAM after the panel was opened and closed, and less than 1 % CPU averaged over 60 s on the reference machine.

#### Scenario: Idle measurement
- **WHEN** Manox has started and been idle with the panel never opened for 60 s
- **THEN** the summed working set of the Manox process tree is below 60 MB
- **AND** its average CPU over the next 60 s is below 1 %

#### Scenario: Idle after using the panel
- **WHEN** the panel was opened and closed and Manox has then been idle for 60 s
- **THEN** the summed working set of the Manox process tree is below 100 MB
- **AND** its average CPU over the next 60 s is below 1 %

### Requirement: Capsule listening phase
While Manox captures speech, the capsule SHALL expand, show a waveform driven by the microphone level, and show the text "Слушаю…" with the hotkey name. Its accessible name SHALL be "Manox: слушаю".

#### Scenario: Holding push-to-talk
- **WHEN** the user holds or taps the push-to-talk hotkey
- **THEN** the capsule shows "Слушаю…" and a moving waveform until the turn ends

### Requirement: Capsule speaking phase
While the talker speaks, the capsule SHALL show a waveform driven by the output level, in a different tint from listening, with the live caption. Its accessible name SHALL be "Manox: говорю".

#### Scenario: Talker answering
- **WHEN** talker audio is playing
- **THEN** the capsule is in the speaking phase with the caption visible

### Requirement: Capsule error phase
On an error (no key, no microphone, no network), the capsule SHALL show a red accent and a short Russian reason. It SHALL accept clicks, and a click SHALL open the panel.

#### Scenario: Click on error
- **WHEN** the capsule shows "Нет связи" and the user clicks it
- **THEN** the panel opens

### Requirement: Reduced motion
When the OS reduce-motion setting is on, the capsule SHALL replace the animated waveform with a static level bar.

#### Scenario: Reduce motion on
- **WHEN** the OS reduce-motion setting is on and the user is speaking
- **THEN** the capsule shows a static level bar instead of an animated waveform

### Requirement: Tray listening toggle
The tray menu SHALL contain "Начать прослушивание" or "Остановить прослушивание", depending on the current state.

#### Scenario: Toggle from tray
- **WHEN** listening is off and the user picks "Начать прослушивание"
- **THEN** listening starts and the menu item reads "Остановить прослушивание"

### Requirement: No web runtime
Manox SHALL run without a web runtime. It SHALL NOT need WebView2 to be installed, and SHALL NOT start browser processes.

#### Scenario: Process tree with the panel open
- **WHEN** Manox runs with the capsule and the panel visible
- **THEN** its process tree contains no browser or webview process

### Requirement: Upgrade keeps user data
A version with the new UI SHALL use the keys and the `settings.json` stored by earlier versions without any action by the user.

#### Scenario: First start after the upgrade
- **WHEN** a user with a stored Gemini key, a changed hotkey and given consent starts the new version
- **THEN** Settings shows "Ключ сохранён" and the changed hotkey works
- **AND** no consent dialog is shown

### Requirement: Capsule worker phase
While a job runs, the capsule SHALL show a progress ring, the job number and the current step text. This line SHALL stay visible under the talker caption when both are active. Its accessible name SHALL include "задача #n" and the step.

#### Scenario: Job running
- **WHEN** job #2 runs with the step "Открываю Chrome…"
- **THEN** the capsule shows "#2" and "Открываю Chrome…"

### Requirement: Capsule waiting-for-confirm phase
While a job is in `waiting_confirm`, the capsule SHALL show an amber accent, the question and the buttons "Разрешить" and "Нет", and SHALL take clicks. The job's row in the panel SHALL show the same question and buttons.

#### Scenario: Confirm needed
- **WHEN** the running job enters `waiting_confirm`
- **THEN** the capsule shows "Нужно ваше разрешение" in amber, the question and both buttons

### Requirement: Jobs tab
The panel SHALL have a Jobs tab with one row per job: number, task text, state, elapsed time and an expandable step log. The running job's row SHALL have a "Отменить" button.

#### Scenario: Cancel from the panel
- **WHEN** the user presses "Отменить" on the running job's row
- **THEN** the job ends `cancelled` and the row shows that state

### Requirement: Tray icon shows the state
The tray icon SHALL have its own look for idle, listening, speaking, a running job, an open question and an error. It SHALL move only while Manox listens, speaks, runs a job or waits for a confirm, and SHALL stand still when the user turned animations off in the system.

#### Scenario: Job running
- **WHEN** a job starts and nobody speaks
- **THEN** the tray icon moves until the job ends, and then stands still

#### Scenario: Listening
- **WHEN** the user presses the push-to-talk hotkey
- **THEN** the tray icon turns blue and shows eyes
