# diagnostics Specification

## Purpose

A command-line check, `manox --diagnose`, that tells the user (or a verifying agent) whether this machine has everything Manox needs.

## Requirements

### Requirement: Diagnose command
`manox --diagnose` SHALL run its checks, print one line per check with status `ok`, `warn` or `fail` and a short Russian detail, then exit. It SHALL NOT open windows, create a tray icon, or hand off to a running instance.

#### Scenario: Diagnose while Manox is running
- **WHEN** Manox is running and the user runs `manox --diagnose` in a terminal
- **THEN** the check results print in that terminal and the command exits
- **AND** the running instance shows no panel

### Requirement: Diagnose checks
The diagnose command SHALL check: a default microphone exists (`microphone`), the Gemini key is set (`gemini_key`), the OpenRouter key is set (`openrouter_key`, `warn` when missing), and DeskDive (`deskdive`). The DeskDive check passes when `deskdive mcp` lists the tools `desktop_observe` and `desktop_act`.

#### Scenario: DeskDive available
- **WHEN** DeskDive 0.4.1 is installed on PATH and `manox --diagnose` runs
- **THEN** the `deskdive` check is `ok` and its detail includes the DeskDive version

#### Scenario: DeskDive missing
- **WHEN** no `deskdive` executable is on PATH
- **THEN** the `deskdive` check is `fail` with a detail that tells the user to install DeskDive

### Requirement: Bounded check time
Each check SHALL finish or fail within 5 s, so the whole command never hangs.

#### Scenario: Hanging DeskDive
- **WHEN** `deskdive mcp` does not answer within 5 s
- **THEN** the `deskdive` check is `fail` with detail "таймаут" and the DeskDive process is killed

### Requirement: Machine-readable output and exit code
With `--json`, the command SHALL print exactly one JSON object `{"checks":[{"id","status","detail"}],"ok":bool}` instead of lines. The exit code SHALL be 0 when no check is `fail`, and 1 otherwise.

#### Scenario: JSON for agents
- **WHEN** `manox --diagnose --json` runs with all checks passing
- **THEN** stdout parses as JSON with `"ok": true` and the exit code is 0

#### Scenario: Missing Gemini key
- **WHEN** no Gemini key is stored
- **THEN** the `gemini_key` check is `fail` and the exit code is 1

### Requirement: No secrets in diagnose output
The diagnose command SHALL report only whether keys exist, never their values or any part of them.

#### Scenario: Key value not printed
- **WHEN** keys are stored and `manox --diagnose --json` runs
- **THEN** the output contains no substring of any stored key
