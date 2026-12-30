/**
 * The language of the app. Every text a person reads is written where it is shown, in both
 * languages: `t("Batal", "Cancel")`. A text without its English does not compile.
 *
 * Not translated: what is stored or sent (names, categories, days, statuses) and karate words.
 */
export type Language = "id" | "en";

const KEY = "ambrilindo_language";

const isLanguage = (v: unknown): v is Language => v === "id" || v === "en";

function read(): Language {
  try {
    const saved = localStorage.getItem(KEY);
    return isLanguage(saved) ? saved : "id";
  } catch {
    return "id";
  }
}

const current = $state<{ language: Language }>({ language: read() });

function apply(language: Language) {
  current.language = language;
  if (typeof document !== "undefined") document.documentElement.lang = language;
}
apply(read());

// The control panel and the scoreboard are windows of their own and follow this one.
if (typeof window !== "undefined") {
  window.addEventListener("storage", (e) => {
    if (e.key === KEY && isLanguage(e.newValue)) apply(e.newValue);
  });
}

export const language = (): Language => current.language;

export function setLanguage(language: Language) {
  apply(language);
  try {
    localStorage.setItem(KEY, language);
  } catch {
    // Storage unavailable: the choice lasts until the app closes.
  }
}

export function t(id: string, en: string): string {
  return current.language === "en" ? en : id;
}

/** For dates and numbers: day before month in both languages. */
export const locale = (): string => (current.language === "en" ? "en-GB" : "id-ID");

/** Always in English and never through `t`: who cannot read the app has to find it. */
export const LANGUAGE_LABEL = "Language";
export const LANGUAGES: { value: Language; label: string }[] = [
  { value: "id", label: "Indonesian" },
  { value: "en", label: "English" },
];
