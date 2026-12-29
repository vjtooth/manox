# Proposal: two gaps in the questions of the hands

## Why

The hands ask before what is hard to undo. In two places the code lets such an action pass without a question. Both are to be closed before the repository may become public, and without new questions in ordinary work.

## What Changes

- **Enter on a checkbox, a choice, a switch or a slider asks on a checkout, payment or sign-in page.** There Enter can submit the whole form. A press on the same control only switches it and stays silent, and so does Enter on ordinary pages.
- **The same holds for Enter on a radio button or a slider on a page that manages access**, such as members or tokens. Checkboxes and switches already ask there. Added on 2026-12-29 after a review of the first part, decided by the owner.
- **An unknown program asks in the Start menu and the Windows search, as it does in Explorer.** Installed apps, documents, folders, settings and web results stay silent.
- In the same windows a terminal is recognised by the title of its search result. Today the longer name of a real result can hide it from the check.

Checked in the code of `761e58d`:

| Gap | State |
|---|---|
| Enter on a checkbox or radio button | Real, as described. Switches and some sliders have it too. |
| Programs in the search | Real, but Explorer's rule cannot be copied: these windows get no file type, so every installed app would ask. A list of the installed apps is needed. `shellexperiencehost` shows notifications and quick settings, not files, so it is left out. |

The second gap can be reached only while the Start menu or the search is open: the hands do not list these windows otherwise, have no Windows key and do not touch the taskbar.

Not in this change: other kinds of controls, new words for checkouts, `open_app`, and the rule for sites in a job with text from the web.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-hands`: "Checkout and sign-in pages" and "Accounts and access" cover Enter on controls that a press only switches; a new requirement covers programs in the Start menu and the search.

## Impact

- `src/hands.rs`: `question`, `press_asks`, `file_runs`, one small function for the name of a search result, and tests.
- `src/platform/windows/hands.rs`: the types for the Start windows and the list of installed apps. `Cargo.toml`: the feature `Win32_UI_Shell` (and what it needs) of the `windows` crate, which is already used. No new dependency.
- `src/i18n.rs`: words for results that are settings or web pages.
- Docs: `ARCHITECTURE.md`, `ROADMAP.md`, `LOG.md`. `PRD.md` and `README.md` do not describe these rules and stay.
- Estimate: about 100 lines of code and 100 lines of tests.
- Windows: both. macOS: the first rule is shared code and holds once M4 brings the hands there; the second is for Windows only.
