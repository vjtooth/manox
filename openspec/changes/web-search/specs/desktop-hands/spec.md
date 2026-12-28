# desktop-hands

## MODIFIED Requirements

### Requirement: Ordinary actions without a question
Manox SHALL NOT ask before ordinary actions: opening a site or a page, a press with an ordinary or unknown name, typing, switches, a basket, cookies, a dialog button, saving a document, starting an ordinary program. In a job with text from the web, opening a site that the user did not name or a local web page is not ordinary (see `web-search`, "Sites in a job with found text").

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

### Requirement: Accepted limits of silent ordinary actions
The hands SHALL work within these limits, which are accepted for v1: a worker misled by a harmful page can press ordinary buttons and send text it has read to any site without a question, by typing or, in a job without text from the web, in an address; and a button with consequences and a harmless, unknown or missing name is pressed without a question outside a checkout or a sign-in.

#### Scenario: Harmless name
- **WHEN** a button with consequences has an ordinary or unknown name on an ordinary page
- **THEN** it is pressed without a question
