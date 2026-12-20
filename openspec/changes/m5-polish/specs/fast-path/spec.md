# Spec Delta

## Purpose

Make the most common request, "open app X", feel instant by launching the app directly from the talker, without starting a worker.

## ADDED Requirements

### Requirement: open_app tool
The talker SHALL offer the model the tool `open_app(name)`. The model SHALL be instructed to use it for requests that only open an application.

#### Scenario: Open Notepad by voice
- **WHEN** the user says "Открой Блокнот"
- **THEN** the talker calls `open_app` (not `delegate_task`) and Notepad opens

### Requirement: Fast launch latency
An app opened through `open_app` SHALL start within 1 s of the end of the user's speech (median of 10 runs on the reference machine).

#### Scenario: Latency measurement
- **WHEN** "Открой Блокнот" is asked 10 times in push-to-talk mode
- **THEN** the median time from hotkey release to the Notepad window appearing is at most 1 s

### Requirement: App resolution
Manox SHALL resolve `name` case-insensitively against installed apps. On Windows that means the Start menu entries for all users and the current user. On macOS it means `/Applications`, `~/Applications` and `/System/Applications`. Manox SHALL prefer an exact match over a prefix or substring match.

#### Scenario: Exact over partial
- **WHEN** both "Chrome" and "Chrome Remote Desktop" are installed and `open_app("chrome")` is called
- **THEN** Chrome is launched

### Requirement: Unknown app falls back
When no installed app matches, `open_app` SHALL return `{status: "not_found"}`, and the talker SHALL delegate the request to the worker instead.

#### Scenario: Not installed
- **WHEN** the user asks to open an app that is not installed
- **THEN** the talker delegates the request as a job, instead of failing silently

### Requirement: Launched window comes to front
An app launched through `open_app` SHALL be launched through the OS shell, so that its window comes to the foreground.

#### Scenario: Foreground
- **WHEN** Notepad is launched through `open_app` while the panel is focused
- **THEN** the Notepad window is in the foreground

### Requirement: Fast path does not touch the running job
Calling `open_app` SHALL NOT cancel or change a running job.

#### Scenario: Open during a job
- **WHEN** a job runs and the user asks to open Calculator
- **THEN** Calculator opens and the job keeps running
