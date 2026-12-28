/** Text and pictures that come from the tournament: {nama_event}, field:logo_event. */
import { AMBRILINDO_LOGO_DATA_URL, FORKI_LOGO_DATA_URL } from "$lib/assets_base64";

/** What the fields say on this sheet. */
export interface SheetFields {
  text: Record<string, string>;
  image: Record<string, string | null>;
}

export const APP_IMAGES: Record<string, string> = {
  forki: FORKI_LOGO_DATA_URL,
  ambrilindo: AMBRILINDO_LOGO_DATA_URL,
  sampul: "/img/cover/cover_clean_template.png",
};

const FIELD = /\{([a-z0-9_]+)\}/g;

export const hasField = (text: string) => /\{[a-z0-9_]+\}/.test(text);

/** An unknown name stays as it was typed. */
export function fillText(text: string, fields: SheetFields): string {
  return text.replace(FIELD, (whole, name) => fields.text[name] ?? whole);
}

/** Address of a picture; null = there is none (the event has no logo). */
export function imageUrl(src: string, fields: SheetFields, stored: Record<string, string>): string | null {
  if (src.startsWith("field:")) return fields.image[src.slice(6)] ?? null;
  if (src.startsWith("img:")) return APP_IMAGES[src.slice(4)] ?? null;
  if (/^(data:|https?:|\/img\/)/.test(src)) return src;
  return stored[src] ?? null;
}

/** Fields one can put on a sheet, with the names people know. */
export const TEXT_FIELDS: { name: string; label: string; group: "event" | "hasil" | "halaman" }[] = [
  { name: "nama_event", label: "Nama event", group: "event" },
  { name: "tanggal", label: "Tanggal", group: "event" },
  { name: "gedung", label: "Nama gedung", group: "event" },
  { name: "alamat", label: "Alamat", group: "event" },
  { name: "penyelenggara", label: "Penyelenggara", group: "event" },
  { name: "kontak", label: "Kontak", group: "event" },
  { name: "juara_umum_1", label: "Juara umum 1", group: "hasil" },
  { name: "juara_umum_2", label: "Juara umum 2", group: "hasil" },
  { name: "juara_umum_3", label: "Juara umum 3", group: "hasil" },
  { name: "medali_juara_1", label: "Medali juara umum 1", group: "hasil" },
  { name: "medali_juara_2", label: "Medali juara umum 2", group: "hasil" },
  { name: "medali_juara_3", label: "Medali juara umum 3", group: "hasil" },
  { name: "jumlah_kontingen", label: "Jumlah kontingen", group: "hasil" },
  { name: "jumlah_kelas", label: "Jumlah nomor tanding", group: "hasil" },
  { name: "jumlah_medali", label: "Jumlah medali", group: "hasil" },
  { name: "halaman", label: "Nomor halaman", group: "halaman" },
  { name: "jumlah_halaman", label: "Jumlah halaman", group: "halaman" },
];

/**
 * What differs from sheet to sheet of the same kind. Somebody who types in such a text sees the
 * name between brackets: "Kelas: [Nama bagan]".
 */
export const SHEET_FIELDS: Record<string, string> = {
  judul_bagan: "Nama bagan",
  event_bagan: "Event, gedung, tanggal",
  judul_hari: "Hari",
  jam_mulai: "Jam mulai",
  judul_pembatas: "Hari dan tatami",
  tanggal_pembatas: "Tanggal hari itu",
  urutan_lembar: "Lembar ke",
  halaman: "Nomor halaman",
  jumlah_halaman: "Jumlah halaman",
};

/** Text as it is typed: event data filled in, what differs per sheet as [name]. */
export function toTyping(text: string, fields: SheetFields): string {
  return text.replace(FIELD, (whole, name) => (SHEET_FIELDS[name] ? `[${SHEET_FIELDS[name]}]` : (fields.text[name] ?? whole)));
}
export function fromTyping(text: string): string {
  return Object.entries(SHEET_FIELDS).reduce((t, [name, label]) => t.replaceAll(`[${label}]`, `{${name}}`), text);
}

export const IMAGE_FIELDS: { name: string; label: string }[] = [
  { name: "logo_event", label: "Logo event" },
  { name: "logo_juara_1", label: "Logo juara umum 1" },
  { name: "logo_juara_2", label: "Logo juara umum 2" },
  { name: "logo_juara_3", label: "Logo juara umum 3" },
];

/** Marks a part of a sheet that draws itself, so that it can be taken over by the editor. */
export const piece = (id: string, name: string, text?: string) => ({ "data-piece": id, "data-name": name, ...(text === undefined ? {} : { "data-text": text }) });
