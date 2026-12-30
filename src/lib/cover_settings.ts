import { t } from "$lib/i18n.svelte";

/** Place of the background picture on the cover, in % of the sheet. */
export interface PictureBox { x: number; y: number; w: number; h: number }

/**
 * Settings for the landscape cover of the results booklet ("sampul").
 *
 * Text fields are overrides: `null` means "use the default", which follows the
 * event's own data (name, venue, dates, logo). Settings are remembered per event on
 * this computer (localStorage); they only affect printing.
 */
export interface CoverSettings {
  enabled: boolean;
  federasi: string | null;
  badge: string | null;
  judul: string | null;
  namaEvent: string | null;
  tempat: string | null;
  tanggal: string | null;
  showSupportedBy: boolean;
  /** "event" = kop surat logo of the event, "custom" = uploaded, "none" = no logo card. */
  logoMode: "event" | "custom" | "none";
  customLogo: string | null;
  /** Uploaded background (data URL); null = the default Ambrilindo cover template. */
  customBackground: string | null;
  /** Where the uploaded background lies on the sheet; null = in the middle, just filling it. */
  backgroundBox: PictureBox | null;
  /** Back cover: same design as the front, with a thank-you message. */
  penutupEnabled: boolean;
  penutupJudul: string | null;
  penutupPesan: string | null;
  /**
   * Days whose brackets go into "Lampiran resmi": Jadwal day ids as strings, plus "none"
   * for brackets not scheduled on any day. null = every bracket.
   */
  lampiranDays: string[] | null;
  /**
   * Signature under the recap pages (klasemen kontingen, klasemen perguruan, daftar juara):
   * e.g. the Technical Delegate. The scan (data URL) stays on this computer only.
   */
  ttdEnabled: boolean;
  ttdJabatan: string | null;
  ttdNama: string | null;
  ttdTempatTanggal: string | null;
  ttdImage: string | null;
}

/** What a recap page prints under its table; null = no signature. */
export interface SignatureInfo {
  jabatan: string;
  nama: string;
  tempatTanggal: string;
  image: string | null;
}

export const DEFAULT_TTD_JABATAN = "Technical Delegate";

export function signatureOf(s: CoverSettings): SignatureInfo | null {
  if (!s.ttdEnabled) return null;
  const nama = (s.ttdNama ?? "").trim();
  if (!nama && !s.ttdImage) return null;
  return {
    jabatan: (s.ttdJabatan ?? "").trim() || DEFAULT_TTD_JABATAN,
    nama,
    tempatTanggal: (s.ttdTempatTanggal ?? "").trim(),
    image: s.ttdImage,
  };
}

export const DEFAULT_COVER_BACKGROUND = "/img/cover/cover_clean_template.png";
export const DEFAULT_FEDERASI = "FEDERASI OLAHRAGA KARATE-DO INDONESIA";
export const DEFAULT_BADGE = "OFFICIAL MATCH RESULT BOOK";
const closingTitle = () => t("TERIMA KASIH");
const closingText = () => t("Kepada semua atlet, pelatih, official, wasit, juri, dan panitia.");

export function defaultCoverSettings(): CoverSettings {
  return {
    enabled: true,
    federasi: null,
    badge: null,
    judul: null,
    namaEvent: null,
    tempat: null,
    tanggal: null,
    showSupportedBy: true,
    logoMode: "event",
    customLogo: null,
    customBackground: null,
    backgroundBox: null,
    penutupEnabled: true,
    penutupJudul: null,
    penutupPesan: null,
    lampiranDays: null,
    ttdEnabled: false,
    ttdJabatan: null,
    ttdNama: null,
    ttdTempatTanggal: null,
    ttdImage: null,
  };
}

/** Each Cetak document keeps its own cover ("hasil" = results booklet). */
export type CoverDocument = "hasil" | "roster_bagan";
const storageKey = (eventId: number, doc: CoverDocument = "hasil") =>
  doc === "hasil" ? `ambrilindo_cover_settings_${eventId}` : `ambrilindo_cover_settings_${eventId}_${doc}`;

