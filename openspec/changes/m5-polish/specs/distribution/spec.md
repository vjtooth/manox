# Spec Delta

## Purpose

Ship Manox as normal installable packages for Windows and macOS that stay small, show their version, and make their external dependencies clear.

## ADDED Requirements

### Requirement: Windows installer
Manox SHALL ship as a per-user NSIS installer (`.exe`) for Windows 11 x64 that installs without admin rights. It SHALL NOT need or install a web runtime.

#### Scenario: Install without admin
- **WHEN** a standard user runs the installer
- **THEN** Manox installs into the user profile and starts from the Start menu

### Requirement: macOS package
Manox SHALL ship as a universal (arm64 + x86_64) `.dmg` for macOS 14+.

#### Scenario: Drag install
- **WHEN** the user opens the dmg and drags Manox to Applications
- **THEN** Manox starts from Applications on both Apple Silicon and Intel

### Requirement: Installer size
Each installer file SHALL be smaller than 15 MB.

#### Scenario: Size check
- **WHEN** release bundles are built
- **THEN** both the Windows `.exe` installer and the macOS `.dmg` are below 15 MB

### Requirement: Licence notices
Both packages SHALL contain the files of `licenses/`, the notices of code that Manox has adapted.

#### Scenario: Notice shipped
- **WHEN** Manox is installed
- **THEN** `freefall-MIT.txt` is among the installed files

### Requirement: Visible version
Settings SHALL show the app version (semantic version), and `manox --version` SHALL print it.

#### Scenario: Version shown
- **WHEN** the user opens Settings
- **THEN** the version, for example "Manox 1.0.0", is visible

### Requirement: External dependencies not bundled
Installers SHALL NOT include DeskDive, Claude Code or Codex. When DeskDive is missing, the panel SHALL show a notice with a link to DeskDive's install instructions.

#### Scenario: Fresh machine
- **WHEN** Manox runs on a machine without DeskDive
- **THEN** the panel shows that DeskDive is required, with a link to its install page

### Requirement: Uninstall
Uninstalling SHALL remove the app files. Settings and keychain entries SHALL remain, so a reinstall keeps them. The Settings tab SHALL say that keys are removed with "Удалить".

#### Scenario: Reinstall keeps keys
- **WHEN** the user uninstalls and reinstalls Manox
- **THEN** the stored keys and settings are still present
