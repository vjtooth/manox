# Tasks: web search

One pull request. Start after pull request 12 is merged. `cargo test` commands run without a display, key or network.

## 1. Talker

- [x] 1.1 Open one real session with `gemini-live-1`, the three task functions and `googleSearch`, and record the server messages without audio. Done 2026-12-27, see "Probe" in the design: the setup is accepted, the model searches by itself and still calls `delegate_task`. The metadata has the queries but no sources, and it comes after the `toolCall`. Design decisions 3 and 5 are changed for that; the owner confirms them before 1.2.
- [ ] 1.2 Add `googleSearch` to the setup and the search event to the parser. Verify with `cargo test talker_`: the setup holds both tool entries; `tests/fixtures/gemini-live-1-search.jsonl` yields the queries of its two searches and nothing for the other turns; a message with missing fields yields no error.
- [ ] 1.3 Extend `TALKER_INSTRUCTION` and the description of `delegate_task` by the rules of design decisions 2, 6 and 8, with "never search when you delegate". Verify that `cargo test talker_` passes, and, with the owner's consent, in one real session with three text turns that combine a search and an action: each delegates and none searches. If one does both, stop and report before 1.4.
- [ ] 1.4 In `voice.rs` collect the queries of the turn, block tasks on the search event, and cancel a task started or left waiting in the same turn. Clear all of it when listening stops. Verify with `cargo test voice_`: refused after a search; cancelled when the search becomes known after the call; a job from an earlier turn goes on; allowed again after the end of the turn and a new press; the next turn has no old queries.

## 2. Panel

- [ ] 2.1 Show "Искал в интернете" and the queries under the talker's turn, as links with accessible names that work from the keyboard. Open the Google search on a press, outside the UI thread. Verify with a unit test that a query with `&`, `#`, `%`, quotes and Cyrillic letters stays one encoded parameter.
- [ ] 2.2 Add a scene with an answer that has five long queries. Verify that `cargo test ui_` passes, render it and look at the image.
- [ ] 2.3 Update ARCHITECTURE §3 and §4 (tool, event, block), DESIGN §3 and §4, PRD §7 (price of the search) and LOG. Verify that the docs match the code.

## 3. Whole path

- [ ] 3.1 With the owner's consent, say 12 phrases by voice: six questions to the internet, and one each for open, show in the browser, YouTube, order (stop it before the order), own mail, and search plus action. Verify that at least 11 take the right way, that no browser window opens for the six, and that their queries are shown and open. Record the median time from the end of speech to the first audio of the six in LOG; above 5 s report to the owner.
- [ ] 3.2 Run `cargo test`, clippy with and without `ui-check`, and `openspec validate --all --strict`. Verify that all pass.
