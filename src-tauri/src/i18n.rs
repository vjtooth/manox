//! Russian strings for the tray and the CLI. The UI has its own table in `src/i18n.ts`.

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

pub const SELFTEST_NO_KEY: &str = "ключ Gemini не задан";
pub const SELFTEST_REJECTED: &str = "сервер отклонил сессию";
pub const SELFTEST_TIMEOUT: &str = "нет ответа за 10 с";
pub const SELFTEST_NO_AUDIO: &str = "ответ без звука";
pub const SELFTEST_NO_TRANSCRIPT: &str = "пустая расшифровка ответа";
pub const SELFTEST_CONNECT: &str = "подключение";
pub const SELFTEST_FIRST_AUDIO: &str = "первый звук";

// ui-rune gate binary (`manox-rune`).
pub const CAPSULE_IDLE: &str = "Manox: ожидание";
pub const CAPSULE_LISTENING: &str = "Manox: слушаю";
pub const LISTENING: &str = "Слушаю…";
pub const GEMINI_KEY: &str = "Ключ Gemini";
pub const KEY_SAVED: &str = "Ключ сохранён";
pub const KEY_MISSING: &str = "Ключ не задан";
pub const KEY_ERROR: &str = "Хранилище ключей недоступно. Ключ не сохранён.";
pub const KEY_PLACEHOLDER: &str = "Вставьте ключ";
pub const SAVE: &str = "Сохранить";
pub const VOICE_FIELD: &str = "Голос (пусто — по умолчанию)";
pub const MODE: &str = "Режим";
pub const MODE_PTT: &str = "Удерживать сочетание";
pub const MODE_ALWAYS: &str = "Слушать всегда";
