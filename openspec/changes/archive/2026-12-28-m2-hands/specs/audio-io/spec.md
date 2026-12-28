# Spec Delta

## MODIFIED Requirements

### Requirement: Microphone closed when not listening
Manox SHALL keep the input stream closed whenever it is not capturing for the talker: listening is off, or no push-to-talk turn is open.

#### Scenario: Push-to-talk released
- **WHEN** listen mode is push-to-talk and the hotkey is neither held nor was tapped for a turn that is still open
- **THEN** no input stream is open and the OS microphone-in-use indicator is off
