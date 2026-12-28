# job-orchestrator Specification

## Purpose

Run desktop jobs for the talker and the user: one at a time, cancellable at any moment, with visible progress and a clear final result.

## Requirements

### Requirement: One job at a time
At most one job SHALL run at any moment. Starting a new job while one runs SHALL cancel the running job first. Jobs SHALL be numbered #1, #2, … per app session.

#### Scenario: New task replaces running task
- **WHEN** job #1 is running and a new task is delegated
- **THEN** job #1 ends as `cancelled` before job #2 starts running

### Requirement: Job states and events
A job SHALL move through `queued → running → done | failed | cancelled`. Every transition SHALL be sent to the UI with a timestamp.

#### Scenario: Successful job
- **WHEN** a delegated task completes successfully
- **THEN** the job passes through `queued`, `running` and `done`, and the UI receives each transition

### Requirement: Step log
Each progress step the worker reports SHALL be appended to the job's step log with its time, in Russian.

#### Scenario: Steps recorded
- **WHEN** the worker observes the screen and then clicks a button
- **THEN** the job's step log has at least two entries in that order

### Requirement: Job result
When a job ends as `done`, its result SHALL be the worker's final 1–3 sentence summary. When it ends as `failed`, it SHALL carry a short Russian reason.

#### Scenario: Result available
- **WHEN** job #3 finishes
- **THEN** its status reports `done` and a summary such as "Открыл Блокнот и напечатал hello."

### Requirement: Cancel kills the process tree
Cancelling a job SHALL terminate the worker process and all of its descendants within 2 s. Apps the worker opened for the user SHALL stay open, whether the job is cancelled or ends normally, so no unsaved work is lost.

#### Scenario: Cancel during a step
- **WHEN** the user cancels a running Claude Code job
- **THEN** within 2 s no process from that job's tree (worker, MCP server) remains, and the job is `cancelled`

#### Scenario: Opened app survives
- **WHEN** a job that opened Notepad ends or is cancelled
- **THEN** Notepad stays open

### Requirement: Job timeout
A job running longer than 600 s SHALL be killed as on cancel and end as `failed` with reason "Превышено время".

#### Scenario: Stuck job
- **WHEN** a job has been running for 600 s
- **THEN** its process tree is killed and the job ends `failed` with reason "Превышено время"

### Requirement: Worker crash
If the worker process exits unexpectedly, the job SHALL end as `failed` with a reason, and the next job SHALL start normally.

#### Scenario: Worker dies
- **WHEN** the worker process is killed externally mid-job
- **THEN** the job ends `failed`, and a new delegated task runs successfully

### Requirement: Waiting for on-screen confirmation
When the hands ask for the user's permission, the job SHALL enter a `waiting_confirm` sub-state with the question until it is answered or times out. Only a press on a Manox button SHALL answer it; a spoken word SHALL NOT.

#### Scenario: Question asked
- **WHEN** the hands ask for permission during a job
- **THEN** the job is `running` with sub-state `waiting_confirm` until the user answers

#### Scenario: Job stopped with an open question
- **WHEN** the user stops the job while its question is open
- **THEN** the question disappears and the action does not happen

### Requirement: Status query
The orchestrator SHALL answer a status query with the current or last job: its number, state, last step and elapsed time.

#### Scenario: Ask status while running
- **WHEN** job #2 is running and status is requested
- **THEN** the answer contains `#2`, `running`, the latest step text and the seconds elapsed

### Requirement: Jobs end with the app
Quitting Manox SHALL cancel the running job and kill its process tree.

#### Scenario: Quit mid-job
- **WHEN** the user quits Manox while a job runs
- **THEN** no process from the job's tree remains

### Requirement: Worker privacy consent
Before the first job ever, Manox SHALL show that the text and pictures of windows are sent to the worker's model provider. It SHALL run the job only after the user accepts. Acceptance SHALL be remembered. Cancelling by voice, declining, or turning listening off while the task waits SHALL drop it. A new task SHALL replace the waiting one. A task that has waited for 2 minutes SHALL NOT start. The user SHALL be able to withdraw the consent in the panel, which also cancels the running job.

#### Scenario: First delegation
- **WHEN** the first task is ever delegated
- **THEN** the panel shows the worker disclosure, and the job does not start before "Согласен"

#### Scenario: Late acceptance
- **WHEN** the user accepts the disclosure more than 2 minutes after the task was delegated
- **THEN** the consent is remembered, the task does not start, and the talker is told

#### Scenario: Consent withdrawn
- **WHEN** the user presses "Отозвать согласие на содержимое окон" while a job runs
- **THEN** the job ends `cancelled`, and the next task shows the disclosure again
