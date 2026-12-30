import { locale, t } from "$lib/i18n.svelte";
import { hostWords } from "$lib/host_words";
import type { SyncQueueEntry, UnsentChanges } from "./types";

const number = { format: (n: number) => n.toLocaleString(locale()) };

/** "3 hasil dan bagan 1 nomor tanding", or "" when nothing is missing. */
export function missedLabel(u: UnsentChanges): string {
  const results = u.results ? t("{n} hasil", { n: number.format(u.results) }) : "";
  const brackets = u.categories ? t("bagan {n} nomor tanding", { n: number.format(u.categories) }) : "";
  return results && brackets ? t("{a} dan {b}", { a: results, b: brackets }) : results || brackets;
}

export type Trouble = "offline" | "missing" | "refused" | "busy" | "other";

/** Why the web did not take something, from the raw error of the sender. */
export function troubleOf(error: string | null | undefined): Trouble {
  const e = (error ?? "").toLowerCase();
  const status = Number(e.match(/\bhttp (\d{3})/)?.[1] ?? 0);
  if (status === 404) return "missing";
  if (status === 401 || status === 403) return "refused";
  if (status >= 500 || status === 429 || status === 408) return "busy";
  if (status) return "other";
  return /error sending request|timed? ?out|timeout|connect|koneksi|menghubungkan|dns/.test(e) ? "offline" : "other";
}

/** The same in plain words. What nobody foresaw is shown as it is, never hidden. */
export function reasonText(error: string | null | undefined): string {
  switch (troubleOf(error)) {
    case "offline":
      return t("Laptop ini tidak bisa menghubungi web");
    case "missing":
      return t("Partai ini belum ada di web");
    case "refused":
      return t("Web belum mengizinkan laptop ini mengirim ke event itu");
    case "busy":
      return t("Web sedang sibuk atau bermasalah");
    default:
      return hostWords(error?.trim() ?? "") || t("Web menolak data ini");
  }
}

/** What a queued message is. */
export function rowTitle(item: Pick<SyncQueueEntry, "endpoint" | "payload">): string {
  const e = item.endpoint;
  if (e.includes("final-result")) return t("Juara");
  if (e.includes("reopen")) return t("Partai dibuka lagi");
  if (e.includes("result")) return t("Hasil partai");
  if (e.includes("tatami-status")) return t("Tatami live");
  if (e.includes("status")) return t("Partai dimulai");
  if (e.includes("push-bagan")) return item.payload.includes('"prune_categories"') ? t("Bagan dihapus") : t("Bagan", { ctx: "satu" });
  return e;
}

/** "Tatami 2 • Babak 1 partai 3 • 5 - 2 • AKA menang" */
export function rowDetail(item: SyncQueueEntry): string {
  const winner = { "Aka (Merah)": t("AKA menang"), "Ao (Biru)": t("AO menang"), Draw: t("Seri") }[item.winner ?? ""] ?? item.winner;
  return [item.ring && t("Tatami {number}", { number: item.ring }), item.round && item.urutan && t("Babak {round} partai {no}", { round: item.round, no: item.urutan }), item.score, winner].filter(Boolean).join(" • ");
}

export type RowState = { key: "sent" | "skipped" | "waiting" | "stuck" | "refused"; label: string };

export function rowState(status: string, error: string | null): RowState {
  // a row that really went out has no error any more; "Lewati" leaves it
  if (status === "synced") return error ? { key: "skipped", label: t("Dilewati") } : { key: "sent", label: t("Terkirim") };
  // already on the web through "Kirim semua hasil"
  if (status === "superseded") return { key: "sent", label: t("Terkirim sekaligus") };
  // left over from the old sender, which skipped refused rows; outside the queue now
  if (status === "abandoned") return { key: "refused", label: t("Ditolak web") };
  return error ? { key: "stuck", label: t("Belum terkirim") } : { key: "waiting", label: t("Menunggu") };
}

