# Spec Delta

## Purpose

Show the user the exact place on the screen where Manox acts, without disturbing the action, the user or the pictures the model gets.

## ADDED Requirements

### Requirement: Frame around the control
When Manox presses, types into, sends a key to or scrolls a control, it SHALL draw a frame around that control, also though no pointer moves. For scrolling the frame SHALL be around the area that scrolls. Typing SHALL add a text cursor sign and scrolling an arrow with its direction. Looking at a window, taking a picture and opening an app SHALL NOT draw a frame.

#### Scenario: Press
- **WHEN** the worker presses "Отправить" in a visible window
- **THEN** a frame appears around this button, and the pointer has not moved

#### Scenario: Scroll
- **WHEN** the worker scrolls down at a row of a list
- **THEN** the frame is around the list, with an arrow down

#### Scenario: Look
- **WHEN** the worker only reads a window
- **THEN** no frame appears

### Requirement: Only real actions
The frame SHALL appear only when the action is sent: not while Manox waits for permission, and not for an action it refuses. If the action fails, the frame SHALL disappear at once.

#### Scenario: Question first
- **WHEN** a press needs permission
- **THEN** there is no frame until the user presses "Разрешить", and none at all after "Нет"

#### Scenario: Password field
- **WHEN** the worker tries to type into a password field
- **THEN** the action is refused and no frame appears

### Requirement: Duration
The frame SHALL stay for 1 s and then fade within 0.25 s. There SHALL be at most one frame: the next action replaces the one before.

#### Scenario: Two quick actions
- **WHEN** a second action follows 0.4 s after the first one
- **THEN** the first frame disappears and the second one stays its full time

### Requirement: Reduced animation
With animation effects turned off in Windows, the frame SHALL appear and, after 1 s, disappear without fading or movement.

#### Scenario: Animations off
- **WHEN** "Animation effects" is off and Manox presses a button
- **THEN** the frame is complete at once, stays 1 s and is gone without a transition

### Requirement: Exact place
The frame SHALL surround the control to within 2 physical pixels, on every monitor, at every Windows scale, and with monitors of different scales. Its line width and gap SHALL follow the scale of the monitor. The frame SHALL NOT go beyond the window of the control. If Windows gives no place for the control, or it is out of view, there SHALL be no frame, and the action SHALL go on.

#### Scenario: Second monitor with another scale
- **WHEN** the main monitor has 100 %, a second one to its left has 150 %, and Manox presses a button on the second
- **THEN** the frame surrounds that button

#### Scenario: Control out of view
- **WHEN** Manox presses a control that is scrolled out of view
- **THEN** the control is pressed and no frame appears elsewhere

### Requirement: Hidden with its window
The frame SHALL lie directly above the window of the control and below every window that covers it. It SHALL NOT bring any window to the front.

#### Scenario: Window behind the user's window
- **WHEN** Manox presses a button that is completely behind the window the user works in
- **THEN** the user sees no frame on their own window, and the capsule still names the step

### Requirement: No interference
The frame SHALL NOT take clicks, the pointer, the keyboard or the focus. It SHALL NOT appear in the task bar, in Alt+Tab, or among the windows the worker can see. A failure to draw it SHALL NOT stop or change the action.

#### Scenario: Click through the frame
- **WHEN** the user clicks on a visible frame
- **THEN** the window below gets the click

#### Scenario: User types meanwhile
- **WHEN** a frame appears while the user types in another window
- **THEN** every letter goes to the user's window

### Requirement: Not in pictures for the model
A picture of a window that Manox sends to a model SHALL NOT contain the frame.

#### Scenario: Picture right after a press
- **WHEN** the worker takes a picture of the window while a frame is visible on it
- **THEN** the picture shows the window without the frame

### Requirement: No typed text
The frame SHALL NOT show, or depend on, the text that Manox types.

#### Scenario: Typing
- **WHEN** Manox types "4711" into a field
- **THEN** the frame and its sign look the same as for any other text

### Requirement: End of the job
When a job is cancelled, replaced or stopped by the time limit, or when Manox quits, its frame SHALL disappear together with the job's processes and without fading.

#### Scenario: Cancel
- **WHEN** the user cancels the job while a frame is visible
- **THEN** the frame is gone as soon as the job has stopped, and no frame appears afterwards

### Requirement: No waiting
An action SHALL NOT wait for the frame to be seen, drawn or faded. The frame SHALL add at most 10 ms to an action in the median and at most 30 ms in 95 of 100 actions.

#### Scenario: Measured
- **WHEN** the same 100 presses run with and without the frame
- **THEN** the difference is within these limits
