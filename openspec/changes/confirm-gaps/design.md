# Design

## Context

See `proposal.md` for the reasons. State of the code at `761e58d`, `src/hands.rs`:

- `question` decides per action. For Enter outside of text fields it uses `press_asks` (line 588), as if Enter were a press.
- `press_asks` treats a checkbox, a radio button and a switch on a checkout or sign-in page (`last_page`) as a choice and lets it pass. That is right for a press. For Enter it is not: a browser can submit the form around the control.
- `file_runs` judges a file by the type Explorer tells. `press_asks` calls it only if the window is Explorer's (line 614). `file_types` is filled only there too (`src/platform/windows/hands.rs`, `target`).
- An existing test wants "Notepad" in the search to stay silent.

All ways to the same effect:

| Way | Enter gap | Start gap |
|---|---|---|
| Press | Only switches; stays silent | **Open** |
| Enter on the control | **Open** | **Open** for an entry of a list; other controls already ask |
| "Open" for the selected entry | – | **Open** |
| Enter or a line break in a text field | Already asks | Already asks |
| Line break written to a checkbox | Not possible, it takes no text | – |
| Space | No such key | No such key |
| Arrow keys, Tab, Escape | Do not submit | Do not start |
| `open_app` | – | Another way: names of apps only, no search results |

## Goals / Non-Goals

**Goals:** close both gaps in the existing functions; no new question for installed apps, switches, carts and ordinary pages.

**Non-Goals:** a general model of what Enter does on a page; recognising more checkouts; a check of signatures or publishers.

## Decisions

### 1. Enter is judged in `question`, not in `press_asks`

`question` gets `last_page = !own && any address pays or signs`, the condition that Enter in a text field already uses (`sends`), and both use it. In the arm for Enter outside of text fields: ask if `last_page` and the control is a checkbox, a radio button, a slider or a switch (`t.toggle`).

It has to stand before the names are looked at. `press_asks` returns early for names such as "No thanks", which is right for a button and wrong for a radio button in a form.

Sliders are included because the role also stands for number fields, where Enter submits too. Today they ask unless their name speaks of delivery or saving.

Pages that manage access (`gives_access`) count like `last_page` here, but not for Enter in a text field, which stays as it is.

*Alternative:* a flag for `press_asks`. Rejected: one more parameter, and the early return stays in the way.

### 2. An installed app is told by the list of apps

Explorer's rule alone would ask for every app: without a type, a name without an ending asks, and the type "App" is one of a program. So an entry whose name is in the system's own list of apps (`shell:AppsFolder`, the source of "All apps") counts as installed.

The list is read when the hands act on an entry in these windows, not in the background and not cached. Measured with the code in a debug build: 0.2 to 0.6 s for a few hundred entries. If it cannot be read, everything counts as unknown and asks.

*Alternatives:*
- Only the label "App" of the result: an unknown program can probably have the same label.
- Asking for every start: the owner does not want that.
- Resolving the entry to its file: the window does not tell it.

### 3. The type goes the way of Explorer's types

- A pure function in `hands.rs` splits the name of an entry, read from the end: `<title>, <kind>, <hint>`. Reading from the end keeps a comma in the title from forging a kind. A name of fewer than three parts is all title.
- The Windows backend fills `file_types` for `searchhost`, `searchapp` and `startmenuexperiencehost`: a constant `INSTALLED` if the title is in the list, otherwise the kind, or empty. For an entry of a list it is the type of that entry alone, because Enter there opens only that one. For other controls it is that of the selected entries.
- `press_asks`: in these windows an entry asks if its type is not `INSTALLED`, not a setting or web result, and `file_runs` says so. Otherwise the existing checks go on with the title instead of the whole name. That also brings back the check for terminals, which skips names of more than five words. "Open" (`opens_files`) covers these windows as well as Explorer.
- `Target::same` already compares `file_types`, so a changed entry after a yes is noticed.

`shellexperiencehost` stays out: with the rule, every notification would ask.

### 4. The form of the names is checked before the code

The form `<title>, <kind>, <hint>` comes from public logs of other people's tools (for example "Notepad, Desktop app, Press right to switch preview"), not from this PC. Task 1.1 reads it once on Russian Windows, with the consent of the owner. It writes down only the form, the labels and the roles, no names of files. If it differs so much that decision 3 does not work, the work on the second gap stops and the plan is revised. The first gap does not depend on it.

### 5. Windows and macOS

Decision 1 is shared code. macOS has no hands before M4, so nothing changes there now; its unit tests run in CI. Decisions 2 and 3 are for Windows. When M4 plans the hands, it needs an answer for Spotlight and the app overview of macOS.

## What cannot be told apart

- Whether Enter on such a control would really submit. A page can prevent it, and some switches are plain buttons, which Enter only presses. All of them ask on these pages. The worker can press instead, without a question.
- Whether a press on a checkbox makes the page send something by itself. It stays silent, as now.
- A checkout whose address says nothing of it. Known limit of the rule for these pages.
- Two programs with the same name in the Start menu or the search.
- An app from the Start menu that the user installed, and one that some other program has put there.
- A harmless entry that does not tell its kind, such as a recent document with a hidden ending or a group of apps. It asks. Task 1.1 shows how often that happens.

## Risks / Trade-offs

- [New needless questions in the Start menu] → Tests for each silent case; task 1.1 before the code; the owner tries it (4.2).
- [Labels in other languages or versions of Windows] → Words in Russian, English and German. An unknown label asks. Installed apps do not depend on the label, only on the title.
- [Up to about 0.6 s more for an action in these windows] → Only there. Measured again with the real code (3.1).
- [Other changes in work] → As of 2026-12-29 neither `folder-info` nor `live-scenarios` changes `src/hands.rs` or the Windows backend of the hands. `folder-info` changes `src/i18n.rs`, `Cargo.toml` (the line of `windows-sys`; this change needs the one of `windows`) and the docs; `live-scenarios` changes the docs and judges needless questions of a build. Expected conflicts: the end of `LOG.md`, perhaps `ARCHITECTURE.md`, `ROADMAP.md` and `Cargo.toml`, all small. Start from the newest `main`.
- [`web-search` also has a delta for `desktop-hands`] → It changes other requirements, so the order of archiving does not matter.
