# Spec Delta

## Purpose

Use the user's Codex CLI installation as the brain of a job: it runs desktop tasks through the hands of Manox, with progress and a final result like the other workers.

## ADDED Requirements

### Requirement: Codex job run
When Codex is the selected worker, each job SHALL run in its own Codex process, started for that job in Manox's work directory. It SHALL get the same worker instructions as Claude Code and use the user's own sign-in. While no job runs, Manox SHALL NOT keep a Codex process alive.

#### Scenario: Codex opens Notepad
- **WHEN** Codex is selected and the task "Открой Блокнот и напечатай hello" is delegated
- **THEN** Notepad shows "hello" and the job ends `done` with Codex's summary

#### Scenario: Opened app survives
- **WHEN** a Codex job that opened Notepad ends or is cancelled
- **THEN** Notepad stays open, and no process of the job remains

### Requirement: Codex restricted to the hands
A Codex job SHALL be able to act only through the hands of Manox. It SHALL have no shell, file access, web search or browser, and SHALL NOT load the user's Codex configuration, MCP servers, hooks, plugins or skills. If Codex uses another way to act, or a tool that Manox does not know, Manox SHALL end the job as `failed`.

#### Scenario: Task asks for a file
- **WHEN** a task asks Codex to read or change a file directly
- **THEN** no file is read or changed outside the hands

#### Scenario: Unexpected tool
- **WHEN** the Codex event stream shows a shell command, a file change, a web search or a foreign MCP server
- **THEN** the process tree is killed and the job ends `failed` with a Russian reason

#### Scenario: New tool after a Codex update
- **WHEN** the Codex event stream shows an item type or a tool that Manox does not know
- **THEN** the job ends in the same way, without a change in Manox

### Requirement: Questions come from Manox only
A Codex job SHALL never wait for a question of Codex itself. The permission for risky actions SHALL be asked by Manox as for every worker, and Codex SHALL wait for the answer for as long as the question is open.

#### Scenario: Risky press
- **WHEN** Codex presses "Delete" through the hands and the user answers "Разрешить" after 50 s
- **THEN** the button is pressed and the job goes on

#### Scenario: Codex wants to ask
- **WHEN** Codex would like to ask the user something itself
- **THEN** it has no tool for it, and the job ends with a result instead of waiting

### Requirement: Codex progress and result
Manox SHALL turn the tool calls and messages of Codex into step lines with the same texts as for Claude Code. Typed text SHALL NOT appear in a step. The final message of Codex SHALL be the job result. If Codex ends without one, the job SHALL end `failed`.

#### Scenario: Tool call becomes a step
- **WHEN** Codex calls `look`
- **THEN** the job step log gains "Смотрю на экран"

### Requirement: Codex unavailable
If the `codex` executable is missing, not signed in, or cannot start the hands, the job SHALL fail at once with a Russian reason that says what to fix.

#### Scenario: CLI missing
- **WHEN** `codex` is not on PATH and a task is delegated with Codex selected
- **THEN** the job ends `failed` with reason "Codex не найден"

#### Scenario: Not signed in
- **WHEN** Codex is installed but not signed in and a task is delegated
- **THEN** the job ends `failed` with a reason that names `codex login`

### Requirement: No secrets passed to Codex
Manox SHALL NOT pass API keys to the Codex process through arguments or environment.

#### Scenario: Process arguments
- **WHEN** a Codex job runs
- **THEN** its command line and environment contain no Manox key values
