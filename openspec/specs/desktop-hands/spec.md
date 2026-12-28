# desktop-hands Specification

## Purpose

Manox's own control of desktop apps: it reads windows and works in them in the background, and asks the user before a risky action.

## Requirements

### Requirement: Work in the background
The hands SHALL read a window and press, fill, scroll and send keys to its controls without moving the pointer. The window that was in front before an action SHALL be in front after it. Input by the user SHALL NOT stop a job.

#### Scenario: Window behind another one
- **WHEN** the worker fills in a field of a browser window that is behind the user's window
- **THEN** the field has the text, the user's window is in front, and the pointer has not moved

#### Scenario: Changed window
- **WHEN** a control is gone or has another name than the worker saw
- **THEN** nothing is pressed, and the worker is told to look again

### Requirement: Permission for risky actions
Manox SHALL decide from the live control, not from the worker's words, whether an action needs permission. It SHALL ask every time before one that is hard to undo: buying, ordering, paying, sending, publishing, deleting, accepting terms, subscribing, signing in, giving access, downloading, installing or starting a file. The question SHALL name the site, or the window and its program. After a yes the action SHALL happen only on an unchanged control.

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

### Requirement: Ordinary actions without a question
Manox SHALL NOT ask before ordinary actions: opening a site or a page, a press with an ordinary or unknown name, typing, switches, a basket, cookies, a dialog button, saving a document, starting an ordinary program.

#### Scenario: Three products
- **WHEN** the worker searches a shop for three products, sets a price filter and puts each product into the basket
- **THEN** Manox asks nothing

#### Scenario: Reading and videos
- **WHEN** the worker opens sites, accepts their cookies, follows links and searches for a video
- **THEN** Manox asks nothing

#### Scenario: Document under a new name
- **WHEN** the worker writes a text in Notepad and saves it under a new name
- **THEN** Manox asks nothing

#### Scenario: Mail
- **WHEN** the worker writes a mail and sends it
- **THEN** Manox asks once, before sending

### Requirement: Checkout and sign-in pages
On a page or frame whose address tells of a checkout, a payment or a sign-in, Manox SHALL ask for a button that has no name or an unknown one. At a checkout the choice of delivery and payment, saving an address, "Back" and "Next" SHALL NOT ask, unless the name also orders or pays. At a sign-in or a payment service "Continue" SHALL ask. Going to the checkout SHALL NOT ask.

#### Scenario: Order
- **WHEN** the worker goes to the checkout, chooses delivery and payment, presses "Continue" and then "Buy now"
- **THEN** Manox asks once, for "Buy now"

#### Scenario: Unknown button at the checkout
- **WHEN** the worker presses a button without a name on a checkout page
- **THEN** Manox asks

#### Scenario: OK of a payment
- **WHEN** the worker presses "OK" at a checkout
- **THEN** Manox asks

### Requirement: Files in Explorer
Manox SHALL ask before opening a file in Explorer that can run code, by the type Explorer tells, also through "Open" or Enter for selected files. Folders and documents SHALL NOT ask. An unknown type SHALL ask. Without any type a name without an ending SHALL ask.

#### Scenario: Hidden ending
- **WHEN** Explorer shows the program `report.pdf.exe` as `report.pdf` and tells its type, and the worker opens it
- **THEN** Manox asks

#### Scenario: Folder
- **WHEN** the worker opens a folder
- **THEN** Manox asks nothing

### Requirement: Replies
Manox SHALL ask before "Reply" on a web page, because it can publish, but not on a web mail, where it only opens a draft.

#### Scenario: Reply in a mail
- **WHEN** the worker presses "Reply" in a web mail, writes the answer and sends it
- **THEN** Manox asks once, before sending

### Requirement: Accounts and access
Manox SHALL ask for a change, a switch or an agreement whose name tells of an account, a password, a payment, a subscription, terms, or who gets access (members, keys, tokens, forwarding). On a page whose address tells of keys, tokens, members or forwarding it SHALL ask for every change. A key that chooses another value in such a list SHALL ask too.

#### Scenario: New key
- **WHEN** the worker presses "Add" on the page of SSH keys of a site
- **THEN** Manox asks

### Requirement: Addresses that act
Manox SHALL ask before an address that does something by itself: delete, send, log out, or load a program. The words of a search SHALL NOT count.

#### Scenario: Action in an address
- **WHEN** the worker opens `/delete?id=1` on a site
- **THEN** Manox asks

#### Scenario: Harmless addresses
- **WHEN** the worker opens a search, a filter, a map, `/mail/0/deleteditems` or `/topics/vue.js`
- **THEN** Manox asks nothing

### Requirement: Permission for text and keys
Manox SHALL ask before replacing more than 200 characters, before text in payment fields, before Enter where it sends a message, submits a checkout or a sign-in, or runs a command of the desktop shell, and before Delete on a file or an entry of a list.

#### Scenario: Chat
- **WHEN** the worker presses Enter in the message field of a chat
- **THEN** Manox asks

#### Scenario: Frame inside a frame
- **WHEN** the worker presses "Send" in a frame that lies inside a frame of another site
- **THEN** the question names the outermost foreign frame and the one with the button, if their sites differ
- **AND** if there are further sites, the question says so

#### Scenario: Page moves the focus
- **WHEN** a page passes the focus to another control before a key is sent
- **THEN** no key is sent, and the worker is told

### Requirement: Security settings of Windows
Manox SHALL ask before a switch, a button or a value in the Windows settings or the control panel if its name or its window tells of security. Other settings SHALL NOT ask.

#### Scenario: Protection and night light
- **WHEN** the worker switches the real-time protection, and then the night light
- **THEN** Manox asks for the first only

#### Scenario: Access to a file
- **WHEN** the worker presses "Apply" in the dialog of Explorer for the permissions of a file
- **THEN** Manox asks

#### Scenario: Folder with such a name
- **WHEN** the worker presses a button in a folder window named "Quick access" or "Security"
- **THEN** Manox asks nothing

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

- another program of the same user can block the question port, and then every answer is a no;
- a minimized window that was read stays open, because minimizing it after every look would flicker;
- a question about a payment does not show the sum.

#### Scenario: Minimized window
- **WHEN** the worker looks at a minimized window
- **THEN** the window is shown without taking the front and stays shown

### Requirement: Accepted limits of silent ordinary actions
The hands SHALL work within these limits, which are accepted for v1: a worker misled by a harmful page can press ordinary buttons and send text it has read to any site without a question, by typing or in an address; and a button with consequences and a harmless, unknown or missing name is pressed without a question outside a checkout or a sign-in.

#### Scenario: Harmless name
- **WHEN** a button with consequences has an ordinary or unknown name on an ordinary page
- **THEN** it is pressed without a question
