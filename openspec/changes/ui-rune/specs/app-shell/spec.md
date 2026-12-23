# Spec Delta

## MODIFIED Requirements

### Requirement: Idle footprint
With the panel hidden and nothing running, Manox (all of its processes together) SHALL use less than 60 MB RAM after a start and less than 100 MB RAM after the panel was opened and closed, and less than 1 % CPU averaged over 60 s on the reference machine.

#### Scenario: Idle measurement
- **WHEN** Manox has started and been idle with the panel never opened for 60 s
- **THEN** the summed working set of the Manox process tree is below 60 MB
- **AND** its average CPU over the next 60 s is below 1 %

#### Scenario: Idle after using the panel
- **WHEN** the panel was opened and closed and Manox has then been idle for 60 s
- **THEN** the summed working set of the Manox process tree is below 100 MB
- **AND** its average CPU over the next 60 s is below 1 %

## ADDED Requirements

### Requirement: No web runtime
Manox SHALL run without a web runtime. It SHALL NOT need WebView2 to be installed, and SHALL NOT start browser processes.

#### Scenario: Process tree with the panel open
- **WHEN** Manox runs with the capsule and the panel visible
- **THEN** its process tree contains no browser or webview process

### Requirement: Upgrade keeps user data
A version with the new UI SHALL use the keys and the `settings.json` stored by earlier versions without any action by the user.

#### Scenario: First start after the upgrade
- **WHEN** a user with a stored Gemini key, a changed hotkey and given consent starts the new version
- **THEN** Settings shows "Ключ сохранён" and the changed hotkey works
- **AND** no consent dialog is shown
