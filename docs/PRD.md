# Manox — PRD

> Manox (*manus* + *vox*, hand + voice) is a desktop app for Windows and macOS. A realtime voice model talks with the user, while a separate worker agent does the work on the computer and reports back.

Status: draft v1, 2026-12-20. Prototype: `Obsidian/BrainMZ/01_Projects/Voice_Desk_Agent/bridge.py`.

## 1. Problem

Existing desktop agents (DeskDive 0.4.1) use one model for both listening and acting. With a realtime voice model as the brain, the agent does one step per spoken turn and cannot run a multi-step task. A smart worker such as Claude Code can run multi-step tasks, but it cannot hold a voice conversation. The user has to choose between a pleasant talker that does nothing and a capable worker that is silent.

## 2. Solution

Split the two jobs between two agents:

- **Voice** (the talker): Gemini Live. It listens, answers out loud at once and never waits for the work to finish.
- **Hands** (the worker): Claude Code. It operates the desktop through Manox's own background tools.

The talker delegates tasks, relays progress and results by voice, and lets the user change a task mid-way.

## 3. User

One person, a power user, working at their own Windows or macOS computer. They talk while doing other things and want the computer to act on spoken instructions without typing. They already pay for a Claude Code subscription and hold a Gemini API key.

## 4. Goals for v1

1. The user talks by push-to-talk hotkey or in an always-listening mode. The talker answers by voice within about 1 s.
2. The talker hands any computer task to the worker. A new task cancels the running one, so the user can change their mind mid-task. The user can also ask what is going on or stop the task.
3. Worker progress is visible step by step in the UI. The talker voices short progress lines and the final result.
4. Claude Code is the only worker, so there is nothing to choose. Settings of an older version that name another one still load.
5. It runs on Windows 11 and macOS 14+ from one codebase. It stays light enough for weak PCs (see §6).

## 5. Non-goals for v1

- Moving the user's pointer or typing with the keyboard shortcuts of an app. The hands work in the background through the accessibility interface of the OS.
- Mobile, cloud sync, multi-user.
- Wake word. Push-to-talk and always-listening are enough.

## 6. Success metrics

| Metric | Target |
|---|---|
| Talker first audio after end of speech | ≤ 1 s |
| Claude Code worker: first action after delegate (warm) | ≤ 4 s |
| "Open app X" end to end (fast path) | ≤ 1 s |
| Idle RAM, one process | < 60 MB after start, < 100 MB after the panel was used |
| Idle CPU | < 1 % |
| Installer size | < 15 MB |
| Simple task ("open Notepad and type hello") succeeds on the first delegation | ≥ 9 of 10 runs |

## 7. Constraints and risks

- Risky actions wait for a press on "Разрешить" in Manox. Which action is risky is decided by our own rules (names of controls), which cannot be complete.
- Background control reaches only what an app offers to accessibility tools: no keyboard shortcuts, no canvas-drawn apps, no terminals.
- Worker cost comes from the user's Claude Code subscription. Voice cost comes from the Gemini key (`gemini-live-1` ≈ $0.75 in / $4.50 out per 1M tokens, per third-party listings; not verified with Google). A web search costs about $0.01 to $0.03 in tokens of `gemini-helium` (measured 2026-12-28), and $14 per 1,000 Google queries beyond 5,000 a month (one question makes 3 to 9). It needs a key on the paid tier.
- A web search sends the text of the request to Google, without the conversation. For a task that needs a search, Anthropic gets what was found.
- A question about a folder sends at most 20 names of files and folders with their sizes to Google, because the voice has to say them. The voice disclosure says so; a consent that was given before stays valid. The full list stays in memory on the computer.
- A page can mislead the worker through the text that was found. In such a task Manox therefore asks before it opens a site that the user did not name in the request. A site named only by its brand or in an earlier request asks too. One yes counts for that site until the task ends. The same holds for a later task only if it holds a site from an answer of the same session. A button of a page that leads elsewhere without being a link does not ask; the other known gaps stand in ARCHITECTURE, "Questions".
- The talker sends audio to Google, and the worker sends the text and pictures of windows to Anthropic. Treat both as a privacy disclosure in onboarding.

Architecture: [ARCHITECTURE.md](ARCHITECTURE.md). UI: [DESIGN.md](DESIGN.md). Plan: [ROADMAP.md](ROADMAP.md).
