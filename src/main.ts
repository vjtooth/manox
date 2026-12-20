import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { errorText, t } from "./i18n";

// The UI only shows state and sends intents; the Rust core does the work.

type KeyName = "gemini" | "openrouter";
type SecretStatus = Record<KeyName, boolean>;

const label = getCurrentWindow().label;
document.body.classList.add(label);
if (label === "capsule") initCapsule();
else initPanel();

function initCapsule() {
  const capsule = document.getElementById("capsule")!;
  capsule.setAttribute("aria-label", t("capsuleIdle"));
  capsule.hidden = false;
}

function initPanel() {
  const panel = document.getElementById("panel")!;
  const title = document.getElementById("settings-title")!;
  const error = document.getElementById("error")!;
  const template = document.getElementById("key-template") as HTMLTemplateElement;
  title.textContent = t("settingsTitle");

  const states = new Map<KeyName, HTMLElement>();
  for (const section of document.querySelectorAll<HTMLElement>("section.key")) {
    const name = section.dataset.key as KeyName;
    const keyLabel = t(name === "gemini" ? "geminiKey" : "openrouterKey");
    section.append(template.content.cloneNode(true));
    const input = section.querySelector<HTMLInputElement>(".key-input")!;
    const labelEl = section.querySelector<HTMLLabelElement>(".key-label")!;
    const save = section.querySelector<HTMLButtonElement>(".key-save")!;
    const del = section.querySelector<HTMLButtonElement>(".key-delete")!;
    input.id = `${name}-input`;
    input.placeholder = t("inputPlaceholder");
    labelEl.htmlFor = input.id;
    labelEl.textContent = keyLabel;
    save.textContent = t("save");
    save.setAttribute("aria-label", t("saveAria", { key: keyLabel }));
    del.textContent = t("delete");
    del.setAttribute("aria-label", t("deleteAria", { key: keyLabel }));
    states.set(name, section.querySelector<HTMLElement>(".key-state")!);

    const doSave = () =>
      act(invoke("secret_set", { name, value: input.value }), () => (input.value = ""));
    save.addEventListener("click", doSave);
    input.addEventListener("keydown", (e) => {
      if (e.key === "Enter") doSave();
    });
    del.addEventListener("click", () => act(invoke("secret_delete", { name })));
  }

  async function act(call: Promise<unknown>, onOk?: () => void) {
    try {
      await call;
      error.textContent = "";
      onOk?.();
    } catch (code) {
      error.textContent = errorText(code);
    }
    await refresh();
  }

  async function refresh() {
    let status: SecretStatus = { gemini: false, openrouter: false };
    try {
      status = await invoke<SecretStatus>("secret_status");
    } catch (code) {
      error.textContent = errorText(code);
    }
    for (const [name, el] of states) el.textContent = t(status[name] ? "keySaved" : "keyMissing");
  }

  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape") invoke("panel_hide");
  });
  listen<boolean>("panel-shown", (e) => {
    error.textContent = "";
    refresh();
    if (e.payload) title.focus();
  });
  panel.hidden = false;
  refresh();
  // The core opens a new panel with #settings when the tray's settings item was picked.
  if (location.hash === "#settings") title.focus();
}
