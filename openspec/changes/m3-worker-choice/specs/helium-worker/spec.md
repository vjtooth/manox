# Spec Delta

## Purpose

Manox's own lightweight worker: a model loop on OpenRouter whose only tools are the hands of Manox. It needs no external agent CLI and no subscription.

## ADDED Requirements

### Requirement: Model loop with the hands
When helium is the selected worker, Manox SHALL send the task, the common worker instructions and the tool list of the hands to the configured OpenRouter model (default `google/gemini-helium`). It SHALL run each requested tool call in order and return the results, pictures included, until the model answers without tool calls.

#### Scenario: helium opens Notepad
- **WHEN** helium is selected and the task "Открой Блокнот и напечатай hello" is delegated
- **THEN** Notepad shows "hello" and the job ends `done` with the model's final answer

#### Scenario: Picture of a window
- **WHEN** the model calls `picture`
- **THEN** its next request contains the image of that window

### Requirement: Same permission rules
A helium job SHALL act only through the hands. Risky actions, private windows and password fields SHALL be handled as for every other worker.

#### Scenario: Refused action
- **WHEN** the model presses "Delete" and the user answers "Нет"
- **THEN** nothing is deleted, the job changes nothing more, and its result says what was not done

### Requirement: Step cap
A helium job SHALL stop after 40 model answers with tool calls and end `failed` with reason "Слишком много шагов".

#### Scenario: Endless loop
- **WHEN** the model still asks for tools in its 40th answer
- **THEN** the job ends `failed` with reason "Слишком много шагов"

### Requirement: OpenRouter key handling
The helium worker SHALL read the OpenRouter key from the keychain and send it only in the `Authorization` header of requests to OpenRouter. The hands SHALL NOT get it. Without a key, the job SHALL fail at once with "Добавьте ключ OpenRouter".

#### Scenario: No key
- **WHEN** helium is selected, no OpenRouter key is stored, and a task is delegated
- **THEN** the job ends `failed` with "Добавьте ключ OpenRouter", and nothing was sent

### Requirement: Window contents are not collected
helium requests SHALL allow only model providers that do not collect the data, as OpenRouter classifies them. If the model has no such provider, the job SHALL end `failed` with a reason that says so.

#### Scenario: Request to OpenRouter
- **WHEN** a helium job sends a request
- **THEN** the request tells OpenRouter to deny providers that collect data

### Requirement: helium progress and result
Each tool call SHALL add a step line with the same texts as for Claude Code. Typed text SHALL NOT appear in a step. The final text of the model SHALL be the job result; an empty one SHALL end the job `failed`.

#### Scenario: Look becomes a step
- **WHEN** the model calls `look`
- **THEN** the job step log gains "Смотрю на экран"

### Requirement: helium request errors
A request that fails for a passing reason (network, rate limit, server error) SHALL be sent once more. Tool calls SHALL NOT be repeated. A second failure, a rejected key, an empty balance or an unknown model SHALL end the job `failed` with a short Russian reason and the HTTP status if there is one, never with the key. An error inside a successful HTTP response SHALL count as an error.

#### Scenario: Rate limited
- **WHEN** OpenRouter returns 429 twice in a row
- **THEN** the job ends `failed` with a reason containing "429"

#### Scenario: Empty balance
- **WHEN** OpenRouter returns 402
- **THEN** the request is not repeated, and the job ends `failed` with a reason that names the OpenRouter balance

### Requirement: helium cancel
Cancelling a helium job SHALL close the open request and kill the hands of the job within 2 s. No further request SHALL be sent.

#### Scenario: Cancel mid-request
- **WHEN** the user cancels while a model request is open
- **THEN** the job ends `cancelled`, and no `manox --mcp-hands` process of the job remains
