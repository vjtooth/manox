# Spec Delta

## Purpose

Lets an agent check Manox on real windows with the real models while the owner is away, judged by code and compared with an accepted run, so that the owner does not have to find faults by hand.

## ADDED Requirements

### Requirement: One command
One command SHALL run a fixed list of scenarios with a given build of Manox, without a microphone and without a person, and report each one. The exit code SHALL be 0 when all are good, 1 when one is wrong or worse, 2 for wrong usage and 3 when the run is incomplete.

#### Scenario: Complete run
- **WHEN** the owner is away and every scenario is right and within its limits
- **THEN** the command reports each scenario with its numbers and exits with 0

#### Scenario: Skipped scenario
- **WHEN** a program of a scenario is already open
- **THEN** that scenario is reported as `in use` and the command exits with 3, or with 1 if another one is wrong

### Requirement: Existing build
The scenarios SHALL work with a build that is given by its path, without building anything. A scenario that this build cannot do SHALL be skipped.

#### Scenario: Older release
- **WHEN** the path of an older release build is given that cannot name the function of the voice model
- **THEN** its window scenarios run, and those of the voice model are reported as skipped

### Requirement: No scripted answers in the product
Manox SHALL NOT contain any way to answer its questions by script. Only the scenarios outside of it do.

#### Scenario: Worker self-test alone
- **WHEN** `--selftest worker` runs without the scenarios and the hands ask
- **THEN** the answer is a no

### Requirement: Checked by code
The result of a scenario SHALL be decided by code from what happened: requests at the test page, starts, windows, the text of a field, or the function that was called. The statement of a model SHALL NOT count.

#### Scenario: Worker claims success
- **WHEN** Claude Code reports that three products are in the basket and the page got two requests
- **THEN** the scenario is wrong

### Requirement: Known problems
The scenarios SHALL turn a run red when Manox asks before an ordinary action, starts a program twice, uses a picture of a window where none is needed, works slower than the limits, or sends a question for the internet or for folder sizes to the worker.

#### Scenario: Question before an ordinary action
- **WHEN** Manox asks before putting a product into the basket
- **THEN** the scenario is wrong and names the number of questions and the expected 0

#### Scenario: Program started twice
- **WHEN** the worker starts the calculator a second time
- **THEN** the scenario is wrong, even if only one window is open

#### Scenario: Folder that is already open
- **WHEN** the test folder is open, the worker is asked what is in it, and it tries to start Explorer
- **THEN** the scenario is wrong

#### Scenario: Search given to the worker
- **WHEN** the voice model answers a question about the weather with `delegate_task`
- **THEN** the scenario is wrong

#### Scenario: Known and open
- **WHEN** a scenario is marked as open in the accepted run and is wrong
- **THEN** it is listed as open and does not change the exit code

### Requirement: Measured values
Each scenario SHALL record the time to the first action, the median time per step, the total time, the number of questions, the number of starts and new windows, and the result. The time a question was open SHALL NOT count as a step.

#### Scenario: Question in the middle
- **WHEN** a scenario has one question that was open for 1 s
- **THEN** the question is counted and this second is in the total but not in the time per step

### Requirement: Comparison with the accepted run
A run SHALL be compared with the accepted run stored in the repository. A value is worse when it is more than 1.5 times the accepted one and also more than 1 s (first action), 0.5 s (step) or 3 s (total) above it. A slower scenario SHALL run twice more, and the median SHALL count.

#### Scenario: Much slower worker
- **WHEN** the first action takes 7.5 s in the median and the accepted value is 1.3 s
- **THEN** the scenario is worse and the exit code is 1

#### Scenario: One slow run
- **WHEN** the first run is slower than the limit and the two repeats are not
- **THEN** the scenario is not worse

#### Scenario: Busy computer
- **WHEN** other programs use more than half of the CPU during a scenario
- **THEN** its result counts and its times are not compared

### Requirement: Accepting a run
Only an explicit command SHALL change the accepted run. It SHALL refuse a run that is incomplete or has a wrong scenario that is not marked as open.

#### Scenario: Wrong run
- **WHEN** the last run has a wrong scenario and the user accepts it
- **THEN** the accepted run stays as it was and the command says why

### Requirement: Scripted answers
The scenarios SHALL answer the questions of the hands. A yes SHALL be given only to an expected question that names the expected object. Every other question SHALL get a no and make the scenario wrong.

#### Scenario: Yes
- **WHEN** the task is to delete Alpha and Manox asks about Alpha
- **THEN** the answer is yes and the page gets exactly one delete, of Alpha

