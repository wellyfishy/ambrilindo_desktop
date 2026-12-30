import en from "./lang/en.json";

/**
 * The language of the app. The code holds the Indonesian text, `t("Batal")`, and every other
 * language is one file in `lang/`, with the Indonesian text as key. `npm run i18n` lists what is
 * missing; a test fails on it. A text without translation is shown in Indonesian.
 *
 *   t("Lisensi habis {n} hari lagi", { n })    what differs goes in by name, never glued on
 *   "{n} partai": { one, other }               singular and plural, chosen by `n`, else by the first number
 *   t("Kosong", { ctx: "slot" })               key "Kosong|slot": same word, other meaning
 *
 * Call `t` where the text is shown, not in a constant outside a component: that would keep the
 * language of the first moment. In a table of labels use a getter: `get label() { return t("…"); }`.
 *
 * Not translated: what is stored, sent or compared (names, categories, statuses).
 */
export type Language = "id" | "en";
type Text = string | { one: string; other: string };
type Params = Record<string, unknown> & { ctx?: string };

const TEXTS: Partial<Record<Language, Record<string, Text>>> = { en };

const KEY = "ambrilindo_language";
/** In development `localStorage.ambrilindo_language = "[]"` puts every text in brackets: what has none is not marked. */
const BRACKETS = "[]";

const isLanguage = (v: unknown): v is Language => v === "id" || v === "en";

function read(): Language {
  try {
    // a QR code of an English laptop opens the phone in English
    const asked = typeof location !== "undefined" ? new URLSearchParams(location.search).get("lang") : null;
    if (isLanguage(asked)) {
      localStorage.setItem(KEY, asked);
      return asked;
    }
    const saved = localStorage.getItem(KEY);
    return isLanguage(saved) ? saved : "id";
  } catch {
    return "id";
  }
}

function readBrackets(): boolean {
  try {
    return import.meta.env.DEV && localStorage.getItem(KEY) === BRACKETS;
  } catch {
    return false;
  }
}

const current = $state<{ language: Language }>({ language: "id" });
const brackets = readBrackets();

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
    // the address of a QR code names a language too, and would win again at the next reload
    const url = new URL(location.href);
    if (url.searchParams.has("lang")) {
      url.searchParams.delete("lang");
      history.replaceState(history.state, "", url);
    }
  } catch {
    // Storage unavailable: the choice lasts until the app closes.
  }
}

/** For a QR code: the phone that scans it opens in the language of this laptop. */
export function withLanguage(url: string): string {
  return current.language === "id" ? url : `${url}${url.includes("?") ? "&" : "?"}lang=${current.language}`;
}

/** One of a thing? The first number among the parameters decides. */
function isOne(params: Params | undefined): boolean {
  for (const v of params?.n !== undefined ? [params.n] : Object.values(params ?? {})) {
    if (typeof v === "number" || (typeof v === "string" && /^\d[\d.,]*$/.test(v))) return String(v) === "1";
  }
  return false;
}

let sending = false;
/**
 * For what is sent to other devices, which may show another language: always Indonesian, like
 * the messages of the main program. The receiver puts it through `hostWords`.
 */
export function inIndonesian<T>(make: () => T): T {
  const before = sending;
  sending = true;
  try {
    return make();
  } finally {
    sending = before;
  }
}

export function t(id: string, params?: Params): string {
  const found = sending ? undefined : TEXTS[current.language]?.[params?.ctx ? `${id}|${params.ctx}` : id];
  const text = found === undefined ? id : typeof found === "string" ? found : isOne(params) ? found.one : found.other;
  const filled = params ? text.replace(/\{(\w+)\}/g, (all, name) => (name in params ? String(params[name] ?? "") : all)) : text;
  return brackets && !sending ? `[${filled}]` : filled;
}

/** For dates and numbers: day before month in both languages. */
export const locale = (): string => (current.language === "en" ? "en-GB" : "id-ID");

/** Always in English and never through `t`: who cannot read the app has to find it. */
export const LANGUAGE_LABEL = "Language";
export const LANGUAGES: { value: Language; label: string }[] = [
  { value: "id", label: "Indonesian" },
  { value: "en", label: "English" },
];
