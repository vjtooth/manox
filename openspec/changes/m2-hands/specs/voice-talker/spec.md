# Spec Delta

## ADDED Requirements

### Requirement: Task tools
The talker SHALL offer the model the tools `delegate_task(task)`, `cancel_task()` and `task_status()`. It SHALL answer `delegate_task` at once with `{status: "started", job: n}`, without waiting for the job to finish.

#### Scenario: Delegate and keep talking
- **WHEN** the user says "Открой Блокнот и напиши hello"
- **THEN** the talker confirms in one short phrase while the job starts, and stays able to answer other questions

### Requirement: Milestones voiced
The talker SHALL receive and voice job milestones as `[WORKER #n] …` messages:
- the job waits for on-screen confirmation;
- the job is done (with the result);
- the job failed (with the reason);
- the job was cancelled.

It SHALL NOT voice every step, and SHALL NOT say a task is done before the result arrives.

#### Scenario: Job done
- **WHEN** job #1 ends `done` with its result
- **THEN** the talker briefly tells the user the result by voice

#### Scenario: No premature done
- **WHEN** a job is still running
- **THEN** the talker does not claim the task is complete

### Requirement: Cancel and replace by voice
Saying "стоп", "отмена" or "хватит" SHALL cancel the running job. A new instruction while a job runs SHALL replace the job.

#### Scenario: Stop by voice
- **WHEN** a job runs and the user says "стоп"
- **THEN** the job ends `cancelled` and the talker confirms

### Requirement: Status by voice
When the user asks what is happening, the talker SHALL answer from `task_status`.

#### Scenario: Ask progress
- **WHEN** a job runs and the user asks "Что ты сейчас делаешь?"
- **THEN** the talker answers with the job's current step
