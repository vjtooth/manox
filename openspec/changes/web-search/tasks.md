# Tasks: web search

One pull request. Start after pull request 12 is merged. `cargo test` commands run without a display, key or network.

## 1. Talker

- [x] 1.1 Open one real session with `gemini-live-1`, the three task functions and `googleSearch`, and record the server messages without audio. Done 2026-12-27, see "Probe 1" in the design: the setup is accepted, the model searches by itself and still calls `delegate_task`. The metadata comes after the `toolCall`.
- [ ] 1.2 Add `googleSearch` to the setup and the search event to the parser. Verify with `cargo test talker_`: the setup holds both tool entries; `tests/fixtures/gemini-live-1-search.jsonl` yields the event for its two searches and not for the other turns; metadata with `groundingChunks` only yields it too.
- [x] 1.3 Try the new instructions with the real model. Done 2026-12-28, see "Probe 2" in the design: six of six requests took the right way, and the combined one made one task without a search.
- [ ] 1.4 Put the tested texts of design decision 2 into `TALKER_INSTRUCTION` and the description of `delegate_task`. Verify that `cargo test talker_` passes.
- [ ] 1.5 In `voice.rs` block tasks on the search event, and cancel a task started or left waiting in the same turn. Clear it when listening stops. Verify with `cargo test voice_`: refused after a search; cancelled when the search becomes known after the call; a job from an earlier turn goes on; allowed again after the end of the turn and a new press.

- [ ] 1.6 Update ARCHITECTURE §3 and §4 (tool, event, block), DESIGN §4, PRD §7 (price of the search) and LOG. Verify that the docs match the code.

## 2. Whole path

- [ ] 2.1 With the owner's consent, say 12 phrases by voice: six questions to the internet, and one each for open, show in the browser, YouTube, order (stop it before the order), own mail, and search plus action. Verify that at least 11 take the right way, and that no browser window opens for the six. Record the median time from the end of speech to the first audio of the six in LOG; above 5 s report to the owner.
- [ ] 2.2 Run `cargo test`, clippy with and without `ui-check`, and `openspec validate --all --strict`. Verify that all pass.

## Workflow follow-up

- Before a release: the owner settles the search suggestions that Google's terms ask for (design, "Google's terms").
