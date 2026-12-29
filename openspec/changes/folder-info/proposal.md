# Proposal: folder information

## Why

The owner asked by voice what takes up the space in a folder. The worker opened Explorer several times and read its window, because it has no other way to learn about files. That is slow, disturbs the desktop and cannot even work well: Explorer shows no sizes of folders. The system knows the answer without any window.

## What Changes

- The talker gets a read-only function `folder_info`. Manox reads the file system itself, in Rust. No job, no worker, no Explorer, no picture of a window.
- It answers three questions: what takes up the space in a folder (largest subfolders and files), what is in a folder, and how much space is free on the disks.
- Folders are named as people say them, in Russian, English or German: "Загрузки", "Documents", "Schreibtisch", "диск D", a path, or the name of a folder. If several folders have the name, the voice asks which one is meant.
- A large folder is measured for at most 30 s. Then Manox gives what it has and says that it is not complete.
- The voice says one or two sentences. The Conversation tab shows the list.
- Only names, sizes and dates are read, never the content of a file. Some of the names go to Google, because the voice model has to say them. The consent text says so.

Not in this change:

- Opening a folder. "Открой папку" still goes to the worker and opens Explorer.
- Deleting, moving or renaming. That stays a job of its own, with the question of the hands.
- Finding a file by name. It is not almost free: without an index a whole disk takes minutes (design, decision 9).
- A tool for the workers, network folders, a cache or an index, charts, a history on disk.
- The repeated opening of apps itself. Pull request 14 has fixed it: `open_app` waits for its window and names it. It still takes no path to a folder.

## Capabilities

### New Capabilities

- `folder-info`: answering questions about folders, files and free space directly from the system, read-only.

### Modified Capabilities

None in `openspec/specs/`. The change `web-search` (not archived) sends requests about the user's own files to `delegate_task`; design, "Other changes", says what the second of the two adapts.

## Impact

- Code: a new `src/files.rs` (places, walk, report); `src/platform/` (known folders, disks, size on disk, low priority); `talker/protocol.rs`, `voice.rs`, `jobs.rs` (a lookup beside a job), `i18n.rs`, `ui/panel.rs`, `ui/capsule.rs`, `ui/scenes.rs`.
- `hands.rs` and `workers/` stay as they are. The workers get no shell and no file access.
- No new dependency. Three more feature names of `windows-sys`, which is already used.
- Cost: only the tokens of a short report. No request beyond the running voice session.
- Order: after pull request 15 (`web-search`), whose place beside a job, reports, entry in the Conversation tab and "Ответ" in the capsule it uses. It does not need `job-history`.
