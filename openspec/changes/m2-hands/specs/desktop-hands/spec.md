# Spec Delta

## Purpose

Manox's own control of desktop apps: it reads windows and works in them in the background, and asks the user before a risky action.

## ADDED Requirements

### Requirement: Work in the background
The hands SHALL read a window and press, fill, scroll and send keys to its controls without moving the pointer. The window that was in front before an action SHALL be in front after it. Input by the user SHALL NOT stop a job.

#### Scenario: Window behind another one
- **WHEN** the worker fills in a field of a browser window that is behind the user's window
- **THEN** the field has the text, the user's window is in front, and the pointer has not moved

#### Scenario: Changed window
- **WHEN** a control is gone or has another name than the worker saw
- **THEN** nothing is pressed, and the worker is told to look again

### Requirement: Permission for risky actions
Manox SHALL decide from the live control, not from the worker's words, whether a press needs permission. It SHALL ask every time for a name that tells of a consequence (buy, pay, subscribe, send, publish, delete, accept), a missing name, a program file, the desktop shell, the browser itself, and a choice in the system settings. The question SHALL name the site, or the window and its program. After a yes the press SHALL happen only on an unchanged control.

#### Scenario: Allowed
- **WHEN** the worker presses "Delete" and the user presses "Разрешить"
- **THEN** the button is pressed and the job goes on

#### Scenario: Refused
- **WHEN** the user presses "Нет"
- **THEN** the action does not happen, the job can only look from then on, and its result says what was not done

#### Scenario: No answer
- **WHEN** the user does not answer within 60 s, or the question cannot reach the user
- **THEN** it counts as "Нет"

#### Scenario: Click already on its way
- **WHEN** a press on "Разрешить" arrives within 500 ms after the question appeared
- **THEN** it does not count

#### Scenario: Answer to an old question
- **WHEN** a press on "Разрешить" belongs to a question that is no longer open
- **THEN** the open question stays unanswered

#### Scenario: Downloaded file
- **WHEN** the worker presses a file in the downloads of a browser
- **THEN** Manox asks

### Requirement: Accounts, dialogs and checkouts
Manox SHALL also ask every time for a change, switch or dialog button that names an account, a password, a payment, a subscription, terms, or who gets access (members, keys, tokens, forwarding); for changing or adding an e-mail address, phone, card or plan; and for the bare yes of a dialog. On a page whose address tells of a checkout, a payment or a sign-in it SHALL ask for every button, except those that only go back or cancel.

#### Scenario: Unknown button at the checkout
- **WHEN** the user has allowed the site, and the worker presses a button with an unknown name on a checkout page
- **THEN** Manox asks for that press

#### Scenario: Yes of a dialog
- **WHEN** the worker presses "OK" in a dialog of an allowed site
- **THEN** Manox asks for that press

### Requirement: One permission per site
Manox SHALL ask before the first ordinary action on each site, and in each frame of another site, during a job: typing, opening an address there, or a press on a switch, a refusal or a name such as add, open, save or close. The question SHALL say that the yes covers presses, typing and addresses on this site until the job ends. The yes SHALL NOT cover anything that asks every time, another host or scheme, or an app that is no web page.

#### Scenario: Three products by address
- **WHEN** the worker opens three searches of one shop by address and puts a product of each into the basket
- **THEN** Manox asks once, for the site

#### Scenario: Shopping up to the basket
- **WHEN** the worker searches a shop, presses "Add to basket" and then "No, thank you" in a dialog
- **THEN** Manox asks once, for the site

#### Scenario: Checkout after a yes for the site
- **WHEN** the user has allowed the site, and the worker presses "Buy now"
- **THEN** Manox asks for that press

#### Scenario: The page moves on during the question
- **WHEN** the page around the control becomes a checkout while the question about the site is open
- **THEN** the yes presses nothing and is not remembered

### Requirement: Unknown buttons of a dialog
Manox SHALL ask for a dialog button on a web page whose name is neither ordinary nor a refusal. The yes SHALL cover this button on this site until the job ends, and nothing else.

#### Scenario: Bold in a mail
- **WHEN** the worker presses "Bold" twice in the dialog where a mail is written
- **THEN** Manox asks once, and names the button

### Requirement: Pages that give access
On a page whose address tells of an account, keys, tokens, members or forwarding Manox SHALL ask every time for a switch and for a name such as add, create, edit or save, but not for one that only opens or closes something.

#### Scenario: New key
- **WHEN** the user has allowed the site, and the worker presses "Add" on its page of SSH keys
- **THEN** Manox asks for that press

### Requirement: Addresses on an allowed site
Manox SHALL open an address on an allowed site without a question. It SHALL still ask every time if the address tells of a checkout, a payment, account security or access, if it loads a file or program, if it names an action such as delete, send or log out, or if one of its parameters names another host.

#### Scenario: Action in an address
- **WHEN** the user has allowed the site, and the worker opens `/delete?id=1` there
- **THEN** Manox asks

#### Scenario: Look-alike host
- **WHEN** the user has allowed www.amazon.de, and the worker opens an address on www.amazon.de.evil.example
- **THEN** Manox asks and names that host

### Requirement: Permission for text, keys and addresses
Manox SHALL ask before the first text in each app built on a browser during a job, before a key that changes a value in the system settings, before replacing the text of a document or a long text in a field, before text in payment fields, before a line break in a field of one line, before Enter outside a search field, before Delete, and before opening a web address that could carry window text to a site the user has not allowed.

#### Scenario: New site
- **WHEN** the worker types on a site for the first time in a job
- **THEN** Manox asks and names the site, and after a yes further ordinary actions there do not ask

#### Scenario: Frame inside a frame
- **WHEN** the worker types in a frame that lies inside a frame of another site
- **THEN** the question names the outermost foreign frame and the one that gets the text, if their sites differ
- **AND** if there are further sites, the question says so and the yes is not remembered

#### Scenario: Page without a host
- **WHEN** the worker types on a page whose address has no host, such as a local file
- **THEN** Manox asks every time

#### Scenario: Page moves the focus
- **WHEN** a page passes the focus to another control before a key is sent
- **THEN** no key is sent, and the worker is told

### Requirement: Private windows
The hands SHALL NOT list, read or touch Manox itself, consoles and terminals, password managers, or programs that `open_app` refuses. They SHALL NOT read or fill in a password field, and SHALL NOT type or send keys into a terminal inside another app.

#### Scenario: Password on a page
- **WHEN** the worker looks at a page with a filled-in password field
- **THEN** the answer names the field but not its value, and writing to it is refused

#### Scenario: Terminal in a code editor
- **WHEN** the worker writes to the terminal of a code editor
- **THEN** it is refused without a question

### Requirement: Accepted limits
The hands SHALL work within these known limits, which are accepted for v1:

- a bare domain of at most 30 characters opens without a question and can carry a word or two;
- another program of the same user can block the question port, and then every answer is a no;
- a minimized window that was read stays open, because minimizing it after every look would flicker.

#### Scenario: Minimized window
- **WHEN** the worker looks at a minimized window
- **THEN** the window is shown without taking the front and stays shown

### Requirement: Accepted limits of a yes for a site
The hands SHALL work within these limits, which are accepted for v1: a yes for a site covers all text typed there, all addresses and all ordinary presses during the job; a page can give a button with consequences a harmless name; an address can lead on to another site; and a question about a payment does not show the sum.

#### Scenario: Harmless name
- **WHEN** a button with consequences has an ordinary or unknown name on an allowed site, and the address of the page does not tell of a checkout, a payment or account security
- **THEN** it is pressed without a question of its own
