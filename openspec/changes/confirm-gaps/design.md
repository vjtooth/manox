# Design

## Context

See `proposal.md` for the reasons. In `src/hands.rs`, `question` decides per action. For Enter outside of text fields it uses `press_asks`, as if Enter were a press. That function lets a checkbox, a radio button and a switch on a checkout or sign-in page pass as a choice. That is right for a press. For Enter it is not: a browser can submit the form around the control.

Other ways to the same effect were checked: a line break in a text field uses the same rule as Enter there; a checkbox takes no text; there is no key for Space; arrow keys, Tab and Escape do not submit.

## Goals / Non-Goals

**Goals:** close the gap in the existing function; no new question for switches, carts and ordinary pages.

**Non-Goals:** a general model of what Enter does on a page; recognising more checkouts; the Start menu and the search.

## Decisions

### 1. Enter is judged in `question`, not in `press_asks`

`last_page` (a checkout, a payment or a sign-in, but not the browser itself) is the condition that Enter in a text field already used. Enter on a checkbox, a radio button, a slider or a switch now asks under it too.

It stands before the names are looked at. `press_asks` returns early for names such as "No thanks", which is right for a button and wrong for a radio button in a form.

Sliders are included because the role also stands for number fields, where Enter submits too.

*Alternative:* a flag for `press_asks`. Rejected: one more parameter, and the early return stays in the way.

### 2. Pages that manage access count the same

`access_page` joins `last_page` for these controls and for text fields. Search fields are left out: such pages often have one for the list of members, and Enter there only searches. A name that also speaks of adding or inviting is no mere search and asks.

## What cannot be told apart

- Whether Enter on such a control would really submit. A page can prevent it, and some switches are plain buttons, which Enter only presses. All of them ask on these pages. The worker can press instead.
- Whether a press on a checkbox makes the page send something by itself. It stays silent, as before.
- A page whose address says nothing of a checkout, a sign-in or access. Known limit of the rule for these pages.

## Risks / Trade-offs

- [More questions on pages that manage access] → Every text field but a search asks with Enter there, also one with a harmless name. Accepted by the owner.
- [`web-search` also has a delta for `desktop-hands`] → It changes other requirements, so the order of archiving does not matter.
