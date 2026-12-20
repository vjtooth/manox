# Spec Delta

## Purpose

Manox's own lightweight worker: a model loop on OpenRouter whose only tools are DeskDive's MCP tools. It needs no external agent CLI.

## ADDED Requirements

### Requirement: Model loop with DeskDive tools
When helium is the selected worker, Manox SHALL start `deskdive mcp` for the job and offer its tool list to the configured OpenRouter model (default `google/gemini-helium`). It SHALL run each requested tool call and return the results, until the model answers without tool calls.

#### Scenario: helium opens Notepad
- **WHEN** helium is selected and the task "Открой Блокнот и напечатай hello" is delegated
- **THEN** Notepad shows "hello" and the job ends `done` with the model's final answer

### Requirement: Step cap
A helium job SHALL stop after 40 model turns and end `failed` with reason "Слишком много шагов".

#### Scenario: Endless loop
- **WHEN** the model keeps calling tools past 40 turns
- **THEN** the job ends `failed` with reason "Слишком много шагов"

### Requirement: OpenRouter key handling
The helium worker SHALL read the OpenRouter key from the keychain and send it only in the `Authorization` header of requests to OpenRouter. Without a key, the job SHALL fail at once with "Добавьте ключ OpenRouter".

#### Scenario: No key
- **WHEN** helium is selected, no OpenRouter key is stored, and a task is delegated
- **THEN** the job ends `failed` with "Добавьте ключ OpenRouter"

### Requirement: helium progress
Each tool call SHALL add a Russian step line to the job. The model's final text SHALL be the job result.

#### Scenario: Act becomes a step
- **WHEN** the model calls `desktop_act`
- **THEN** the job step log gains a line starting with "Действую"

### Requirement: helium request errors
A failed OpenRouter request SHALL be retried once. A second failure SHALL end the job `failed` with the HTTP status and a short reason, never the key.

#### Scenario: Rate limited
- **WHEN** OpenRouter returns 429 twice in a row
- **THEN** the job ends `failed` with a reason containing "429"

### Requirement: helium cancel
Cancelling a helium job SHALL abort the in-flight request and kill the job's `deskdive mcp` process within 2 s.

#### Scenario: Cancel mid-request
- **WHEN** the user cancels while a model request is in flight
- **THEN** the job ends `cancelled`, and no `deskdive mcp` process from the job remains
