# Tasks

One pull request. Start only after the owner has approved the plan, from the newest `main`. One cargo build at a time on this PC. Each new rule starts with its test, which must fail before the code. Tests for cases that stay silent pass before and after; they guard against needless questions.

## 1. Names in the Start menu

- [ ] 1.1 With the consent of the owner and while they have the search and the Start menu open, read both windows once, read only: role, form of the name, labels of an app, a document, a folder, a setting, a web result and a file that is no installed app, whether the selected entry is reported, and what "Open" and groups of apps are. Verify: a table of forms and labels in `design.md`, without names of files. If decision 3 does not fit, stop group 3 and report.

## 2. Enter on a payment or sign-in page

- [x] 2.1 Add the test `hands_ask_before_enter_on_a_choice_that_submits`: Enter on a checkbox, a radio button, a slider and a switch asks on a checkout, a payment and a sign-in page and in a payment frame, with the names "Gift", "Delivery", "No thanks" and none. Verify: it fails on the old code for the missing question.
- [x] 2.2 Add the silent cases: a press on the checkbox "Gift", the choice "Express" and a switch on the same pages; Enter on them in a cart, a list of products and an ordinary page; Tab and arrow keys on "Express" at a checkout. Verify: they pass on the old code.
- [x] 2.3 Change `question` (design, decision 1). Verify: 2.1 and 2.2 pass, and `hands_ask_seldom_in_real_tasks` passes unchanged.
- [x] 2.4 Update the bullet about checkout pages under "Questions" in `docs/ARCHITECTURE.md`. Verify: it names Enter on these controls and says that a press stays silent.
- [x] 2.5 Pages that manage access: extend the test of 2.1 with Enter on a radio button and a slider with a neutral name on pages of members and tokens, and the silent cases with a press on the radio button there. Then extend the condition of 2.3. Verify: the test fails before the change and passes after it; `docs/ARCHITECTURE.md` names these pages.

## 3. Programs in the Start menu and the search

- [ ] 3.1 Read the installed apps in `src/platform/windows/hands.rs` and fill `file_types` for the three windows (design, decisions 2 and 3). Verify: a Windows test reads a list that is not empty; the measured time stands in the log entry.
- [ ] 3.2 Add tests for the split of a name: three parts, a comma in the title, one part, an empty name. Verify: they pass.
- [ ] 3.3 Add the test `hands_ask_before_an_unknown_program_in_the_search`: in all three windows a press and Enter on an unknown program, "Open" with it selected, an entry without a kind, and PowerShell under its full result name ask. Verify: it fails on the old rule for the missing question.
- [ ] 3.4 Add the silent cases, with the labels of 1.1 in Russian, English and German: an installed app by press, Enter and "Open"; a document; a folder; a setting; a web result; in `shellexperiencehost` a notification and a switch. In `hands_ask_before_starting_a_file` give "Notepad" the type of an installed app. Verify: they pass with 3.5.
- [ ] 3.5 Change `press_asks` and `file_runs`, and add the words for settings and web results to `src/i18n.rs`. Verify: 3.3, 3.4 and all other tests of the hands pass, those for Explorer unchanged.
- [ ] 3.6 Update "Questions" in `docs/ARCHITECTURE.md` with the rule for these windows and its limits. Verify: it agrees with the spec.

## 4. Whole change

- [ ] 4.1 Run the full local CI once: `cargo fmt --check`, clippy, `cargo test`, build, `openspec validate --all --strict`. Add the entry to `docs/LOG.md` with what was requested, what shipped, how it was verified and what was not checked. Verify: all steps pass and their results stand in the pull request.
- [ ] 4.2 Add to `docs/ROADMAP.md` what the owner tries at the real app: an installed app from the search opens without a question, a program that is not installed asks, and a checkbox on a checkout page is switched without a question. No order is placed. Verify: the item is there; its result goes to the log.
