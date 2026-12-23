# conversation-transcript Specification

## Purpose

Show the user what they said and what the talker answered, both live in the capsule and as a history in the panel.

## Requirements

### Requirement: Conversation tab
The panel SHALL have a Conversation tab that lists user and talker turns in order, each with the speaker, the time and the transcribed text.

#### Scenario: Turn appears
- **WHEN** the user asks a question and the talker answers
- **THEN** the Conversation tab shows the user turn and the talker turn with their times

### Requirement: Live caption
While the talker speaks, the capsule SHALL show its output transcript as a live caption.

#### Scenario: Caption follows speech
- **WHEN** the talker is answering
- **THEN** the capsule caption shows the text of the current answer as it arrives

### Requirement: Transcript stays in memory
The transcript SHALL be kept in memory only for the running app session, capped at the last 500 turns. It SHALL NOT be written to disk.

#### Scenario: Restart clears history
- **WHEN** the user quits and restarts Manox
- **THEN** the Conversation tab is empty
