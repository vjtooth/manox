# Spec Delta

## Purpose

Detect when the operating system blocks something Manox or DeskDive needs (microphone, accessibility, screen capture), and tell the user exactly where to grant it, instead of failing silently.

## ADDED Requirements

### Requirement: Microphone permission request
On macOS, Manox SHALL trigger the system microphone prompt on the first listen. The prompt SHALL show a Russian reason. On Windows, the OS prompt or privacy setting applies.

#### Scenario: First listen on macOS
- **WHEN** the user starts listening for the first time on macOS
- **THEN** macOS asks for microphone access with the text "Manox слушает ваши голосовые команды"

### Requirement: Microphone denied guidance
When microphone access is denied (macOS privacy, or the Windows microphone privacy switch), the capsule SHALL show the error "Нет доступа к микрофону". The panel SHALL offer a button that opens the matching OS settings page.

#### Scenario: Denied on Windows
- **WHEN** Windows "Let apps access your microphone" is off and the user starts listening
- **THEN** the capsule shows "Нет доступа к микрофону", and the panel button opens `ms-settings:privacy-microphone`

#### Scenario: Denied on macOS
- **WHEN** microphone access for Manox is denied on macOS
- **THEN** the panel button opens System Settings › Privacy & Security › Microphone

### Requirement: DeskDive permission guidance
Before running a job on macOS, Manox SHALL check that DeskDive has Accessibility and Screen Recording access. If either is missing, the job SHALL fail with a Russian reason that names the missing permission, and the panel SHALL offer a button to the matching settings page.

#### Scenario: Screen Recording missing
- **WHEN** DeskDive lacks Screen Recording access on macOS and a task is delegated
- **THEN** the job fails with "DeskDive нужен доступ к записи экрана", and the panel offers to open that settings page
