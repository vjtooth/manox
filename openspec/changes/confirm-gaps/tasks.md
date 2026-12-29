# Tasks

One pull request. Start only after the owner has approved the plan, from the newest `main`. One cargo build at a time on this PC. Each new rule starts with its test, which must fail before the code. Tests for cases that stay silent pass before and after; they guard against needless questions.

## 1. Enter on a payment or sign-in page

- [x] 1.1 Add the test `hands_ask_before_enter_on_a_choice_that_submits`: Enter on a checkbox, a radio button, a slider and a switch asks on a checkout, a payment and a sign-in page and in a payment frame, with the names "Gift", "Delivery", "No thanks" and none. Verify: it fails on the old code for the missing question.
- [x] 1.2 Add the silent cases: a press on the checkbox "Gift", the choice "Express" and a switch on the same pages; Enter on them in a cart, a list of products and an ordinary page; Tab and arrow keys on "Express" at a checkout. Verify: they pass on the old code.
- [x] 1.3 Change `question` (design, decision 1). Verify: 1.1 and 1.2 pass, and `hands_ask_seldom_in_real_tasks` passes unchanged.
- [x] 1.4 Update the bullet about checkout pages under "Questions" in `docs/ARCHITECTURE.md`. Verify: it names Enter on these controls and says that a press stays silent.
- [x] 1.5 Pages that manage access: extend the test of 1.1 with Enter on a radio button and a slider with a neutral name on pages of members and tokens, and the silent cases with a press on the radio button there. Then extend the condition of 1.3. Verify: the test fails before the change and passes after it; `docs/ARCHITECTURE.md` names these pages.
- [x] 1.6 Enter and a line break in a text field on a page that manages access; a search field stays silent. Verify: the test fails before the change and passes after it.

## 2. macOS and the whole change

- [x] 2.1 Correct the constant and the five tests that failed on macOS. Verify: the macOS job on GitHub.
- [x] 2.2 Add the entry to `docs/LOG.md` and what the owner tries, together with the open part about the Start menu, to `docs/ROADMAP.md`. Verify: all GitHub checks pass on the last commit.
