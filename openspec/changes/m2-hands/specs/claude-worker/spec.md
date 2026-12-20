# Spec Delta

## Purpose

Use the user's Claude Code installation as the hands: it runs desktop tasks through DeskDive MCP and reports progress and a final result.

## ADDED Requirements

### Requirement: Warm worker process
While Claude Code is the selected worker, Manox SHALL keep one pre-started Claude Code process ready for the next job. A job SHALL use the ready process, and a fresh one SHALL be prepared after every job, so no context carries over between jobs.

#### Scenario: First action is fast
- **WHEN** a task is delegated while a warm process is ready
- **THEN** the first DeskDive tool call starts within 4 s of the delegation

#### Scenario: No carry-over
- **WHEN** job #2 starts after job #1 finished
- **THEN** job #2 runs in a different Claude Code process from job #1

### Requirement: Restricted tools
The Claude Code worker SHALL be allowed only DeskDive MCP tools and launching apps through the OS launcher (`Start-Process` on Windows, `open` on macOS). It SHALL run in an empty work directory, and use only the DeskDive MCP server.

#### Scenario: No file edits
- **WHEN** a task asks the worker to edit a file with a file-editing tool
- **THEN** that tool is not available to the worker, and the job proceeds only through DeskDive

### Requirement: Worker instructions
The worker SHALL be instructed to:
- launch apps with the OS launcher;
- call `session_resume` when DeskDive reports `paused`;
- tell the user to press a DeskDive confirm card on screen;
- end with 1–3 sentences on what was done and what is on screen.

#### Scenario: Paused session
- **WHEN** DeskDive reports a paused session during a job
- **THEN** the worker calls `session_resume` and continues the task

### Requirement: Progress and result from the stream
Manox SHALL turn each tool call and assistant message in the worker stream into a Russian step line. It SHALL take the final result message as the job result.

#### Scenario: Tool call becomes a step
- **WHEN** the worker calls `desktop_observe`
- **THEN** the job step log gains a line such as "Смотрю на экран"

### Requirement: Claude Code unavailable
If the `claude` executable is missing or not signed in, the job SHALL fail at once with a Russian reason that says what to fix.

#### Scenario: CLI missing
- **WHEN** `claude` is not on PATH and a task is delegated
- **THEN** the job ends `failed` with reason "Claude Code не найден"

### Requirement: No secrets passed to the worker
Manox SHALL NOT pass API keys to the Claude Code process through arguments or environment. Claude Code uses its own sign-in.

#### Scenario: Process arguments
- **WHEN** the worker process runs
- **THEN** its command line and environment contain no Manox key values
