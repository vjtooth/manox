// All user-facing UI strings. Russian is the only shipped locale in v1.
const ru = {
  capsuleIdle: "Manox: ожидание",
  capsuleListening: "Manox: слушаю",
  capsuleSpeaking: "Manox: говорю",
  listening: "Слушаю…",
  statusIdle: "Ожидание",
  statusSpeaking: "Говорю",
  statusOff: "Прослушивание выключено",
  listenStart: "Начать прослушивание",
  listenStop: "Остановить прослушивание",
  tabConversation: "Разговор",
  tabSettings: "Настройки",
  turnsEmpty: "Здесь появится разговор.",
  whoUser: "Вы",
  whoTalker: "Manox",
  consentTitle: "Голос уходит в Google",
  consentText:
    "Пока прослушивание включено, звук с микрофона отправляется в Google (Gemini Live) для распознавания и ответа. Расшифровка хранится только в памяти до закрытия Manox.",
  consentAccept: "Согласен",
  consentCancel: "Отмена",
  settingsTitle: "Настройки",
  settingsDamaged: "Файл настроек был повреждён и сохранён как settings.json.bak. Используются настройки по умолчанию.",
  settingsUnreadable: "Файл настроек недоступен для чтения. Изменения не сохраняются, чтобы не затереть его.",
  consentGiven: "Звук с микрофона отправляется в Google, пока включено прослушивание.",
  consentNone: "Согласие на отправку голоса в Google не дано.",
  consentRevoke: "Отозвать согласие",
  firstAudio: "Первый звук ответа: {ms} мс",
  talkerTitle: "Голос",
  model: "Модель",
  voice: "Голос (пусто — по умолчанию)",
  hotkey: "Сочетание для разговора",
  mode: "Режим",
  modePtt: "Удерживать сочетание",
  modeAlways: "Слушать всегда",
  headphones: "Наушники (можно перебивать)",
  geminiKey: "Ключ Gemini",
  openrouterKey: "Ключ OpenRouter",
  keySaved: "Ключ сохранён",
  keyMissing: "Ключ не задан",
  save: "Сохранить",
  delete: "Удалить",
  saveAria: "Сохранить: {key}",
  deleteAria: "Удалить: {key}",
  inputPlaceholder: "Вставьте ключ",
  reason_no_network: "Нет связи",
  reason_no_mic: "Нет микрофона",
  reason_no_key: "Нет ключа Gemini",
  reason_no_speaker: "Нет динамиков",
  err_no_key: "Добавьте ключ Gemini",
  err_hotkey_taken: "Сочетание занято",
  err_hotkey_invalid: "Неверное сочетание",
  err_io: "Не удалось сохранить настройки.",
  err_keychain: "Хранилище ключей недоступно. Ключ не сохранён.",
  err_empty_value: "Введите ключ.",
  err_unknown_name: "Неизвестный ключ.",
  err_other: "Не удалось выполнить действие.",
} as const;

export type Key = keyof typeof ru;

export function t(key: Key, vars: Record<string, string> = {}): string {
  return ru[key].replace(/\{(\w+)\}/g, (_, name: string) => vars[name] ?? "");
}

export function errorText(code: unknown): string {
  const key = `err_${String(code)}`;
  return key in ru ? ru[key as Key] : ru.err_other;
}

export function reasonText(code: string | null): string {
  const key = `reason_${String(code)}`;
  return key in ru ? ru[key as Key] : ru.err_other;
}
