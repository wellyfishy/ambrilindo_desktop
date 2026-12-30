import { language, t, type Language } from "./i18n.svelte";
import en from "./lang/host.en.json";

/**
 * The Rust side, the licence server and the website answer in Indonesian, also to other laptops,
 * so their messages are translated where they are shown: `reason(err)` does it for errors.
 * `lang/host.<language>.json` holds them; `{}` stands for what differs. A message that is not in
 * the list is shown as it came, and "Gagal …: detail" keeps its detail.
 */
const FILES: Partial<Record<Language, Record<string, string>>> = { en };

const escape = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
const compile = (words: Record<string, string>) =>
  Object.entries(words)
    // the more a message says itself, the earlier it is tried: "Modul {} terkunci. {}" is vague
    .sort(([a], [b]) => b.replaceAll("{}", "").length - a.replaceAll("{}", "").length)
    .map(([id, text]) => ({ find: new RegExp(`^${id.split("{}").map(escape).join("(.*?)")}$`, "s"), text }));
const compiled = new Map<Language, ReturnType<typeof compile>>();

export function hostWords(message: string): string {
  const lang = language();
  const words = FILES[lang];
  if (!words || !message) return message;
  if (!compiled.has(lang)) compiled.set(lang, compile(words));
  for (const { find, text } of compiled.get(lang)!) {
    const m = message.match(find);
    if (!m) continue;
    let i = 0;
    // what differs can be a message itself: "… belum dihapus. Web tidak bisa dihubungi."
    return text.replace(/\{\}/g, () => hostWords(m[++i]));
  }
  const failed = message.match(/^Gagal [^:]+: (.+)$/s);
  return failed ? t("Ini belum berhasil: {detail}", { detail: hostWords(failed[1]) }) : message;
}
