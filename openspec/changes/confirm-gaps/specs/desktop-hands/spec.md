# Spec Delta

## MODIFIED Requirements

### Requirement: Checkout and sign-in pages
On a page or frame whose address tells of a checkout, a payment or a sign-in, Manox SHALL ask for a button that has no name or an unknown one, and for Enter on a checkbox, a choice, a switch or a slider. At a checkout the choice of delivery and payment, saving an address, "Back" and "Next" SHALL NOT ask when pressed, unless the name also orders or pays. At a sign-in or a payment service "Continue" SHALL ask. Going to the checkout SHALL NOT ask.

#### Scenario: Order
- **WHEN** the worker goes to the checkout, chooses delivery and payment, presses "Continue" and then "Buy now"
- **THEN** Manox asks once, for "Buy now"

#### Scenario: Unknown button at the checkout
- **WHEN** the worker presses a button without a name on a checkout page
- **THEN** Manox asks

#### Scenario: OK of a payment
- **WHEN** the worker presses "OK" at a checkout
- **THEN** Manox asks

#### Scenario: Enter on a checkbox at a payment
- **WHEN** the worker sends Enter to a checkbox or a radio button on a payment page, whatever its name
- **THEN** Manox asks

#### Scenario: Enter on a checkbox at a sign-in
- **WHEN** the worker sends Enter to the checkbox "Remember me" on a sign-in page
- **THEN** Manox asks

#### Scenario: Enter in the frame of a payment service
- **WHEN** the worker sends Enter to a checkbox in a payment frame inside a page of a shop
- **THEN** Manox asks

#### Scenario: Plain switching at a payment
- **WHEN** the worker presses the checkbox "Gift" or the choice "Express" on a payment page
- **THEN** Manox asks nothing

#### Scenario: Enter on a checkbox elsewhere
- **WHEN** the worker sends Enter to the checkbox "Gift" in a shopping cart, or to a filter in a list of products
- **THEN** Manox asks nothing

### Requirement: Accounts and access
Manox SHALL ask for a change, a switch or an agreement whose name tells of an account, a password, a payment, a subscription, terms, or who gets access (members, keys, tokens, forwarding). On a page whose address tells of keys, tokens, members or forwarding it SHALL ask for every change, and for Enter on a choice or a slider, whatever its name. A key that chooses another value in such a list SHALL ask too.

#### Scenario: New key
- **WHEN** the worker presses "Add" on the page of SSH keys of a site
- **THEN** Manox asks

#### Scenario: Enter on a choice of access
- **WHEN** the worker sends Enter to a radio button or a slider with a neutral name on a page of members or tokens
- **THEN** Manox asks

#### Scenario: Plain choice on such a page
- **WHEN** the worker presses a radio button with a neutral name on a page of members or tokens
- **THEN** Manox asks nothing

## ADDED Requirements

### Requirement: Programs in the Start menu and the search
In the Start menu and the Windows search Manox SHALL ask before it opens an entry that can run code, by the rule for files in Explorer, also with Enter or "Open". An entry with the name of an installed app SHALL count as ordinary. Settings and web results SHALL NOT ask. If the installed apps cannot be read, none SHALL count as installed. Terminals SHALL ask, also when installed.

#### Scenario: Unknown program
- **WHEN** the search shows a program that is not among the installed apps, and the worker presses it or sends Enter to it
- **THEN** Manox asks

#### Scenario: Unknown program through "Open"
- **WHEN** such a program is selected in the search, and the worker presses "Open" next to it
- **THEN** Manox asks

#### Scenario: Installed app
- **WHEN** the worker presses Notepad or another installed app in the Start menu or the search
- **THEN** Manox asks nothing

#### Scenario: Document or folder
- **WHEN** the search tells that a result is a document or a folder, and the worker opens it
- **THEN** Manox asks nothing

#### Scenario: Setting or web result
- **WHEN** the worker opens a Windows setting or a web result from the search
- **THEN** Manox asks nothing

#### Scenario: Terminal
- **WHEN** the worker presses the search result for PowerShell
- **THEN** Manox asks

#### Scenario: Notifications and quick settings
- **WHEN** the worker presses an ordinary entry in the notifications or a switch in the quick settings
- **THEN** Manox asks nothing

### Requirement: Accepted limits of the Start menu and the search
The hands SHALL work within these limits, which are accepted for v1: these windows tell a name, not the file behind it, so a program with the name of an installed app, or with an entry of its own in the Start menu, counts as installed; and an entry whose kind is not told asks, even if it is harmless.

#### Scenario: Entry without a kind
- **WHEN** an entry is not among the installed apps, has no ending and does not tell its kind
- **THEN** Manox asks
