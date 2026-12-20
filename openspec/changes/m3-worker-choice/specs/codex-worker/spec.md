# Spec Delta

## Purpose

Use the user's Codex CLI installation as the hands: it runs desktop tasks through DeskDive MCP, with progress and a final result like the other workers.

## ADDED Requirements

### Requirement: Codex job run
When Codex is the selected worker, each job SHALL run one Codex non-interactive process. That process SHALL have DeskDive as its MCP server, run in Manox's empty work directory, and use the same worker instructions as the Claude Code worker.

#### Scenario: Codex opens Notepad
- **WHEN** Codex is selected and the task "Открой Блокнот и напечатай hello" is delegated
- **THEN** Notepad shows "hello" and the job ends `done` with Codex's summary

### Requirement: No interactive approval
A Codex job SHALL never wait for an approval prompt that nobody can answer. Actions that need approval SHALL be denied or pre-authorised by Manox's configuration.

#### Scenario: Job does not hang
- **WHEN** Codex attempts a command outside its allowed set
- **THEN** the command is refused, and the job continues or fails, instead of waiting for input

### Requirement: Codex progress and result
Manox SHALL turn Codex JSON events (tool calls, agent messages) into Russian step lines. It SHALL use the final agent message as the job result.

#### Scenario: MCP call becomes a step
- **WHEN** Codex calls the DeskDive `desktop_observe` tool
- **THEN** the job step log gains "Смотрю на экран"

### Requirement: Codex unavailable
If the `codex` executable is missing or not signed in, the job SHALL fail at once with a Russian reason.

#### Scenario: CLI missing
- **WHEN** `codex` is not on PATH and a task is delegated with Codex selected
- **THEN** the job ends `failed` with reason "Codex не найден"
