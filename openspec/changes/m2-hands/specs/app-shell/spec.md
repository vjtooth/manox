# Spec Delta

## ADDED Requirements

### Requirement: Capsule worker phase
While a job runs, the capsule SHALL show a progress ring, the job number and the current step text. This line SHALL stay visible under the talker caption when both are active. Its accessible name SHALL include "задача #n" and the step.

#### Scenario: Job running
- **WHEN** job #2 runs with the step "Открываю Chrome…"
- **THEN** the capsule shows "#2" and "Открываю Chrome…"

### Requirement: Capsule waiting-for-confirm phase
While a job is in `waiting_confirm`, the capsule SHALL show an amber accent and "Подтвердите действие на экране".

#### Scenario: Confirm needed
- **WHEN** the running job enters `waiting_confirm`
- **THEN** the capsule shows "Подтвердите действие на экране" in amber

### Requirement: Jobs tab
The panel SHALL have a Jobs tab with one row per job: number, task text, state, elapsed time and an expandable step log. The running job's row SHALL have a "Отменить" button.

#### Scenario: Cancel from the panel
- **WHEN** the user presses "Отменить" on the running job's row
- **THEN** the job ends `cancelled` and the row shows that state
