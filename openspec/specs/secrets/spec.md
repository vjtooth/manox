# secrets Specification

## Purpose

Keep the user's API keys (Gemini, OpenRouter) in the OS keychain, and make sure no other part of Manox can expose them.

## Requirements

### Requirement: Keys stored in the OS keychain
Manox SHALL store the Gemini and OpenRouter API keys only in the OS keychain (Windows Credential Manager, macOS Keychain) under the service name `manox`.

#### Scenario: Save a key
- **WHEN** the user enters a Gemini key in Settings and presses "Сохранить"
- **THEN** a keychain entry for service `manox` and account `gemini_api_key` holds the key
- **AND** no file written by Manox contains the key

### Requirement: Keys never revealed
After a key is saved, Manox SHALL NOT return its value to the UI, nor write it to config files, logs, process arguments, events or CLI output. The UI SHALL show only whether each key is set.

#### Scenario: Saved key is masked
- **WHEN** a Gemini key is saved and the user reopens Settings
- **THEN** the Gemini field shows the state "Ключ сохранён" and an empty input
- **AND** an accessibility snapshot of the panel does not contain the key value

### Requirement: Replace and delete keys
The user SHALL be able to replace a saved key by saving a new value, and to delete it with "Удалить".

#### Scenario: Delete a key
- **WHEN** the user presses "Удалить" for the OpenRouter key
- **THEN** the keychain entry `manox`/`openrouter_api_key` no longer exists
- **AND** Settings shows the key as not set

### Requirement: Keychain failure is reported
If the keychain cannot be read or written, Manox SHALL show a Russian error in Settings. It SHALL NOT store the key anywhere else as a fallback.

#### Scenario: Keychain write fails
- **WHEN** saving a key fails because the keychain is unavailable
- **THEN** Settings shows an error message and the key is reported as not set
- **AND** no fallback copy of the key exists on disk
