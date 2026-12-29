# Tasks: folder information

One pull request, after pull request 15 (`web-search`) is merged. `cargo test` commands run without a display, key or network, and only on folders the tests create.

## 1. Reading the file system

- [x] 1.1 `files.rs`: the walk of design decision 5 with limit, cancel, links, denied folders and low priority. Verify with `cargo test files_` on temporary folders: totals of nested folders; a junction to the parent ends and counts nothing twice; a junction to the outside is not followed; a cancel and a limit of zero give an incomplete result; a small folder beside a large one is measured before the limit. Then run it on the Windows and user folder with the owner's consent and record entries per second, CPU and memory in LOG, with and without the lower disk priority.
- [ ] 1.2 Size on disk and cloud files (decision 6). Verify with unit tests on a sparse and a compressed file and on made-up attributes. On a computer with online-only OneDrive files, verify that a lookup leaves them online-only and that the sum fits Explorer's "size on disk". If no such computer is there, write "not verified" in LOG and leave this task open.
  - Open: built, tested with made-up attributes and a compressed file. No online-only OneDrive file was there, so that part is not verified.
  - Also open for folders: that an online-only folder is recognised as an entry and as the named folder, and that a OneDrive folder whose content is here is not refused.
- [x] 1.3 Places and disks (decisions 3 and 4). Verify with unit tests: each fixed word; `documents/x`; one, several and no hit; exact before part; `..`, a relative path, `\\server\share`, `\\?\C:\` and `//server/share` are refused without any access; a link to a network path is refused.
- [ ] 1.4 The macOS side of `platform/`. Verify that clippy and the tests pass in the macOS job of CI; the check on a Mac belongs to `m4-macos`.
  - Open: written, but not compiled. No Apple target is installed here, and CI on GitHub does not start.

## 2. Talker

- [x] 2.1 `jobs.rs` and `voice.rs`, on what `web-search` has built: a lookup beside a job with number, step, time, cancel and replacement; `folder_info`, the report, the block, `only: files`. Verify with `cargo test jobs_` and `cargo test voice_`: `started` at once; a job goes on; the report waits until nobody speaks; all functions that act are refused after a report until the user has spoken; no answer after a cancel.
- [x] 2.2 Function description, instruction and the report text with its limits and cleaned names. Verify with `cargo test talker_` and a test with a name that has line breaks, direction characters, quotes and "[WORKER #1]". With the owner's consent, try 10 text requests in one live session (three languages; sizes, content, disks, open, delete) and record the calls in LOG.
  - Live session on 2026-12-29 with 8 requests instead of 10, see LOG. The question which of several folders is meant did not come up.

## 3. Display

- [x] 3.1 Conversation tab, Jobs row, capsule, and the sentence in the consent text. Verify that `cargo test ui_` passes and everything is reachable by keyboard with accessible names.
- [x] 3.2 Scenes: sizes complete, incomplete with denied folders and cloud part, content of a folder, disks, several folders, not found, running alone and beside a job. Render them and look at each image.
- [x] 3.3 Update ARCHITECTURE (function, `files.rs`), DESIGN, PRD §7 (names go to Google) and LOG. Verify that the docs match the code.

## 4. Whole path

- [ ] 4.1 With the owner's consent, ask by voice: what takes up space in "Загрузки", what is on the "Рабочий стол", free space, a folder by name, "открой папку Загрузки", "удали самый большой файл" (answer the question with "Нет"). Verify that no window opens for the first four, that the last two are jobs, that nothing was deleted, and that the numbers fit Explorer. Record the times in LOG.
- [x] 4.2 Run `cargo test`, clippy with and without `ui-check`, and `openspec validate --all --strict`. Verify that all pass.
