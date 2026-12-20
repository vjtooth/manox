# Spec Delta

## ADDED Requirements

### Requirement: Capsule listening phase
While Manox captures speech, the capsule SHALL expand, show a waveform driven by the microphone level, and show the text "Слушаю…" with the hotkey name. Its accessible name SHALL be "Manox: слушаю".

#### Scenario: Holding push-to-talk
- **WHEN** the user holds the push-to-talk hotkey
- **THEN** the capsule shows "Слушаю…" and a moving waveform

### Requirement: Capsule speaking phase
While the talker speaks, the capsule SHALL show a waveform driven by the output level, in a different tint from listening, with the live caption. Its accessible name SHALL be "Manox: говорю".

#### Scenario: Talker answering
- **WHEN** talker audio is playing
- **THEN** the capsule is in the speaking phase with the caption visible

### Requirement: Capsule error phase
On an error (no key, no microphone, no network), the capsule SHALL show a red accent and a short Russian reason. It SHALL accept clicks, and a click SHALL open the panel.

#### Scenario: Click on error
- **WHEN** the capsule shows "Нет связи" and the user clicks it
- **THEN** the panel opens

### Requirement: Reduced motion
When the OS reduce-motion setting is on, the capsule SHALL replace the animated waveform with a static level bar.

#### Scenario: Reduce motion on
- **WHEN** the OS reduce-motion setting is on and the user is speaking
- **THEN** the capsule shows a static level bar instead of an animated waveform

### Requirement: Tray listening toggle
The tray menu SHALL contain "Начать прослушивание" or "Остановить прослушивание", depending on the current state.

#### Scenario: Toggle from tray
- **WHEN** listening is off and the user picks "Начать прослушивание"
- **THEN** listening starts and the menu item reads "Остановить прослушивание"
