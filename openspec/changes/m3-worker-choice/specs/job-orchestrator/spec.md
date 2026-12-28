# Spec Delta

## ADDED Requirements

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
