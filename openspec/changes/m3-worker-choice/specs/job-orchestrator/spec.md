# Spec Delta

## MODIFIED Requirements

### Requirement: Worker privacy consent
Before the first job of each worker, Manox SHALL show that the text and pictures of windows are sent to that worker's receiver: Anthropic for Claude Code, OpenRouter and the provider of the chosen model for helium. It SHALL run the job only after the user accepts. Acceptance SHALL be remembered for that worker only. The user SHALL be able to withdraw the consent in the panel, which withdraws it for all workers and also cancels the running job.

#### Scenario: First delegation
- **WHEN** the first task is ever delegated
- **THEN** the panel shows the worker disclosure, and the job does not start before "Согласен"

#### Scenario: Late acceptance
- **WHEN** the user accepts the disclosure more than 2 minutes after the task was delegated
- **THEN** the consent is remembered, the task does not start, and the talker is told

#### Scenario: Consent withdrawn
- **WHEN** the user presses "Отозвать согласие на содержимое окон" while a job runs
- **THEN** the job ends `cancelled`, and the next task shows the disclosure again

#### Scenario: First task after a switch
- **WHEN** the user has accepted the disclosure for Claude Code, selects helium and delegates a task
- **THEN** the panel shows a disclosure that names OpenRouter, and nothing is sent there before "Согласен"

## ADDED Requirements

### Requirement: Task that waits for the worker consent
Cancelling by voice, declining, selecting another worker, or turning listening off while a task waits for the worker consent SHALL drop it. A new task SHALL replace the waiting one. A task that has waited for 2 minutes SHALL NOT start.

#### Scenario: Worker switched while a task waits
- **WHEN** a task waits for the disclosure of Claude Code and the user selects helium
- **THEN** the task is dropped and does not start after a later "Согласен"

### Requirement: Job log
Manox SHALL append the course of each job to a log file in its app data directory: the worker, the name, duration and error class of each tool call, the duration and answer class of each question, and the reason of the end. The log SHALL be written while the job runs. A log that cannot be written SHALL NOT affect the job.

#### Scenario: Job with a refused action
- **WHEN** a job calls `look`, then `press`, the user answers "Нет", and the job ends
- **THEN** the log has the start with the worker, both tools with their durations, the answer `no`, the error `declined` and the end with its reason

#### Scenario: Manox crashes
- **WHEN** Manox ends unexpectedly in the middle of a job
- **THEN** the log still holds the events up to then

### Requirement: No content in the job log
The job log SHALL hold only times, numbers and words from fixed lists. It SHALL NOT contain the task, typed text, window titles or contents, app names, addresses, questions, results or error texts.

#### Scenario: Private text everywhere
- **WHEN** the task, the typed text, the question, the page and the result of a job all contain "4711"
- **THEN** "4711" is not in the log as text

#### Scenario: Unknown tool
- **WHEN** the worker calls a tool that the hands do not have
- **THEN** the log calls it `other`

### Requirement: Limited job log
The job log and its one predecessor SHALL together take at most 512 KB. Older entries SHALL be dropped.

#### Scenario: Log is full
- **WHEN** the log has reached 256 KB and a new event comes
- **THEN** the log becomes the predecessor, the earlier predecessor is gone, and the event is in a new file
