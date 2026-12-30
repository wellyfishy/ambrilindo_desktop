import { locale, t } from "$lib/i18n.svelte";
import type { SyncQueueEntry, UnsentChanges } from "./types";

const number = { format: (n: number) => n.toLocaleString(locale()) };

/** "3 hasil dan bagan 1 nomor tanding", or "" when nothing is missing. */
export function missedLabel(u: UnsentChanges): string {
  return [u.results && `${number.format(u.results)} hasil`, u.categories && `bagan ${number.format(u.categories)} nomor tanding`].filter(Boolean).join(" dan ");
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
      return "Laptop ini tidak bisa menghubungi web";
    case "missing":
      return "Partai ini belum ada di web";
    case "refused":
      return "Web belum mengizinkan laptop ini mengirim ke event itu";
    case "busy":
      return "Web sedang sibuk atau bermasalah";
    default:
      return error?.trim() || "Web menolak data ini";
  }
}

/** What a queued message is. */
export function rowTitle(item: Pick<SyncQueueEntry, "endpoint" | "payload">): string {
  const e = item.endpoint;
  if (e.includes("final-result")) return "Juara";
  if (e.includes("reopen")) return "Partai dibuka lagi";
  if (e.includes("result")) return "Hasil partai";
  if (e.includes("tatami-status")) return "Tatami live";
  if (e.includes("status")) return "Partai dimulai";
  if (e.includes("push-bagan")) return item.payload.includes('"prune_categories"') ? "Bagan dihapus" : "Bagan";
  return e;
}

/** "Tatami 2 • Babak 1 partai 3 • 5 - 2 • AKA menang" */
export function rowDetail(item: SyncQueueEntry): string {
  const winner = { "Aka (Merah)": "AKA menang", "Ao (Biru)": "AO menang", Draw: "Seri" }[item.winner ?? ""] ?? item.winner;
  return [item.ring && `Tatami ${item.ring}`, item.round && item.urutan && `Babak ${item.round} partai ${item.urutan}`, item.score, winner].filter(Boolean).join(" • ");
}

export type RowState = { key: "sent" | "skipped" | "waiting" | "stuck" | "refused"; label: string };

export function rowState(status: string, error: string | null): RowState {
  // a row that really went out has no error any more; "Lewati" leaves it
  if (status === "synced") return error ? { key: "skipped", label: "Dilewati" } : { key: "sent", label: "Terkirim" };
  // already on the web through "Kirim semua hasil"
  if (status === "superseded") return { key: "sent", label: "Terkirim sekaligus" };
  // left over from the old sender, which skipped refused rows; outside the queue now
  if (status === "abandoned") return { key: "refused", label: "Ditolak web" };
  return error ? { key: "stuck", label: "Belum terkirim" } : { key: "waiting", label: "Menunggu" };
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
  const data = `${number.format(s.waiting)} data`;
  const waiting = s.waiting > 0 ? `${data} menunggu` : "";
  const missed = missedLabel(s.missed);
  if (s.auth === "none") return { tone: "warn", title: "Butuh lisensi aktif untuk mengirim ke web", detail: waiting && `${waiting}, tetap tersimpan`, action: "license", button: "Buka lisensi" };
  if (!s.linked) return { tone: "warn", title: "Event ini belum terhubung ke web", detail: "", action: "link", button: "Hubungkan" };
  if (s.blocked) return { tone: "bad", title: "Web menolak laptop ini", detail: s.blocked, action: "retry", button: "Coba lagi" };
  if (!s.live) {
    const title = missed ? `${missed} belum ada di web` : waiting ? `${data} belum terkirim` : "Skor belum dikirim ke web";
    return { tone: missed || waiting ? "warn" : "off", title, detail: "", action: "live", button: "Nyalakan" };
  }
  if (s.held) {
    const trouble = troubleOf(s.held);
    if (trouble === "missing") return { tone: "bad", title: reasonText(s.held), detail: waiting, action: "bagan", button: "Kirim bagan" };
    const title = trouble === "offline" ? "Tidak tersambung ke web" : trouble === "other" ? "Web menolak satu data" : reasonText(s.held);
    return { tone: trouble === "offline" || trouble === "busy" ? "warn" : "bad", title, detail: trouble === "other" ? [reasonText(s.held), waiting].filter(Boolean).join(" • ") : waiting, action: "retry", button: "Coba lagi" };
  }
  if (!s.auto) return { tone: "warn", title: waiting ? `${data} menunggu dikirim` : "Kirim otomatis sedang mati", detail: "", action: waiting ? "retry" : "auto", button: waiting ? "Kirim sekarang" : "Nyalakan" };
  if (waiting) return { tone: "busy", title: `Mengirim ${data}`, detail: "" };
  if (missed) return { tone: "warn", title: `${missed} belum ada di web`, detail: "", action: "missed", button: "Kirim sekarang" };
  return { tone: "good", title: s.sent ? "Semua sudah terkirim" : "Siap mengirim skor ke web", detail: "" };
}
