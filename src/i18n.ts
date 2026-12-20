// All user-facing UI strings. Russian is the only shipped locale in v1.
const ru = {
  capsuleIdle: "Manox: ожидание",
  settingsTitle: "Настройки",
  geminiKey: "Ключ Gemini",
  openrouterKey: "Ключ OpenRouter",
  keySaved: "Ключ сохранён",
  keyMissing: "Ключ не задан",
  save: "Сохранить",
  delete: "Удалить",
  saveAria: "Сохранить: {key}",
  deleteAria: "Удалить: {key}",
  inputPlaceholder: "Вставьте ключ",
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
