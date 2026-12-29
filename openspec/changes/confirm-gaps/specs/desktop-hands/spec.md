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
Manox SHALL ask for a change, a switch or an agreement whose name tells of an account, a password, a payment, a subscription, terms, or who gets access (members, keys, tokens, forwarding). On a page whose address tells of keys, tokens, members or forwarding it SHALL ask for every change, and for Enter on a choice, a slider or in a text field that is no search. A key that chooses another value in such a list SHALL ask too.

#### Scenario: New key
- **WHEN** the worker presses "Add" on the page of SSH keys of a site
- **THEN** Manox asks

#### Scenario: Enter on a choice of access
- **WHEN** the worker sends Enter to a radio button or a slider with a neutral name on a page of members or tokens
- **THEN** Manox asks

#### Scenario: Enter in a field on such a page
- **WHEN** the worker sends Enter to a text field, or writes a line break into it, on a page of members or tokens
- **THEN** Manox asks

#### Scenario: Search on such a page
- **WHEN** the worker sends Enter to a search field on a page of members or tokens
- **THEN** Manox asks nothing

#### Scenario: Search that also invites
- **WHEN** the worker sends Enter to the field "Search or invite by email" on a page of members
- **THEN** Manox asks

#### Scenario: Plain choice on such a page
- **WHEN** the worker presses a radio button with a neutral name on a page of members or tokens
- **THEN** Manox asks nothing
