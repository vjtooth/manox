# Design: M4 — macOS

## Context

All OS-specific code already sits in `platform/` behind `#[cfg]` (M0–M3), and the macOS paths compile but were never run. The dev machine is Windows. A macOS build cannot be cross-compiled from Windows, so runtime verification needs a Mac (macOS 14+, Apple Silicon or Intel), and compile checks run in CI.

## Goals / Non-Goals

**Goals:**
- Feature parity on macOS for M0–M3.
- Permission problems never fail silently.

**Non-Goals:**
- No signing or notarisation. That comes in M5, or later.
- No App Store sandbox. Manox spawns CLIs and must stay outside the sandbox.

## Decisions

1. **Microphone permission.** Add `NSMicrophoneUsageDescription` to `Info.plist`. A small script puts the binary, `Info.plist` and `icons/icon.icns` into `Manox.app`. Read the status with `AVCaptureDevice.authorizationStatus(for: .audio)` through `objc2-av-foundation`. Opening a `cpal` input stream triggers the prompt. "Denied" maps to the error phase. On Windows, read `HKCU\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone\Value` (`Deny` means denied), plus the `NonPackaged` subkey for desktop apps.
2. **DeskDive permissions.** Ask DeskDive itself with `deskdive doctor --json` (or `self-check`), which already checks capture and input on its platform. Parse the accessibility and screen-capture entries. This avoids duplicating TCC logic, and DeskDive's view is the one that counts because it is the process that needs the access. If `doctor --json` does not expose those fields, fall back to `CGPreflightScreenCaptureAccess` and `AXIsProcessTrusted`. Note that those report Manox's own access, not DeskDive's. Task 2.1 decides which source is used.
3. **Settings deep links.** macOS uses `x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone` / `Privacy_ScreenCapture` / `Privacy_Accessibility` through `open`. Windows uses `ms-settings:privacy-microphone` through `Start-Process`. Both go through `platform::open_url`.
4. **Menu bar app.** Set `LSUIElement=true` and `ActivationPolicy::Accessory` at runtime. For the capsule, set `NSWindowCollectionBehavior` `canJoinAllSpaces | fullScreenAuxiliary` and a window level above floating, through the overlay options of Rune, or its native window handle where no option exists. Rune overlays are transparent without a private API. Measure idle RAM and check the capsule over a full-screen app first: Rune has not run on macOS in Manox yet, and there it draws the capsule on the GPU.
5. **Hotkey defaults** are per-OS in `settings.rs` defaults: Ctrl+Alt+Space on Windows, Ctrl+Option+Space on macOS (Cmd+Space is Spotlight).
6. **CI.** A GitHub Actions matrix of `windows-latest` and `macos-latest` runs `cargo clippy --all-targets -- -D warnings`, `cargo test` and `cargo build --release`. Tests that need real devices or CLIs stay `#[ignore]`.

## Risks / Trade-offs

- [No Mac available to the orchestrated build] → The CI covers compilation and unit tests. Tasks marked "on Mac" are done by the user, or by an agent on a Mac running `agent-desktop` (macOS AX). The change is not archived until they pass.
- [An unsigned Manox loses TCC grants on every rebuild (ad-hoc signature changes)] → Sign dev builds with a stable self-signed identity, or accept re-granting during M4. Record the choice in LOG.
- [Processes spawned by Manox inherit Manox's TCC context ("responsible process")] → DeskDive launched by the worker may be attributed to Manox or to Terminal. Task 2.1 checks which app must hold Screen Recording, and the guidance text follows the finding.
