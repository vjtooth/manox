# audio-io Specification

## Purpose

Capture the user's voice from the microphone and play the talker's voice through the speakers, with the format conversion, device handling and echo control the talker needs.

## Requirements

### Requirement: Microphone capture format
While listening, Manox SHALL capture the default input device and deliver 16 kHz mono 16-bit PCM to the talker. It SHALL resample when the device runs at another rate or channel count.

#### Scenario: 48 kHz stereo microphone
- **WHEN** the default microphone runs at 48 kHz stereo
- **THEN** the talker receives 16 kHz mono PCM16 audio with the same duration

### Requirement: Speaker playback format
Manox SHALL play talker audio (24 kHz mono PCM16) on the default output device, resampling as needed, without gaps between consecutive chunks of one answer.

#### Scenario: Continuous answer
- **WHEN** the talker streams a 10 s answer in chunks
- **THEN** playback is continuous, with no audible gaps or clicks between chunks

### Requirement: Microphone closed when not listening
Manox SHALL keep the input stream closed whenever it is not capturing for the talker: listening is off, or no push-to-talk turn is open.

#### Scenario: Push-to-talk released
- **WHEN** listen mode is push-to-talk and the hotkey is neither held nor was tapped for a turn that is still open
- **THEN** no input stream is open and the OS microphone-in-use indicator is off

### Requirement: Device changes
When the default input or output device changes or disappears, Manox SHALL switch to the new default device without a restart. With no input device it SHALL show the error "Нет микрофона".

#### Scenario: Headset unplugged
- **WHEN** the user unplugs the USB headset that was the default device while listening
- **THEN** capture and playback continue on the new default devices within 2 s

### Requirement: Audio levels for the UI
While listening or speaking, Manox SHALL emit microphone and output levels to the UI at most 20 times per second. It SHALL emit none while idle.

#### Scenario: Idle emits nothing
- **WHEN** listening is off and the talker is silent
- **THEN** no level events are sent to the UI

### Requirement: Echo gate in speaker mode
With headphones mode off, Manox SHALL NOT send microphone audio to the talker while talker audio is playing, nor for 300 ms after playback ends.

#### Scenario: Talker does not hear itself
- **WHEN** headphones mode is off and the talker is speaking through speakers
- **THEN** no microphone audio is sent until 300 ms after playback ends

### Requirement: Barge-in in headphones mode
With headphones mode on, Manox SHALL keep sending microphone audio while the talker speaks. When the server reports the answer was interrupted, Manox SHALL drop all queued playback at once.

#### Scenario: User interrupts
- **WHEN** headphones mode is on and the user starts speaking during a talker answer
- **THEN** the talker's playback stops within 200 ms of the server's interruption signal
