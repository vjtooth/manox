# Spec Delta

## Purpose

Let an agent or CI check every visible state of Manox without a display, a microphone, a key or a network, by rendering it to an image and dumping its element tree.

## ADDED Requirements

### Requirement: Named UI scenes
A development build of Manox SHALL provide a named scene for every capsule phase and for every panel tab, prompt and error state. A scene SHALL use fixed sample data and SHALL NOT read the keychain or settings, open an audio device or connect to the network.

#### Scenario: List the scenes
- **WHEN** a developer asks a development build for its scenes
- **THEN** it prints the names of all scenes and exits without opening a window

#### Scenario: Machine with a stored key
- **WHEN** a scene is rendered on a machine that has a Gemini key stored
- **THEN** the key is not read, and no session, audio stream or tray icon is opened

### Requirement: Headless image and element tree
For each scene, a development build SHALL write a PNG image and a JSON element tree with roles, accessible names and rectangles, without opening a window.

#### Scenario: Render the listening capsule
- **WHEN** the scene for the listening capsule is rendered headless
- **THEN** the PNG shows the expanded capsule with the waveform
- **AND** the element tree contains the accessible name "Manox: слушаю"

### Requirement: UI check in CI
CI SHALL render every scene on Windows for each pull request and keep the images as a build artifact. It SHALL fail when a scene does not render, when an interactive control has no accessible name, or when text is cut off or lies outside its window.

#### Scenario: Button without a name
- **WHEN** a pull request adds an icon-only button without an accessible name
- **THEN** the UI check fails and names the scene and the element

#### Scenario: Reviewing a visual change
- **WHEN** the UI check finishes
- **THEN** the reviewer can download the PNG of every scene from the CI run

### Requirement: No render tooling in release builds
The release build SHALL NOT accept the headless render or input-script options.

#### Scenario: Release binary
- **WHEN** the release `manox` is started with a headless render option
- **THEN** it writes no image or element tree
