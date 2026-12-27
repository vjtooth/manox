# Spec Delta

## Purpose

Let the user see at a glance what a job is doing, why, how long each step took and what the user allowed, while it runs and until Manox quits.

## ADDED Requirements

### Requirement: Live step list
The Jobs tab SHALL show the steps of the newest job in order, without a click, and add each new step as it starts. The steps of older jobs SHALL be folded. The user SHALL be able to fold and unfold the steps of every job.

#### Scenario: Job running
- **WHEN** a job is running and the user opens the Jobs tab
- **THEN** its finished steps and its current step are visible without another click

#### Scenario: Next job starts
- **WHEN** job #3 starts after job #2 has ended
- **THEN** the steps of #3 are visible and the steps of #2 are folded

### Requirement: Step state
Each step SHALL show one state by a mark and in its accessible name: running, waiting for the user, done, failed or stopped. When a job ends early, its last step SHALL be failed if the job failed and stopped if it was cancelled.

#### Scenario: Cancelled
- **WHEN** the user cancels a job during its third step
- **THEN** the third step is marked stopped, and no step looks as if it is still running

### Requirement: Failed action
A step SHALL be shown as failed when the worker's stream reports an error for its action, also when the job goes on and ends as done. A failed step SHALL have a cross instead of a tick and the line "Не получилось". If the user said no or did not answer, the outcome of the question SHALL stand there instead. The error text itself, which is written for the worker, SHALL NOT be shown.

#### Scenario: Action refused
- **WHEN** the hands answer an action with an error and the worker tries another way
- **THEN** the first step shows a cross and "Не получилось", and the next step is running

#### Scenario: User says no
- **WHEN** the user answers a question with "Нет"
- **THEN** its step shows a cross and "Вы ответили «Нет»", without "Не получилось"

#### Scenario: Failure inside a joined step
- **WHEN** the worker looks twice in a row, so that both are one step, and the second look fails
- **THEN** this step is shown as failed

#### Scenario: Action succeeds
- **WHEN** the stream reports a result without an error mark
- **THEN** the step gets a tick when the next step starts or the job is done

### Requirement: Step and job time
Each step SHALL show the time from its start to the start of the next step or the end of the job, including time spent waiting for the user. The current step and the job total SHALL count up in whole seconds while the Jobs tab is visible.

#### Scenario: Finished step
- **WHEN** a step starts at 4.0 s and the next one at 10.2 s
- **THEN** the first step shows "6,2 с"

#### Scenario: Long job
- **WHEN** a job has run for 84 s
- **THEN** its total shows "1:24"

### Requirement: Cancel beside the total time
The row of an active job SHALL show "Отменить" in the same line as its state and total time, so that a growing step list does not move the button.

#### Scenario: Many steps
- **WHEN** an active job has 20 steps
- **THEN** "Отменить" is still directly below the task text

### Requirement: Repeated actions
A step SHALL NOT be added when the worker repeats the action of the current step without a new explanation and the current step has not failed.

#### Scenario: Looking three times
- **WHEN** the worker looks at windows three times in a row and says nothing in between
- **THEN** the list has one step "Смотрю на экран" whose time covers all three

### Requirement: Explanation of a step
When the worker writes a text before an action, that text SHALL be shown as one short first line of the step, above the name of the action. Workers SHALL be told to give the reason for a new part of the task in one short Russian sentence. Without such a text the step SHALL show only its action.

#### Scenario: Worker explains
- **WHEN** the worker writes "Ищу письмо от Анны" and then types into a field
- **THEN** the step shows "Ищу письмо от Анны" and below it "Печатаю текст"

#### Scenario: Worker says nothing
- **WHEN** the worker presses a button without a text before it
- **THEN** the step shows "Нажимаю" and no made-up reason

### Requirement: No hidden reasoning
Manox SHALL show only text that the worker addressed to the user. It SHALL NOT show, keep or ask for the reasoning blocks of a model.

#### Scenario: Reasoning in the stream
- **WHEN** the stream of Claude Code or Codex contains a reasoning block
- **THEN** none of its content appears in the panel or the capsule

### Requirement: Questions and answers stay
After a question is settled, its step SHALL show that Manox asked and how it ended: "Вы разрешили", "Вы ответили «Нет»", "Нет ответа" or, if the job ended first, "Задача остановлена". For a press the question itself SHALL stay too. For typing, keys and addresses only the fact SHALL stay, because the question can quote private text.

#### Scenario: Press allowed
- **WHEN** the user allows "Нажать «Отправить» на сайте mail.example.com?"
- **THEN** the step keeps this question with "Вы разрешили" after the job has gone on

#### Scenario: Typing allowed
- **WHEN** the user allows a question that quotes the text to be typed
- **THEN** the step shows "Спросил разрешение. Вы разрешили" without the text

#### Scenario: No answer
- **WHEN** 60 s pass without an answer
- **THEN** the step shows "Нет ответа"

### Requirement: Typed text stays private
The history SHALL NOT show text that the worker typed. Where an explanation, a settled question, the result or the reason of a failure repeats typed text of three or more characters, Manox SHALL show "…" instead. An address SHALL be shown as its site only. The user's own task text and an open question SHALL stay complete.

#### Scenario: Explanation repeats the text
- **WHEN** the worker writes "Ввожу код 4711" and then types "4711"
- **THEN** the step shows "Ввожу код …"

#### Scenario: Result repeats the text
- **WHEN** the worker types "hello" and ends with "Открыл Блокнот и напечатал hello."
- **THEN** the row shows "Открыл Блокнот и напечатал …."

#### Scenario: Window title repeats the text
- **WHEN** a settled press question names a window whose title begins with the typed text
- **THEN** that title is shown as "…"

#### Scenario: Address with data
- **WHEN** the worker opens "https://shop.example/find?q=gift"
- **THEN** the step shows "Запускаю shop.example"

### Requirement: Voice does not repeat typed text
The report of a job that the talker receives SHALL have the same text hidden as the panel. The talker SHALL be told to say that text was typed, not which, also when it knows the text from the user's request.

#### Scenario: Report after typing
- **WHEN** the user asked to type "hello" and the job is done
- **THEN** the voice says that the text was typed and does not say "hello"

### Requirement: Short list in the capsule
While a job runs, the capsule SHALL show at most the last two finished steps with their times above the current step. A step SHALL take one line: its explanation, or its action if it has none. While a question is open, the finished steps SHALL be hidden so that the question has room.

#### Scenario: Fourth step
- **WHEN** a job is in its fourth step
- **THEN** the capsule shows steps two and three as finished and step four as current

#### Scenario: Question
- **WHEN** the job asks for permission
- **THEN** the capsule shows the question and its buttons and no finished steps

### Requirement: End of a job
When a job ends, its row SHALL show its result or the reason of its failure above the steps. The worker's final message SHALL NOT also appear as a step.

#### Scenario: Done
- **WHEN** a job ends with "Ответил Анне."
- **THEN** the row shows "Готово", the total time and this sentence once

#### Scenario: Failed
- **WHEN** a job reaches the time limit
- **THEN** the row shows "Не удалось", "Превышено время" and the steps up to then

### Requirement: History ends with Manox
The last 50 jobs of the current run SHALL stay in the Jobs tab. The history SHALL be kept in memory only. Manox SHALL NOT write it, or any part of it, to a file or a log.

#### Scenario: Restart
- **WHEN** the user quits Manox and starts it again
- **THEN** the Jobs tab is empty, and no file holds the earlier tasks or steps
