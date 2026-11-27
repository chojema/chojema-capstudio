import { invoke } from "@tauri-apps/api/core";
import { defineMessages, setupLanguage } from "../../../shared/i18n/i18n";

const messages = defineMessages({
  ko: { tagline: "화면 녹화 편집기" },
  en: { tagline: "Screen recording editor" },
});

window.addEventListener("DOMContentLoaded", async () => {
  setupLanguage(document.querySelector<HTMLSelectElement>("#lang")!, messages);
  const el = document.querySelector("#version");
  if (el) el.textContent = `v${await invoke<string>("app_version")}`;
});
