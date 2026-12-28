# Proposal: M3 — worker choice

> Revised 2026-12-28: the owner tried Codex and decided to remove it. Whether helium is built is open (design decision 5).

## Why

PRD goal 4 says the user chooses the worker: Claude Code, Codex or helium. Codex was built and merged (PR 11). The owner tried it on 2026-12-28 and said: "сначала делал долго, потом делал не то" (first it was slow, then it did the wrong thing). Measured: about 7.5 s to the first action against 1.3 s with Claude Code, and about 2.9 s per step against 1.0 s. A choice that is slower and less accurate helps nobody, and the owner decided to take Codex out at once.

The common ground built for several workers stays, because it makes Claude Code safer too.

This is change 4 of 6. It requires `m2-hands`, which is merged and archived.

## What Changes

- Done and kept: the core starts apps and asks about addresses, answers only Manox's own process, and remembers a no. No process of a job can leave its process tree.
- Codex goes completely: its module, tests, recorded stream, texts, the option of the self-test, the value in the settings, and its place in the docs. Every job runs on Claude Code.
- An old `settings.json` that names Codex loads without a warning and without losing the other settings.
- What only a second worker needs goes as well (design decision 4).
- New: a small job log on disk without window contents and without typed text, so that the next bad try can be explained.
- Waiting for the owner: the helium worker (tasks 3 and 4) and with it the picker, the consent per worker and the readiness. Recommendation: postpone it.

## Capabilities

### New Capabilities
- `helium-worker`: only if the owner decides for helium. Running desktop tasks through Manox's own model loop on OpenRouter with the hands of Manox.

### Modified Capabilities
- `settings`: settings that name a removed worker still load. Only with helium: the worker choice, the readiness and the helium model id.
- `job-orchestrator`: adds the job log. Only with helium: the consent names the receiver of the window contents and is given per worker.
- `diagnostics`: only with helium: judges the OpenRouter key by selection, and lets the self-test pick the worker.

## Impact

- Removed: `src/workers/codex.rs`, `tests/fixtures/codex-0.180.0.jsonl`.
- Changed: `workers/mod.rs`, `workers/claude.rs`, `workers/selftest.rs`, `jobs.rs`, `voice.rs`, `settings.rs`, `diagnostics.rs`, `i18n.rs`, `ui/panel.rs`, `ui/scenes.rs`. New: `job_log.rs`.
- Not changed: `workers/ask.rs`, `hands.rs`, `platform/`.
- No new dependency. `reqwest` comes only with helium, or with the change `web-search`.
- Nobody is asked for a consent again.
- New on disk: `<app data>/jobs.log` and `jobs.log.old`, together at most 512 KB.
- Docs: README, AGENTS, PRD, ARCHITECTURE, DESIGN, ROADMAP and LOG, in the same pull request as the removal.
- Other plans that name Codex: `m4-macos`, `m5-polish`, and `job-history` on its branch.
