//! Every text in the user's language: UI, tray, CLI and what the talker is told. Russian is the only shipped locale in v1.

pub const TRAY_OPEN_PANEL: &str = "Открыть панель";
pub const TRAY_SETTINGS: &str = "Настройки";
pub const TRAY_QUIT: &str = "Выход";

pub const DIAG_MIC_MISSING: &str = "микрофон не найден";
pub const DIAG_MIC_ERROR: &str = "микрофон недоступен";
pub const DIAG_HZ: &str = "Гц";
pub const DIAG_KEY_SET: &str = "ключ сохранён";
pub const DIAG_KEY_MISSING: &str = "ключ не задан";
pub const DIAG_KEYCHAIN_ERROR: &str = "ошибка хранилища ключей";
pub const DIAG_DESKDIVE_MISSING: &str =
    "DeskDive не найден, установите DeskDive и добавьте его в PATH";
pub const DIAG_DESKDIVE_NO_TOOLS: &str = "DeskDive не предоставляет desktop_observe и desktop_act";
pub const DIAG_DESKDIVE_ERROR: &str = "DeskDive завершился без ответа";
pub const DIAG_TOOLS: &str = "инструментов";
pub const DIAG_TIMEOUT: &str = "таймаут";
pub const DIAG_INTERNAL: &str = "внутренняя ошибка проверки";

pub const TRAY_LISTEN_START: &str = "Начать прослушивание";
pub const TRAY_LISTEN_STOP: &str = "Остановить прослушивание";

/// System instruction of the talker.
pub const TALKER_INSTRUCTION: &str = "Ты голосовой помощник Manox. Отвечай по-русски, коротко и разговорно: одна-две фразы, без списков и разметки.";
pub const SELFTEST_PROMPT: &str = "Скажи: тест пройден";

pub const SELFTEST_NO_KEY: &str = "ключ Gemini не задан";
pub const SELFTEST_REJECTED: &str = "сервер отклонил сессию";
pub const SELFTEST_TIMEOUT: &str = "нет ответа за 10 с";
pub const SELFTEST_NO_AUDIO: &str = "ответ без звука";
pub const SELFTEST_NO_TRANSCRIPT: &str = "пустая расшифровка ответа";
pub const SELFTEST_CONNECT: &str = "подключение";
pub const SELFTEST_FIRST_AUDIO: &str = "первый звук";

pub const CAPSULE_IDLE: &str = "Manox: ожидание";
pub const CAPSULE_LISTENING: &str = "Manox: слушаю";
pub const CAPSULE_SPEAKING: &str = "Manox: говорю";
pub const LISTENING: &str = "Слушаю…";
pub const STATUS_IDLE: &str = "Ожидание";
pub const STATUS_SPEAKING: &str = "Говорю";
pub const STATUS_OFF: &str = "Прослушивание выключено";
pub const TABS: &str = "Разделы";
pub const TAB_CONVERSATION: &str = "Разговор";
pub const TAB_SETTINGS: &str = "Настройки";
pub const TURNS_EMPTY: &str = "Здесь появится разговор.";
pub const WHO_USER: &str = "Вы";
pub const WHO_TALKER: &str = "Manox";
pub const CONSENT_TITLE: &str = "Голос уходит в Google";
pub const CONSENT_TEXT: &str = "Пока прослушивание включено, звук с микрофона отправляется в Google (Gemini Live) для распознавания и ответа. Расшифровка хранится только в памяти до закрытия Manox.";
pub const CONSENT_ACCEPT: &str = "Согласен";
pub const CONSENT_CANCEL: &str = "Отмена";
pub const SETTINGS_DAMAGED: &str = "Файл настроек был повреждён и сохранён как settings.json.bak. Используются настройки по умолчанию.";
pub const SETTINGS_UNREADABLE: &str =
    "Файл настроек недоступен для чтения. Изменения не сохраняются, чтобы не затереть его.";
pub const CONSENT_GIVEN: &str =
    "Звук с микрофона отправляется в Google, пока включено прослушивание.";
pub const CONSENT_NONE: &str = "Согласие на отправку голоса в Google не дано.";
pub const CONSENT_REVOKE: &str = "Отозвать согласие";
pub const TALKER_TITLE: &str = "Голос";
pub const MODEL: &str = "Модель";
pub const VOICE: &str = "Голос (пусто — по умолчанию)";
pub const HOTKEY: &str = "Сочетание для разговора";
pub const MODE: &str = "Режим";
pub const MODE_PTT: &str = "Удерживать сочетание";
pub const MODE_ALWAYS: &str = "Слушать всегда";
pub const HEADPHONES: &str = "Наушники (можно перебивать)";
pub const GEMINI_KEY: &str = "Ключ Gemini";
pub const OPENROUTER_KEY: &str = "Ключ OpenRouter";
pub const KEY_SAVED: &str = "Ключ сохранён";
pub const KEY_MISSING: &str = "Ключ не задан";
pub const KEY_PLACEHOLDER: &str = "Вставьте ключ";
pub const SAVE: &str = "Сохранить";
pub const DELETE: &str = "Удалить";
pub const UI_FAILED: &str = "Ошибка интерфейса. Голос продолжает работать.";
pub const UI_RETRY: &str = "Показать панель снова";

pub fn first_audio(ms: u64) -> String {
    format!("Первый звук ответа: {ms} мс")
}

/// Capsule and status text for an error phase.
pub fn reason_text(code: Option<&str>) -> &'static str {
    match code {
        Some("no_network") => "Нет связи",
        Some("no_mic") => "Нет микрофона",
        Some("no_key") => "Нет ключа Gemini",
        Some("no_speaker") => "Нет динамиков",
        _ => error_text(""),
    }
}

/// Text for an error code of the core.
pub fn error_text(code: &str) -> &'static str {
    match code {
        "no_key" => "Добавьте ключ Gemini",
        "hotkey_taken" => "Сочетание занято",
        "hotkey_invalid" => "Неверное сочетание",
        "io" => "Не удалось сохранить настройки.",
        "keychain" => "Хранилище ключей недоступно. Ключ не сохранён.",
        "empty_value" => "Введите ключ.",
        "unknown_name" => "Неизвестный ключ.",
        _ => "Не удалось выполнить действие.",
    }
}

/// Sample texts of the headless UI scenes, never shown to a user.
#[cfg(any(test, feature = "ui-check"))]
pub mod sample {
    pub const QUESTION: &str = "Какая сегодня погода в Гамбурге?";
    pub const ANSWER: &str =
        "Сейчас плюс четыре, облачно, к вечеру обещают небольшой дождь. Зонт лучше взять с собой.";
    pub const REQUEST: &str = "Открой почту.";
}
