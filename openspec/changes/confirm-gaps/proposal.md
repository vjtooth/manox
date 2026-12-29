# Proposal: Enter on pages with consequences

## Why

The hands ask before what is hard to undo. In some places Enter let such an action pass without a question. That is to be closed without new questions in ordinary work.

## What Changes

- **Enter on a checkbox, a choice, a switch or a slider asks on a checkout, payment or sign-in page.** There Enter can submit the whole form. A press on the same control only switches it and stays silent, and so does Enter on ordinary pages.
- **On a page that manages access**, such as members or tokens, Enter on these controls asks too, and so does Enter in a text field that is no search. Checkboxes and switches already asked there. Added on 2026-12-29 after two reviews, decided by the owner.

Moved out on 2026-12-29, decided by the owner: programs in the Start menu and the Windows search. The planned rule needs entries that tell whether they are an app, a document or a setting. A look at a real desktop could not confirm that, and without it documents and settings would ask. It gets a change of its own (ROADMAP).

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-hands`: "Checkout and sign-in pages" and "Accounts and access" cover Enter on controls that a press only switches; the second also covers Enter in a text field.

## Impact

- `src/hands.rs`: `question` and tests. No new dependency.
- Tests of `src/files.rs` and `src/platform/macos.rs` that failed on macOS, and an unused constant there.
- Docs: `ARCHITECTURE.md`, `ROADMAP.md`, `LOG.md`. `PRD.md` and `README.md` do not describe these rules and stay.
- Windows now; on macOS the same shared code holds once M4 brings the hands there.