/** Local time of a database stamp (UTC): "10.24", or with the day when that is not today. */
export function stamp(text: string | null, now = new Date()): string {
  if (!text) return "";
  const at = new Date(/[zZ]|[+-]\d\d:?\d\d$/.test(text) ? text : `${text.replace(" ", "T")}Z`);
  if (Number.isNaN(at.getTime())) return "";
  const time = at.toLocaleTimeString(locale(), { hour: "2-digit", minute: "2-digit" });
  return at.toDateString() === now.toDateString() ? time : `${at.toLocaleDateString(locale(), { day: "numeric", month: "short" })} ${time}`;
}

export type SyncAction = "license" | "link" | "retry" | "bagan" | "live" | "auto" | "missed";

export interface SyncNow {
  /** "none": no license here. */
  auth: string;
  /** The web refused this laptop as a whole. */
  blocked: string | null;
  linked: boolean;
  live: boolean;
  auto: boolean;
  /** Rows the web has not taken yet. */
  waiting: number;
  /** Error of the row everything waits for. */
  held: string | null;
  missed: UnsentChanges;
  /** Something was sent before. */
  sent: boolean;
}

export interface SyncStatus {
  tone: "good" | "busy" | "warn" | "bad" | "off";
  title: string;
  detail: string;
  action?: SyncAction;
  /** Name of the one button. */
  button?: string;
}

/** Where this event stands with the web, and the one thing to do about it. */
export function syncStatus(s: SyncNow): SyncStatus {
  const data = t("{n} data", { n: number.format(s.waiting) });
  const waiting = s.waiting > 0 ? t("{data} menunggu", { data }) : "";
  const missed = missedLabel(s.missed);
  if (s.auth === "none") return { tone: "warn", title: t("Butuh lisensi aktif untuk mengirim ke web"), detail: waiting && t("{waiting}, tetap tersimpan", { waiting }), action: "license", button: t("Buka lisensi") };
  if (!s.linked) return { tone: "warn", title: t("Event ini belum terhubung ke web"), detail: "", action: "link", button: t("Hubungkan") };
  if (s.blocked) return { tone: "bad", title: t("Web menolak laptop ini"), detail: hostWords(s.blocked), action: "retry", button: t("Coba lagi") };
  if (!s.live) {
    const title = missed ? t("{missed} belum ada di web", { missed }) : waiting ? t("{data} belum terkirim", { data }) : t("Skor belum dikirim ke web");
    return { tone: missed || waiting ? "warn" : "off", title, detail: "", action: "live", button: t("Nyalakan") };
  }
  if (s.held) {
    const trouble = troubleOf(s.held);
    if (trouble === "missing") return { tone: "bad", title: reasonText(s.held), detail: waiting, action: "bagan", button: t("Kirim bagan") };
    const title = trouble === "offline" ? t("Tidak tersambung ke web") : trouble === "other" ? t("Web menolak satu data") : reasonText(s.held);
    return { tone: trouble === "offline" || trouble === "busy" ? "warn" : "bad", title, detail: trouble === "other" ? [reasonText(s.held), waiting].filter(Boolean).join(" • ") : waiting, action: "retry", button: t("Coba lagi") };
  }
  if (!s.auto) return { tone: "warn", title: waiting ? t("{data} menunggu dikirim", { data }) : t("Kirim otomatis sedang mati"), detail: "", action: waiting ? "retry" : "auto", button: waiting ? t("Kirim sekarang") : t("Nyalakan") };
  if (waiting) return { tone: "busy", title: t("Mengirim {data}", { data }), detail: "" };
  if (missed) return { tone: "warn", title: t("{missed} belum ada di web", { missed }), detail: "", action: "missed", button: t("Kirim sekarang") };
  return { tone: "good", title: s.sent ? t("Semua sudah terkirim") : t("Siap mengirim skor ke web"), detail: "" };
}
