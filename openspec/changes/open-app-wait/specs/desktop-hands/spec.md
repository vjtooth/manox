# Spec Delta

## ADDED Requirements

### Requirement: Result of a start
After `open_app` has started an app or a web page, the hands SHALL compare the open windows with those before the start for at most 3 s. They SHALL answer with the number, app and title of each window that:

- is new;
- was already open and came to the front or is no longer minimized;
- belongs to the started app, or to a browser when a page was opened, and has a new title, as with a new tab.

Windows of the started app, or of a known browser for a page, SHALL be named apart from all others.

#### Scenario: App opens a window
- **WHEN** the worker calls `open_app` with `notepad` and the window appears after 1 s
- **THEN** the answer names that window with its number and title, and `look` works with this number at once

#### Scenario: App was already open
- **WHEN** the worker starts an app that shows its existing window in front instead of opening a new one
- **THEN** the answer names the existing window

#### Scenario: Tab in an existing window
- **WHEN** Explorer or the browser opens the target as a tab in a window that was already open, and its title changes
- **THEN** the answer names that window with its new title

#### Scenario: Another window changes its title
- **WHEN** a music player that was already open changes its title while Notepad starts
- **THEN** the answer does not name the player

### Requirement: Windows named after a start
The hands SHALL answer before the 3 s are over once windows of the started app are found and have stopped changing. Other windows SHALL NOT end the wait; the answer SHALL call them possibly unrelated. They SHALL NOT name a window that has closed again or one that they never list. The answer SHALL say that the window can be a splash screen, and that the worker calls `windows` instead of starting again if it closes.

#### Scenario: Splash screen
- **WHEN** a splash screen appears and closes, and the main window follows within the 3 s
- **THEN** the answer names the main window and not the splash screen

#### Scenario: Message during the start
- **WHEN** a window of a messenger appears while Word still starts, and Word follows within the 3 s
- **THEN** the hands wait for Word, and the answer names the messenger only among the possibly unrelated windows

#### Scenario: App under another name
- **WHEN** the worker starts `calc`, whose window belongs to another program
- **THEN** the answer comes after about 3 s and names the window among the possibly unrelated ones

#### Scenario: Private window
- **WHEN** the window of a password manager appears during the wait
- **THEN** the answer does not name it

### Requirement: Start without a visible window
If no such window appears within 3 s, `open_app` SHALL answer with the list of open windows and tell the worker not to start the target again but to check `windows`. This SHALL NOT be an error. Where the hands cannot list windows, `open_app` SHALL answer at once and also tell the worker not to start again.

#### Scenario: Slow app
- **WHEN** the window of an app appears only after 6 s
- **THEN** the answer comes after about 3 s with the open windows and the words not to start again, and a later `windows` lists the app

#### Scenario: Nothing changes
- **WHEN** the page or app is already in front with the same title
- **THEN** the answer lists the open windows, that one among them

### Requirement: Other calls during the wait
While `open_app` waits for a window, the hands SHALL answer other calls. A second `open_app` SHALL begin only after the first one has been answered. Cancelling the job SHALL end the wait at once; the started app stays open.

#### Scenario: Look during the wait
- **WHEN** the worker calls `windows` while `open_app` waits
- **THEN** it gets its answer without waiting for the end of the 3 s

#### Scenario: Cancelled during the wait
- **WHEN** the user cancels the job while `open_app` waits
- **THEN** the job ends as fast as at any other time, and no process of the job remains
