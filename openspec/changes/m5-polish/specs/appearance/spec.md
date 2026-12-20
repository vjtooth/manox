# Spec Delta

## Purpose

Let the user pick how Manox looks and where the capsule sits, so it fits their desktop and stays out of the way.

## ADDED Requirements

### Requirement: Theme
Settings SHALL offer the themes "Системная" (default, follows the OS), "Светлая" and "Тёмная". A change SHALL apply to the capsule and the panel at once, and persist.

#### Scenario: Switch to dark
- **WHEN** the user selects "Тёмная"
- **THEN** the capsule and the panel switch to the dark theme without a restart

#### Scenario: Follow the OS
- **WHEN** the theme is "Системная" and the OS switches from light to dark
- **THEN** Manox switches to dark

### Requirement: Readable in every theme
Text and state accents in every theme SHALL meet a WCAG 2.1 AA contrast of at least 4.5:1 for text against its background.

#### Scenario: Contrast check
- **WHEN** the capsule shows the error phase in the light theme
- **THEN** the error text contrast against the capsule background is at least 4.5:1

### Requirement: Capsule position
Settings SHALL offer the capsule positions "Внизу по центру" (default) and "Вверху по центру". A change SHALL move the capsule at once, and persist.

#### Scenario: Move to top
- **WHEN** the user selects "Вверху по центру"
- **THEN** the capsule moves to the top centre of the primary display's work area
