# Design: web search

## Context

- The setup message of the talker has one tool entry, the three task functions (`talker/protocol.rs`). The default model is `gemini-live-1`.
- After a worker report `voice.rs` refuses `delegate_task` until the turn has ended and the user has spoken (`block_tasks`, `report_turn`, `report_open`, `user_spoke`).
- The workers have no tools of their own: Claude Code runs with `--tools ""`, and Codex (pull request 11) with `--web-search disabled`; a `web_search` item ends the job.
- Pull request 12 lets the hands open pages, press and type without a question unless the action is hard to undo. It names a harmful page that misleads the worker as the largest accepted risk.

Read on the official pages on 2026-12-27. "Not stated" means that the page did not say it.

| Source | What it says |
|---|---|
| [Live API tools](https://aistudio.google.com/docs/live-api/tools) | Search and function calling are supported for `gemini-live-1` and every other general Live model. An example has both in one `tools` list. URL context is not supported in Live |
| [Live API reference](https://aistudio.google.com/api-reference/live) | `serverContent.groundingMetadata` exists. When it arrives relative to audio and `toolCall`: not stated; see "Probe" |
| [generateContent reference](https://aistudio.google.com/api-reference/generate-content) | Its fields: `webSearchQueries`, `groundingChunks[].web.uri` and `.title`, `searchEntryPoint.renderedContent` |
| [Gemini pricing](https://aistudio.google.com/docs/pricing) | See "Cost" |
| [Gemini terms](https://aistudio.google.com/docs/terms) | Results are shown together with the search suggestions, at most 5; no changes to them, no click tracking. The text may stay in a chat history. Google keeps prompts and output 30 days |
| [Claude Code tools](https://code.claude.com/docs/en/tools-reference) | `WebSearch` returns titles and addresses and needs a permission; reading a page takes `WebFetch` |
| [Claude Code CLI](https://code.claude.com/docs/en/cli-reference) | `--tools` limits the built-in tools only, not MCP |
| [Codex configuration](https://learn.chatgpt.com/docs/config-file/config-reference) | `web_search`: `disabled`, `cached` (default), `indexed`, `live`. "Treat web results as untrusted" |
| [OpenRouter web search](https://openrouter.ai/docs/guides/features/server-tools/web-search) | Server tool `openrouter:web_search`, beta. The `:online` suffix and the plugin are deprecated |

Nothing was run against Claude Code, Codex or OpenRouter for this plan.

### Probe

One session on 2026-12-27 with the owner's key and consent: `gemini-live-1`, the setup of Manox as it is (push-to-talk, instructions, three functions) plus `googleSearch`. Four text turns, no audio in, nothing played, each `delegate_task` answered with a stub. The setup was accepted after 445 ms from the start of the connection. Times are from sending the text, one sample each.

| Turn | First audio | What came |
|---|---|---|
| "Какая сегодня погода в Берлине?" | 704 ms | Searched by itself, no function call. Metadata at 6,326 ms, with the end of the turn |
| "Сколько будет два плюс два?" | 407 ms | No search, no metadata |
| "Открой сайт example.com" | 384 ms | `delegate_task` at 671 ms, no search |
| "Найди в интернете курс евро к доллару и запиши его в Блокнот" | 793 ms | `delegate_task` with the whole request at 354 ms, **and** a search of its own; metadata at 3,033 ms |

- `serverContent.groundingMetadata` had only `webSearchQueries` and `searchEntryPoint.renderedContent` (about 4,500 characters of HTML, not looked at). **No `groundingChunks`: no source, title or address**, in two of two searches.
- It comes after the audio, right before `turnComplete`, and after a `toolCall` of the same turn.
- No message shows the tier, the quota or the price of a search. There was no quota error. `usageMetadata` has no field for the search.
- Not checked: whether the spoken weather and rate were right, speech instead of text, and the new instructions.
- The messages without audio are in `tests/fixtures/gemini-live-1-search.jsonl`; the spoken text of the two searched answers is replaced by "…".

## Goals / Non-Goals

**Goals:** the smallest change that answers from the internet; text from the web never meets the hands.

**Non-Goals:** a search tool of our own, a fallback engine, a setting.

## Decisions

1. **The talker searches.** `tools` in the setup gets a second entry, `{ "googleSearch": {} }`. Google runs the search and the model speaks the answer. There is no call for Manox to answer.

   | | Talker (chosen) | Claude Code | Codex | helium |
   |---|---|---|---|---|
   | Time from the question to the voice | 0.7 s to the first audio after a text turn, measured once; by voice not measured | about 8 to 15 s, estimate: 1.5 s to the first tool call (measured in M2), then the search, the model's answer and the report by voice | longer: 6 to 8 s to the first call alone (measured in M3) | not built yet |
   | Price of the search | free up to 5,000 a month, then $14 per 1,000 | API: $10 per 1,000. With a subscription: not stated | API: $10 per 1,000. With a ChatGPT plan: not stated | $1 to $15 per 1,000 by engine; default Exa $7 |
   | Work in Manox | one tool entry, the queries, the block | flags, steps, rules, taint | the same, and a changed M3 rule | the same, and a beta tool |
   | Text from the web next to the hands | no | yes | yes | yes |

   One place instead of three, and it works with every worker choice. The last row decides it even without the time and the price.

2. **Which requests are a search** is decided by the model, from its instructions and the description of `delegate_task`; there is no word list in the core. Rules in the instructions, in Russian:
   - information from the internet (prices, news, weather, facts, opening times): search and answer, no `delegate_task`;
   - open, show, play, order, buy, fill in, a named site or app, own files and mail: `delegate_task`;
   - a search with an action in one request: `delegate_task` with the whole request, no search before it;
   - unclear: answer. The user can then say "открой".

   Alternative: a function `web_search` that the core routes. It would add a round trip and code for the same decision by the same model.

3. **What is shown: the queries.** The parser turns `groundingMetadata` into one event with `webSearchQueries`. `voice.rs` keeps them for the turn, without repeats and at most five, and hands them over with the talker's `Turn`. The panel shows "Искал в интернете" and the queries under the text. The capsule does not change.
   - A press opens `https://www.google.com/search?q=<query>`, built by Manox with the query encoded, through the existing shell open and outside the UI thread. No address comes from the server.
   - A query is foreign text: one clipped line without control characters.
   - **Changed after the probe, to be confirmed by the owner:** the approved plan also showed the sources. Live sent none, in both turns with a search. The queries are the simplest replacement: one press shows the pages. Alternative: a second request to the normal Gemini API or a worker only to get the sources. That is slower, is billed again, and its pages need not be those of the spoken answer.

4. **There is no job, so there is no step.** The Jobs tab and `job-history` list what the worker did on the computer. A search is part of an answer and stands with that answer in the Conversation tab. A made-up job would replace or cancel a running one, since only one runs at a time.

5. **Security: the block that exists.** Foreign text can tell the model to act. The talker has only three functions, and only `delegate_task` can do harm.
   - The search event calls `block_tasks()`. From then on `delegate_task` is refused until the turn has ended and the user has spoken.
   - The search event comes at the end of the turn, after every tool call (probe). So a refusal alone comes too late within that turn. `voice.rs` remembers a task started in the current turn, and a waiting one; the search event cancels it. The cancel is reported like every other one. A job of an earlier turn goes on.
   - Within that turn a job can therefore run for some seconds before it is cancelled (2.7 s in the probe). The questions of the hands apply in that time.
   - **Open point from the probe:** for "find the rate and write it into Notepad" the model delegated and also searched. The cancel would stop a job the user wants. The order of the messages cannot tell the two cases apart. The instructions therefore forbid a search when a task is delegated, and task 1.3 checks this with the real model before the rest is built.
   - The event does not say what a page contained, and it needs not to: every search counts as foreign text.
   - `m5-polish` plans `open_app` for the talker. It must be behind the same block.

6. **Security: data going out.** A query goes to Google, which already hears the conversation and gets the worker reports. It does not reach a site of an attacker, because the talker cannot open addresses. The rule against private text in a query is in the instructions, and the panel shows every query. A filter in the core is not possible: Google runs the search before Manox hears of it.

7. **Search only, no page reading.** The model answers from what Google returns. Live has no URL context, and WebFetch would need a worker. A tool that opens any address is also the way private data could leave, in the address itself. If an answer needs a page, the user says "открой".

8. **No result.** The instructions say: if the search gave nothing, say so; never offer memory as found; do not start a job instead. The user can tell the difference, because only a real search shows queries in the panel. Manox adds no retry and no second engine.

9. **No setting and no question.** Always on. The voice consent already covers sending the conversation to Google.

### Cost

From the Gemini price list, for `gemini-live-1`:

- Paid tier: 5,000 searches a month free, shared by all Gemini 3 and newer models of the project, then $14 per 1,000, at most 1,500 a day. **Beyond the free amount the owner pays.**
- Every query counts, and one question can cause several. With 30 questions a day and 2 queries each, that is about 1,800 a month: $0.
- Free tier: search is supported; the quota is not stated.
- The tokens of the turn are billed as before. The token counts of the probe show no sign of the results as input.

## Risks / Trade-offs

- [The search quota closes the session] → The talker would then not connect or lose the turn. Not seen in the probe, which accepted the setup. No fallback is built for a quota that one user hardly reaches.
- [Google stops sending `webSearchQueries`, or sends them for some searches only] → The block and the display would miss that search. Seen in two of two searches; the fixture keeps the shape.
- [The model searches when it should delegate, or the reverse] → Task 3.1 tries 12 phrases. A wrong search does no harm; a wrong job behaves as today.
- [The model answers from memory and calls it found] → Not detectable by voice. No queries in the panel means no search.
- [Text from the web stays in the conversation after the user has spoken] → A later turn could still follow it. The same limit is accepted for worker reports. The questions of the hands remain.
- [In always-listening mode any speech lifts the block] → Accepted in M2 already. Push-to-talk is the default.
- [Google's terms ask for its search suggestions, which come as HTML] → Rune shows no HTML, so Manox shows the queries as its own links to the Google search. Whether that is enough is not stated. Low risk for the owner's own use; check again before Manox is given to others (M5).
- [The answer starts later than the 1 s of PRD §6] → That target is for short questions without a search. Task 3.1 measures this case.

## Migration Plan

None. To go back, revert the commit.
