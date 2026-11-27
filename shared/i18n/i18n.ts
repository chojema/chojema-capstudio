export type Lang = "ko" | "en";
type Messages<K extends string> = Record<Lang, Record<K, string>>;

/** Korean is the default; English is the alternative. */
export const LANG_NAMES: Record<Lang, string> = { ko: "한국어", en: "English" };

// shortcut: saved per app (each app has its own webview storage); move to a shared settings file when the apps share preferences.
const STORAGE_KEY = "capstudio.lang";

const common = defineMessages({
  ko: { language: "언어" },
  en: { language: "Language" },
});

/** Both languages must define the same keys, so a missing translation fails the build. */
export function defineMessages<K extends string>(messages: Messages<K>): Messages<K> {
  return messages;
}

export function currentLang(): Lang {
  return localStorage.getItem(STORAGE_KEY) === "en" ? "en" : "ko";
}

function applyLang(lang: Lang, messages: Messages<string>): void {
  const dict: Record<string, string> = { ...common[lang], ...messages[lang] };
  document.documentElement.lang = lang;
  document.querySelectorAll<HTMLElement>("[data-i18n]").forEach((el) => {
    const key = el.dataset.i18n!;
    el.textContent = dict[key] ?? key;
  });
}

/** Translates the page and lets the given <select> switch the language. */
export function setupLanguage<K extends string>(select: HTMLSelectElement, messages: Messages<K>): void {
  for (const [code, name] of Object.entries(LANG_NAMES)) select.add(new Option(name, code));
  select.value = currentLang();
  select.addEventListener("change", () => {
    localStorage.setItem(STORAGE_KEY, select.value);
    applyLang(currentLang(), messages);
  });
  applyLang(currentLang(), messages);
}