export function loadCoverSettings(eventId: number, doc: CoverDocument = "hasil"): CoverSettings {
  const base = defaultCoverSettings();
  try {
    const raw = localStorage.getItem(storageKey(eventId, doc));
    if (raw) return { ...base, ...JSON.parse(raw) };
  } catch (_) {}
  return base;
}

/** Returns false when the browser refused to store it (e.g. a very large image). */
export function saveCoverSettings(eventId: number, settings: CoverSettings, doc: CoverDocument = "hasil"): boolean {
  try {
    localStorage.setItem(storageKey(eventId, doc), JSON.stringify(settings));
    return true;
  } catch (_) {
    return false;
  }
}

export function clearCoverSettings(eventId: number, doc: CoverDocument = "hasil") {
  try {
    localStorage.removeItem(storageKey(eventId, doc));
  } catch (_) {}
}

const MONTHS = {
  Januari: () => t("Januari"),
  Februari: () => t("Februari"),
  Maret: () => t("Maret"),
  April: () => t("April"),
  Mei: () => t("Mei"),
  Juni: () => t("Juni"),
  Juli: () => t("Juli"),
  Agustus: () => t("Agustus"),
  September: () => t("September"),
  Oktober: () => t("Oktober"),
  November: () => t("November"),
  Desember: () => t("Desember"),
};
const months = () => Object.values(MONTHS).map((name) => name());

/** Dates that the main program writes ("5 Januari 2026") in the language of the screen. */
export const translateMonth = (text: string): string => text.replace(/\b\p{Lu}\p{Ll}+(?= \d{4})/u, (word) => MONTHS[word as keyof typeof MONTHS]?.() ?? word);

function parseIsoDate(s: string): { d: number; m: number; y: number } | null {
  const m = /^(\d{4})-(\d{2})-(\d{2})/.exec(s.trim());
  if (!m) return null;
  return { y: Number(m[1]), m: Number(m[2]), d: Number(m[3]) };
}

/**
 * "2026-10-03" -> "3 Oktober 2026"; "2026-10-03 s.d 2026-10-04" -> "3 - 4 Oktober 2026".
 * Anything that is not an ISO date is returned unchanged.
 */
export function formatTanggalIndonesia(raw: string | null | undefined): string {
  if (!raw) return "";
  const parts = raw.split(/\s+s\.d\.?\s+/i);
  const a = parseIsoDate(parts[0] || "");
  if (!a) return raw;
  const fmt = (x: { d: number; m: number; y: number }) => `${x.d} ${months()[x.m - 1] || ""} ${x.y}`;
  if (parts.length < 2) return fmt(a);
  const b = parseIsoDate(parts[parts.length - 1]);
  if (!b) return fmt(a);
  if (a.y === b.y && a.m === b.m) return `${a.d} - ${b.d} ${months()[a.m - 1]} ${a.y}`;
  if (a.y === b.y) return `${a.d} ${months()[a.m - 1]} - ${fmt(b)}`;
  return `${fmt(a)} - ${fmt(b)}`;
}

export interface CoverEventDefaults {
  namaEvent: string;
  tempat: string;
  tanggalRaw: string;
}

/** The text actually shown on the cover: overrides first, then event data. */
export function resolveCoverText(settings: CoverSettings, ev: CoverEventDefaults) {
  const multiDay = /\s+s\.d\.?\s+/i.test(ev.tanggalRaw || "");
  const tanggalFormatted = formatTanggalIndonesia(ev.tanggalRaw);
  return {
    federasi: settings.federasi ?? DEFAULT_FEDERASI,
    badge: settings.badge ?? DEFAULT_BADGE,
    judul: settings.judul ?? (multiDay ? t("RESULT MATCH: ALL DAYS") : t("RESULT MATCH: DAY 1")),
    namaEvent: settings.namaEvent ?? (ev.namaEvent || "").toUpperCase(),
    tempat: settings.tempat ?? ev.tempat ?? "",
    tanggal: settings.tanggal ?? (tanggalFormatted ? t("Tanggal {date}", { date: tanggalFormatted }) : ""),
    penutupJudul: settings.penutupJudul ?? closingTitle(),
    penutupPesan: settings.penutupPesan ?? closingText(),
  };
}
