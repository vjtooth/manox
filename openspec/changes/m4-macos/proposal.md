# Proposal: M4 — macOS

> 2026-12-27: Manox no longer uses DeskDive; it has its own hands (`m2-hands`, design decision 11). This plan still names DeskDive. Revise it before starting.

## Why

PRD goal 5 requires Windows 11 and macOS 14+ from one codebase. M0–M3 kept the macOS branches compiling behind `#[cfg]`, but nothing has run on a Mac. macOS adds permission gates (microphone, and Accessibility and Screen Recording for DeskDive) that block Manox silently unless it detects them and guides the user. This is change 5 of 6. It requires `m3-worker-choice` to be archived and needs a Mac running macOS 14+ to verify.

## What Changes

- Make every earlier capability work on macOS:
  - keychain (Keychain Services);
  - process-group kill;
  - `open -a` launching;
  - the Claude `Bash(open:*)` tool;
  - TextEdit in the self-test;
  - the Option-based hotkey.
- Detect permissions and guide the user: microphone for Manox; Accessibility and Screen Recording for DeskDive. Also guide the Windows microphone privacy switch, which is the same pattern.
- macOS app behaviour: a menu bar icon, no Dock icon, and the capsule visible on all Spaces and above full-screen apps.
- A CI build for both OSes (compile, test and clippy) so that macOS regressions show up without a Mac at hand.

## Capabilities

### New Capabilities
- `platform-permissions`: detecting missing OS permissions that Manox and DeskDive need, and guiding the user to grant them.

### Modified Capabilities
- `app-shell`: adds macOS menu-bar-only behaviour and capsule visibility across Spaces.
- `diagnostics`: adds the permission checks.

## Impact

- Code: `platform/macos.rs` filled in, `Info.plist` keys (`NSMicrophoneUsageDescription`, `LSUIElement`), and a script that builds `Manox.app` from the release binary.
- New: `.github/workflows/build.yml` (windows-latest plus macos-latest: `cargo test`, `clippy`, `cargo build --release`).
- Verification needs a physical Mac. The Windows dev machine can only run CI.
- Docs: ARCHITECTURE (macOS notes), LOG.
