# Spec Delta

## Purpose

Manox's own control of desktop apps: it reads windows and works in them in the background, and asks the user before a risky action.

## ADDED Requirements

### Requirement: Work in the background
The hands SHALL read a window and press, fill, scroll and send keys to its controls without moving the pointer. The window that was in front before an action SHALL be in front after it. Input by the user SHALL NOT stop a job.

#### Scenario: Window behind another one
- **WHEN** the worker fills in a field of a browser window that is behind the user's window
- **THEN** the field has the text, the user's window is in front, and the pointer has not moved

#### Scenario: Changed window
- **WHEN** a control is gone or has another name than the worker saw
- **THEN** nothing is pressed, and the worker is told to look again

### Requirement: Permission for risky actions
Manox SHALL decide from the live control, not from the worker's words, whether an action needs permission. It SHALL ask before a press on a control with a risky or missing name, on a dialog button other than cancel, or in the desktop shell; before replacing the text of a document that is not empty; before Enter outside a search field; before Delete; before text in payment fields; and before opening a web address that could carry window text away.

#### Scenario: Allowed
- **WHEN** the worker presses "Delete" and the user presses "Разрешить"
- **THEN** the button is pressed and the job goes on

#### Scenario: Refused
- **WHEN** the user presses "Нет"
- **THEN** the action does not happen, the job starts and changes nothing more, and its result says what was not done

#### Scenario: No answer
- **WHEN** the user does not answer within 60 s, or the question cannot reach the user
- **THEN** it counts as "Нет"

#### Scenario: Click already on its way
- **WHEN** a press on "Разрешить" arrives within 500 ms after the question appeared
- **THEN** it does not count

### Requirement: Private windows
The hands SHALL NOT list, read or touch Manox itself, consoles and terminals, password managers, or programs that `open_app` refuses. They SHALL NOT read or fill in a password field.

#### Scenario: Password on a page
- **WHEN** the worker looks at a page with a filled-in password field
- **THEN** the answer names the field but not its value, and writing to it is refused
