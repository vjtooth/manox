# Spec Delta

## MODIFIED Requirements

### Requirement: Worker privacy consent
Before the first job of each worker, Manox SHALL show that the text and pictures of windows are sent to that worker's receiver: Anthropic for Claude Code, OpenAI for Codex, OpenRouter and the provider of the chosen model for helium. It SHALL run the job only after the user accepts. Acceptance SHALL be remembered for that worker only. The user SHALL be able to withdraw the consent in the panel, which withdraws it for all workers and also cancels the running job.

#### Scenario: First delegation
- **WHEN** the first task is ever delegated
- **THEN** the panel shows the worker disclosure, and the job does not start before "Согласен"

#### Scenario: Late acceptance
- **WHEN** the user accepts the disclosure more than 2 minutes after the task was delegated
- **THEN** the consent is remembered, the task does not start, and the talker is told

#### Scenario: Consent withdrawn
- **WHEN** the user presses "Отозвать согласие на содержимое окон" while a job runs
- **THEN** the job ends `cancelled`, and the next task shows the disclosure again

#### Scenario: First task after a switch
- **WHEN** the user has accepted the disclosure for Claude Code, selects helium and delegates a task
- **THEN** the panel shows a disclosure that names OpenRouter, and nothing is sent there before "Согласен"

## ADDED Requirements

### Requirement: Task that waits for the worker consent
Cancelling by voice, declining, selecting another worker, or turning listening off while a task waits for the worker consent SHALL drop it. A new task SHALL replace the waiting one. A task that has waited for 2 minutes SHALL NOT start.

#### Scenario: Worker switched while a task waits
- **WHEN** a task waits for the disclosure of Claude Code and the user selects Codex
- **THEN** the task is dropped and does not start after a later "Согласен"