#### Scenario: No
- **WHEN** the answer is no
- **THEN** the page gets no request, nothing is started, and the worker only looks until the job ends

#### Scenario: Unexpected question
- **WHEN** Manox asks about anything else
- **THEN** the answer is no and the scenario is wrong

### Requirement: Only while the owner is away
On the owner's computer a scenario SHALL start only after 5 minutes without input, a full-screen program, sound, and a task in the owner's Manox, and only while the screen is unlocked. Otherwise the command SHALL wait.

#### Scenario: Film
- **WHEN** nobody has touched the computer for 10 minutes and a film is playing
- **THEN** no scenario starts

#### Scenario: Task by voice
- **WHEN** the owner's Manox works on a task
- **THEN** no scenario starts until 5 minutes after its end

### Requirement: Stop when the owner is back
An input, a locked screen or a task in the owner's Manox SHALL stop the running scenario. No action SHALL happen later than 0.5 s after an input, and the windows of the test SHALL be closed within 3 s. The scenario SHALL count as not run.

#### Scenario: Mouse moved
- **WHEN** the owner moves the mouse in the middle of a scenario
- **THEN** Claude Code and the hands end, the test windows close, the window that was in front is in front again, and the command waits for the next absence

### Requirement: Windows of the owner
The scenarios SHALL NOT list, read, change or close a window that was open before, open anything in the owner's browser, or contact or change the running Manox and its settings.

#### Scenario: Open document
- **WHEN** a document of the owner is open during a run
- **THEN** its title is not sent to a model, and the window is unchanged after the run

#### Scenario: Worker wants another program
- **WHEN** the worker tries to start a program or a page that does not belong to the scenario
- **THEN** it is not started and the scenario is wrong

### Requirement: Explorer only on the test folder
Only the command itself SHALL open Explorer, on an empty test folder. The worker SHALL be able to read this one window and no other window of Explorer, and only while it shows the test folder. It SHALL NOT be able to act in it. The start page SHALL never be read.

#### Scenario: Worker starts Explorer
- **WHEN** the worker tries to start Explorer
- **THEN** no window opens and the scenario is wrong

#### Scenario: Worker wants to leave the folder
- **WHEN** the worker presses an entry of the side panel or the button for a new tab
- **THEN** nothing is pressed and the scenario is wrong

#### Scenario: Test folder does not open alone
- **WHEN** the test folder does not appear in exactly one new window
- **THEN** the scenario is skipped and the worker gets no task

### Requirement: Clean-up
After each scenario, and after an interruption, the command SHALL close the windows the scenario opened and no others. When it is not certain that a window belongs to the scenario, it SHALL stay open and be reported.

#### Scenario: Message during a run
- **WHEN** a messenger opens a window during a scenario
- **THEN** the window stays open

#### Scenario: Crash
- **WHEN** the command was killed in the middle of a scenario
- **THEN** the test page is gone at once, and the next start closes the program windows it had recorded, if they are still the same

### Requirement: Continuing a run
An interrupted run SHALL go on with the scenario where it stopped, from the beginning of that scenario, also after a restart of the computer. Finished scenarios SHALL NOT run again. Another build SHALL start a new run.

#### Scenario: Owner back twice
- **WHEN** a run of ten scenarios is interrupted in the third and later in the seventh
- **THEN** each of the ten has exactly one complete result at the end

### Requirement: One run at a time
At most one run SHALL be active on a computer.

#### Scenario: Second agent
- **WHEN** a run is active or waiting and another agent starts the command
- **THEN** the second one ends at once with 3 and says that a run is active

### Requirement: Findings without private data
What a run saves or prints SHALL consist of numbers, versions and words from fixed lists. It SHALL NOT contain window titles or contents, folder names, texts of a model, questions, addresses, pictures or keys. For each failure it SHALL name the scenario, the check, the expected and the actual value, and the tools with their times.

#### Scenario: Private text on the screen
- **WHEN** a window title, a question and the answer of the worker contain "4711"
- **THEN** "4711" is neither in the saved files nor in the output as text

#### Scenario: Side panel of Explorer
- **WHEN** the worker reads the window of the test folder and its side panel shows folders of the owner
- **THEN** none of their names is in the saved files or in the output

### Requirement: Run without paid services
With `--fake` the command SHALL run the window scenarios with a scripted stand-in for Claude Code and the real hands, without a key, a sign-in or the network.

#### Scenario: New question in the rules
- **WHEN** a change of the rules makes the hands ask before the basket button
- **THEN** the run with the stand-in is wrong
