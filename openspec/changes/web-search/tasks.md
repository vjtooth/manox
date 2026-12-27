# Tasks: web search

One pull request. Start after pull request 12 is merged. `cargo test` commands run without a display, key or network.

## 1. Talker

- [ ] 1.1 First of all, with the owner's consent, open one real session with `gemini-live-1`, the three task functions and `googleSearch`, and send three text turns: one that needs a search, one that does not, and "find X and start a task with the result". Record the server messages without audio as a test fixture. Verify that the setup is accepted, that `groundingMetadata` has queries and `web` sources, and note whether it comes before or after the `toolCall`. If one of the first two fails, stop and report.
- [ ] 1.2 Add `googleSearch` to the setup and the search event to the parser. Verify with `cargo test talker_`: the setup holds both tool entries; the fixture yields its queries and sources; a message with missing fields yields no error.
- [ ] 1.3 Extend `TALKER_INSTRUCTION` and the description of `delegate_task` by the rules of design decisions 2, 6 and 8. Verify that `cargo test talker_` passes; task 3.1 checks the effect.
- [ ] 1.4 In `voice.rs` collect queries and sources for the turn, block tasks on the search event, and cancel a task started or left waiting in the same turn. Clear all of it when listening stops. Verify with `cargo test voice_`: refused after a search; cancelled when the search becomes known after the call; a job from an earlier turn goes on; allowed again after the end of the turn and a new press; the next turn has no old sources.

## 2. Panel

- [ ] 2.1 Show "Искал в интернете", queries and sources under the talker's turn, as links with accessible names that work from the keyboard. Open one on a press, outside the UI thread. Verify with a unit test that `file:`, `ms-settings:` and an address with `@` in the host are no links.
- [ ] 2.2 Add a scene with an answer that has five long titles and one without a link. Verify that `cargo test ui_` passes, render it and look at the image.
- [ ] 2.3 Update ARCHITECTURE §3 and §4 (tool, event, block), DESIGN §3 and §4, PRD §7 (price of the search) and LOG. Verify that the docs match the code.

## 3. Whole path

- [ ] 3.1 With the owner's consent, say 12 phrases by voice: six questions to the internet, and one each for open, show in the browser, YouTube, order (stop it before the order), own mail, and search plus action. Verify that at least 11 take the right way, that no browser window opens for the six, and that their sources open. Record the median time from the end of speech to the first audio of the six in LOG; above 5 s report to the owner.
- [ ] 3.2 Run `cargo test`, clippy with and without `ui-check`, and `openspec validate --all --strict`. Verify that all pass.
