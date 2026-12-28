# voice-talker Specification

## Purpose

The talker: a Gemini Live voice session that listens to the user and answers out loud at once. Later milestones add delegating work to the worker.

## Requirements

### Requirement: Session uses the stored key and settings
The talker SHALL open its Gemini Live session with the Gemini key from the keychain, and with the model and voice from settings (default model `gemini-live-1`). It SHALL instruct the model to answer in short spoken Russian.

#### Scenario: Missing key
- **WHEN** the user starts listening and no Gemini key is stored
- **THEN** no connection is attempted and the panel opens on Settings with the message "Добавьте ключ Gemini"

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

### Requirement: Always-listening mode
In always-listening mode, Manox SHALL stream microphone audio continuously while listening is on. Turn boundaries SHALL come from server-side voice activity detection.

#### Scenario: Hands-free turn
- **WHEN** listening is on in always-listening mode and the user asks a question and pauses
- **THEN** the talker answers without any key press

### Requirement: Answer latency
The talker's first audio SHALL start within 1 s of the end of the user's speech (median of 10 turns on the reference machine and network).

#### Scenario: Latency measurement
- **WHEN** 10 short questions are asked in push-to-talk mode
- **THEN** the median time from hotkey release to the first played audio sample is at most 1 s

### Requirement: Turn completion keeps the session
The end of a model turn SHALL NOT be treated as a disconnect. The session and microphone handling SHALL continue unchanged into the next turn.

#### Scenario: Several turns in a row
- **WHEN** the user asks five questions one after another
- **THEN** all five are answered over a single session without reconnecting

### Requirement: Session resumption
When the server closes the connection or announces it will go away, the talker SHALL reconnect with the latest resumption handle within 3 s and keep the conversation context. Context-window compression SHALL be enabled so long sessions do not hit the context limit.

#### Scenario: Server disconnect mid-conversation
- **WHEN** the server closes the WebSocket after a few turns
- **THEN** the talker reconnects with its resumption handle and still remembers what was said earlier

### Requirement: Network failure
If the talker cannot connect, it SHALL retry with backoff (1, 2, 4, 8 s, then every 15 s). The capsule SHALL show the error "Нет связи" until the session is up again.

#### Scenario: Network back
- **WHEN** the network drops while listening and returns 20 s later
- **THEN** the capsule shows "Нет связи" during the outage, and the talker works again without user action

### Requirement: Listening on and off
Listening SHALL be toggled from the tray and the panel. When listening is off, Manox SHALL hold no open talker session and no open microphone.

#### Scenario: Stop listening
- **WHEN** the user picks "Остановить прослушивание" in the tray
- **THEN** the talker session closes and the capsule returns to idle

### Requirement: Privacy consent before first session
Before the first talker session ever, Manox SHALL show in the panel that microphone audio is sent to Google, and SHALL start a session only after the user accepts. Acceptance SHALL be remembered.

#### Scenario: First start
- **WHEN** the user starts listening for the first time
- **THEN** the panel shows the disclosure with "Согласен" and "Отмена", and no audio is sent before "Согласен"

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
