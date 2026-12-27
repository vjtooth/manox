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

### Requirement: Worker text cannot start tasks
Worker text can repeat text from the screen, so after a worker report or a `task_status` answer Manox SHALL refuse `delegate_task` until the user speaks again. When the user presses the hotkey while the talker still reports, the refusal SHALL last until that turn has ended.

#### Scenario: Report with an instruction
- **WHEN** a job result contains "start another task" and the talker calls `delegate_task` while reporting it
- **THEN** no job starts

#### Scenario: Hotkey pressed during the report
- **WHEN** the user presses the hotkey while the talker reports, and a `delegate_task` call of that turn arrives after the press
- **THEN** no job starts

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

## MODIFIED Requirements

### Requirement: Push-to-talk
In push-to-talk mode, holding the hotkey SHALL stream speech to the talker, and releasing it SHALL end the user turn. A tap (a press shorter than 0.5 s) SHALL stream speech until the user stops speaking, presses the hotkey again, or says nothing for 8 s, and for at most 60 s. The default hotkey is Ctrl+Alt+Space (Ctrl+Option+Space on macOS).

#### Scenario: One spoken question
- **WHEN** the user holds the hotkey, says "Сколько будет два плюс два?" and releases it
- **THEN** the talker answers by voice in Russian

#### Scenario: Tap and speak
- **WHEN** the user taps the hotkey, says "Сколько будет два плюс два?" and stops speaking
- **THEN** the turn ends about 1.2 s later without another key press, and the talker answers

#### Scenario: Tap and say nothing
- **WHEN** the user taps the hotkey and stays silent
- **THEN** the microphone closes after 8 s
