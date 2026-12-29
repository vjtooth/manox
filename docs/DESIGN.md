# Manox — design

> Manox stays out of the way: a small capsule shows what the talker hears and what the worker does, and a panel holds the transcript, jobs and settings.

Requirements: [PRD.md](PRD.md). Visual reference: the Diktor capsule (`00_dev/diktor/docs/DIKTOR_WINDOWS.md` §9: shape, phases, themes and sizes, with values taken from the source).

## 1. Surfaces

| Surface | Purpose | Behaviour |
|---|---|---|
| **Capsule** | Live status | Bottom centre, always on top. Hidden while idle, click-through except in the error phase, while it asks a question and while it shows Google queries. Expands to show the current worker step |
| **Panel** | Transcript, jobs, settings | Opens from the tray or by clicking the capsule. Closes with Esc |
| **Tray** | Control | Start/stop listening, open panel, settings, quit |

## 2. Capsule phases

| Phase | Visual | Text |
|---|---|---|
| Idle | Hidden | — |
| Listening | Waveform driven by mic level | "Слушаю…" plus the hotkey name |
| Talker speaking | Waveform driven by output level, different tint | Live caption from the output transcript |
| Worker running | Progress ring and job number | Current step ("Открываю Chrome…") |
| Waiting for confirm | Amber accent | "Нужно ваше разрешение", the question ("Нажать «Удалить» в окне «Корзина» (explorer)?", on a page "… на сайте example.com?") and the buttons "Разрешить" and "Нет" |
| Searching | Progress ring | "Ищу: …" with the request and the seconds |
| Answer of a search | One small line, for as long as the voice sums it up and 10 s longer | "Поиск Google: …" with the first query (a press opens it in the browser), "и ещё N", and "Ответ", which opens the panel at the answer |
| Looking into a folder | Progress ring | "Смотрю: Загрузки" with the seconds |
| Answer about a folder | One small line, as long as that of a search | "Ответ готов" and "Ответ", which opens the panel at the list |
| Error | Red accent | Short reason; click opens the panel |

The phases can overlap: the talker can speak while the worker runs. The worker line stays visible under the caption.

As built: the capsule is hidden while idle without a job (the tray icon shows that Manox runs), 320×44 with one line and 24 more for each further one (voice phase, job, search, folder, answer). With the line of an answer it is 420 wide. A question adds 92 or more, by its length, so that it is never cut. A job adds ", задача #n: step" to the accessible name. The waveform is five bars (blue while listening, green while speaking); under reduced motion it becomes a static level bar. Accessible names: "Manox: слушаю", "Manox: говорю", and in the error phase the reason itself ("Нет связи", "Нет микрофона", "Нет динамиков", "Нет ключа Gemini"). In push-to-talk mode the capsule stays idle until the hotkey is pressed. A tap keeps listening until the user stops speaking; holding the hotkey listens until it is released.

### The mark

A speech bubble with two slots that form an "m". When Manox listens, the slots leave the edge and become eyes. It is drawn by `scripts/icons.py`, which writes the exe icon and every tray image. The orange is `#ff5a1f`.

| Tray icon | Colour | Movement |
|---|---|---|
| Idle | Orange "m" | None |
| Listening | Blue, eyes | Blinks |
| Speaking | Green "m" | The slots move like a voice |
| Job running | Orange "m" | The slots go up and down |
| Waiting for confirm | Amber, eyes | Looks up |
| Error | Red, eyes shut | None |

An error wins, then an open question, then the voice, then the job. With animations turned off in Windows only the colour and the shape change.

## 3. Panel

- **Conversation**: user and talker turns from the transcripts, with timestamps. A search adds the request, the whole answer, "Источники" and "Поиск Google" with every query; sources and queries are links that open only on a press. A look into a folder adds the question, the full path, the total and the free space, the direct entries and the largest files by size, or the content by name with dates; what is missing is said ("Ответ неполный", "не меньше", "Нет доступа, папок: 2", "и ещё 340"). Above the tabs: the "Начать/Остановить прослушивание" button, a status line, and the one-time disclosure that audio goes to Google ("Согласен" / "Отмена"). Settings shows whether consent is given and has "Отозвать согласие", which also stops listening. It shows the same for window contents sent to Anthropic, with "Отозвать согласие на содержимое окон", which also stops the running job. When both disclosures are open, the newer one is shown first.
- **Jobs**: one row per job, web search ("Поиск: …") or look into a folder ("Папки: …"), newest first, with its status, elapsed time, result and expandable step log. A bar on the left repeats the state as a colour. The active job has "Отменить", and the question with its two buttons while one is open. Before the first job the panel shows a second disclosure: the text and pictures of windows go to Anthropic.
- **Settings**:
  - keys (Gemini, OpenRouter), stored in the keychain and never shown after saving;
  - talker model (default `gemini-live-1`) and voice;
  - hotkey, push-to-talk or always-listening, headphones mode;
  - theme and capsule position.

## 4. Voice UX

- The talker confirms a delegation in one short phrase and keeps talking. It never says "done" before the worker result arrives.
- A question to the internet: the talker says at once that it searches, goes on talking, and sums up the answer in two to four sentences. It reads out no addresses.
- A question about space or the content of a folder: the talker says that it looks, then names the main thing in one or two sentences and says that the list is in the window. No window opens by itself. If several folders have the name, it asks which one.
- Progress is voiced only at milestones (started, waiting for confirm, finished, failed), not every step. The capsule shows every step.
- The user keeps the mouse and keyboard during a job. The answer to a question is a press, never a spoken word: speech can come from a video or from the text of a page. In a task that began with a search, opening a site that the user did not name is a question too: "Открыть страницу на сайте …?" with its host, "Открыть ссылку «…»" when its address is unknown, "Искать в интернете «…»" or "Открыть файл" for the address bar, "Какой это сайт, проверить не удалось" for an address that cannot be read, or "Открыть веб-страницу с компьютера" for a local page. One yes counts for the site until the task ends. No answer within 60 s is a no, and after a no the job only looks and reports.
- "Стоп", "отмена" and "хватит" cancel the job, the search and the look into a folder; "отмени поиск" only the search. A new instruction replaces the current job, a new search the current search.
- Russian first. Other locales come later.

## 5. Accessibility

- Every state has a text label, not only colour.
- The capsule respects the OS reduce-motion setting: the waveform becomes a static level bar.
- Every action in the panel works from the keyboard.
