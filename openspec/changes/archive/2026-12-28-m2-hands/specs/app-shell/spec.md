# Spec Delta

## ADDED Requirements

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

## MODIFIED Requirements

### Requirement: Capsule window
The capsule SHALL be a borderless window at the bottom centre of the primary display's work area. It SHALL be visible only while there is a voice phase other than idle or an active job. It SHALL always be on top, have no taskbar or Dock entry, and never take keyboard focus when it appears.

#### Scenario: Capsule on start
- **WHEN** Manox starts and nobody speaks and no job runs
- **THEN** the tray icon is present and no capsule is visible

#### Scenario: Capsule appears
- **WHEN** the user presses the push-to-talk hotkey
- **THEN** the capsule is visible at the bottom centre of the primary display above other windows
- **AND** the previously focused application keeps keyboard focus

### Requirement: Capsule listening phase
While Manox captures speech, the capsule SHALL expand, show a waveform driven by the microphone level, and show the text "Слушаю…" with the hotkey name. Its accessible name SHALL be "Manox: слушаю".

#### Scenario: Holding push-to-talk
- **WHEN** the user holds or taps the push-to-talk hotkey
- **THEN** the capsule shows "Слушаю…" and a moving waveform until the turn ends

## REMOVED Requirements

### Requirement: Idle capsule is click-through
**Reason**: The idle capsule is hidden. An empty pill covered other windows and told the user nothing.
**Migration**: None. The tray icon shows that Manox runs.
