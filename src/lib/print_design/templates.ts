/**
 * Ready-made designs for a whole document. "Bawaan" is the document as it always was: every
 * sheet draws itself. The others are elements like those somebody would put there by hand.
 */
import { t } from "$lib/i18n.svelte";
import { contrast, inkOn, light, mix } from "./colors";
import { FAMILY, image, shape, words } from "./make";
import type { DesignStore } from "./store.svelte";
import { KIND_NAMES, SIZES, plainDesign, type BlockStyle, type DataElement, type DesignDoc, type DesignElement, type DesignPage, type ImageElement, type PageKind, type PrintDesign, type ShapeElement, type TextElement } from "./types";

export interface Palette {
  main: string;
  /** Beside the main colour, on dark */
  accent: string;
  dark: string;
  /** The main colour as a text on white */
  deep: string;
}
export function paletteOf(main: string, second?: string): Palette {
  const accent = second && contrast(second, mix(main, "#000000", 0.72)) > 3.5 && contrast(second, main) > 1.6 ? second : light(main) > 0.35 ? "#ffffff" : "#fbbf24";
  let deep = main;
  for (let k = 0; contrast(deep, "#ffffff") < 4.6 && k < 10; k++) deep = mix(deep, "#000000", 0.14);
  return { main, accent, dark: mix(main, "#05070c", 0.86), deep };
}

interface Make {
  cover: (p: Palette, back: boolean) => { fill?: string; elements: DesignElement[] };
  dayCover: (p: Palette) => { fill?: string; elements: DesignElement[] };
  /** Head and foot around a list; `top` and `bottom` = where the list may be. */
  sheet: (p: Palette, kind: PageKind, w: number, h: number) => { fill?: string; under: DesignElement[]; over: DesignElement[]; top: number; bottom: number; side: number; style: BlockStyle };
}

const C = SIZES.cover, L = SIZES.landscape;
const box = (x: number, y: number, w: number, h: number) => ({ x, y, w, h });
const rect = (x: number, y: number, w: number, h: number, o: Partial<ShapeElement> = {}) => shape("rect", { ...box(x, y, w, h), ...o });
const text = (t: string, x: number, y: number, w: number, size: number, o: Partial<TextElement> = {}) => {
  const line = o.line ?? 1.15;
  return words(t, { ...box(x, y, w, (size * line * (o.maxLines ?? 1)) / (72 / 25.4)), size, line, align: "left", maxLines: 1, ...o });
};
/** The athletes of the Ambrilindo cover, without the rest of that picture. */
function athletes(x: number, y: number, w: number, h: number, o: Partial<ImageElement> = {}): ImageElement {
  const area = { x: 0, y: 0.262, w: 0.53, h: 0.738 }, whole = 2000 / 1125;
  const wide = w / h / whole;
  const rw = Math.min(area.w, area.h * wide), rh = rw / wide;
  const rx = area.x + (area.w - rw) / 2, ry = area.y + (area.h - rh) * 0.35;
  const n = (v: number) => Math.round(v * 1000) / 1000;
  return image("img:sampul", { ...box(x, y, w, h), name: t("Foto atlet"), fit: "cover", crop: { x: n((-rx / rw) * 100), y: n((-ry / rh) * 100), w: n(100 / rw), h: n(100 / rh) }, ...o });
}
const logo = (x: number, y: number, s: number) => image("field:logo_sampul", { ...box(x, y, s, s), name: t("Logo event") });
const forki = (x: number, y: number, s: number) => image("img:forki", { ...box(x, y, s, s), name: t("Logo FORKI") });
const ambrilindo = (x: number, y: number, h: number, o: Partial<ImageElement> = {}) => image("img:ambrilindo", { ...box(x, y, h * 2.89, h), name: t("Logo Ambrilindo"), ...o });
/** The name of Ambrilindo is black: on a dark sheet it gets a white card. */
const ambrilindoCard = (x: number, y: number, h: number) => ambrilindo(x, y, h, { w: h * 2.89 + 4, h: h + 2.6, pad: 1.3, fill: "#ffffff", radius: 1.4 });

const TITLE: Partial<Record<PageKind, string>> = { get "klasemen-kontingen"() { return t("Juara Umum Kontingen"); }, get "klasemen-perguruan"() { return t("Juara Umum Perguruan"); }, get juara() { return t("Daftar Juara"); }, get roster() { return t("Roster Pertandingan"); }, bracket: "{judul_bagan}" };
const under = (kind: PageKind) => (kind === "roster" ? "{judul_hari}   {jam_mulai}" : "{event_rapi}");
const styleOf = (p: Palette, o: BlockStyle = {}): BlockStyle => ({ head: p.deep, headText: inkOn(p.deep), soft: mix(p.main, "#ffffff", 0.93), win: mix(p.main, "#ffffff", 0.8), ...o });
const sayings = (back: boolean) => (back ? { small: "{label_sampul}", big: "{judul_penutup}", info: "{ucapan}" } : { small: "{label_sampul}", big: "{judul_sampul}", info: "{gedung_sampul}" });

const { oswald: OSWALD, inter: INTER, georgia: GEORGIA, bahn: BAHN } = FAMILY;

/** Dark, slanted, the athletes large. */
const dojo: Make = {
  cover: (p, back) => {
    const s = sayings(back);
    return {
      fill: p.dark,
      elements: [
        athletes(128, 0, 169, C.h, { locked: true }),
        shape("slant", { ...box(-70, 0, 262, C.h), fill: p.dark, locked: true }),
        shape("slant", { ...box(138, 0, 66, C.h), fill: p.main }),
        shape("slant", { ...box(153, 0, 60, C.h), fill: p.accent, opacity: 0.95 }),
        shape("slant", { ...box(-70, 0, 270, C.h), fill: p.dark, name: t("Bidang gelap") }),
        forki(14, 13, 17),
        logo(35, 13, 17),
        rect(14, 57, 22, 1.6, { fill: p.accent }),
        text(s.small, 14, 62, 118, 13, { font: OSWALD, weight: 500, color: p.accent, spacing: 0.12, caps: true }),
        text(s.big, 14, 70, 120, 46, { font: OSWALD, weight: 700, color: "#ffffff", line: 1.08, maxLines: 2, h: 35 }),
        text("{nama_event_sampul}", 14, 109, 112, 19, { font: OSWALD, weight: 500, color: "#ffffff", line: 1.2, maxLines: 2, h: 16 }),
        text(s.info, 14, 131, 104, 11.5, { font: INTER, color: "#e5e7eb", line: 1.35, maxLines: 3, h: 16 }),
        text("{tanggal_sampul}", 14, 148.5, 100, 11.5, { font: INTER, weight: 700, color: p.accent }),
      ],
    };
  },
  dayCover: (p) => ({
    fill: p.dark,
    elements: [
      shape("slant", { ...box(186, 0, 150, L.h), fill: p.main }),
      shape("slant", { ...box(172, 0, 66, L.h), fill: p.accent }),
      shape("slant", { ...box(-90, 0, 316, L.h), fill: p.dark, name: t("Bidang gelap") }),
      rect(18, 74, 26, 1.8, { fill: p.accent }),
      text(t("BAGAN"), 18, 80, 140, 24, { font: OSWALD, weight: 500, color: p.accent, spacing: 0.2 }),
      text("{judul_pembatas}", 18, 93, 165, 52, { font: OSWALD, weight: 700, color: "#ffffff" }),
      text("{nama_event}", 18, 122, 150, 18, { font: OSWALD, weight: 400, color: "#ffffff", maxLines: 2, caps: true, h: 15 }),
      text("{tanggal_pembatas}", 18, 140, 140, 13, { font: INTER, weight: 700, color: p.accent }),
    ],
  }),
  sheet: (p, kind, w, h) => {
    const low = kind === "bracket" || kind === "roster";
    const top = low ? 19 : 25;
    return {
      top: top + 5, bottom: h - 11, side: 8, style: styleOf(p, { head: p.dark, headText: "#ffffff" }),
      under: [
        rect(0, 0, w, top, { fill: p.dark, name: t("Bidang atas") }),
        shape("slant", { ...box(w - 62, 0, 22, top), fill: p.accent }),
        shape("slant", { ...box(w - 52, 0, 90, top), fill: p.main }),
        rect(0, top, w, 1, { fill: p.accent }),
      ],
      over: [
        forki(8, top / 2 - 6, 12),
        text(TITLE[kind]!, 24, top / 2 - (low ? 6.6 : 7.4), w - 92, low ? 16 : 20, { font: OSWALD, weight: 700, color: "#ffffff", caps: true }),
        text(under(kind), 24, top / 2 + (low ? 1.4 : 2.2), w - 92, 9, { font: INTER, weight: 600, color: "#e5e7eb" }),
        ambrilindoCard(w - 34, top / 2 - 4.3, 6),
        ...foot(p, w, h, "#475569"),
      ],
    };
  },
};

function foot(p: Palette, w: number, h: number, color: string, o: Partial<TextElement> = {}): DesignElement[] {
  return [
    text("{nama_event}", 8, h - 7.6, w * 0.6, 7.5, { color, weight: 600, ...o }),
    text("{halaman} / {jumlah_halaman}", w - 48, h - 7.6, 40, 7.5, { color, weight: 700, align: "right", ...o }),
  ];
}

/** White, much room, one colour. */
const bersih: Make = {
  cover: (p, back) => {
    const s = sayings(back);
    return {
      elements: [
        athletes(171, 13, 113, 141, { radius: 7 }),
        shape("ellipse", { ...box(155, 116, 42, 42), fill: p.main }),
        shape("ring", { ...box(161, 122, 30, 30), fill: "#ffffff" }),
        forki(16, 15, 15),
        logo(35, 15, 15),
        text(s.small, 16, 49, 140, 11, { font: INTER, weight: 700, color: p.deep, spacing: 0.1, caps: true }),
        text(s.big, 16, 56, 146, 44, { font: INTER, weight: 900, color: "#0f172a", line: 1.04, spacing: -0.035, maxLines: 2, h: 33 }),
        text("{nama_event_sampul}", 16, 95, 132, 17, { font: INTER, weight: 700, color: "#334155", line: 1.2, maxLines: 2, h: 14.5 }),
        rect(16, 118, 124, 0.35, { fill: "#cbd5e1" }),
        text(s.info, 16, 123, 128, 11.5, { font: INTER, color: "#334155", line: 1.4, maxLines: 2, h: 11.5 }),
        text("{tanggal_sampul}", 16, 137, 124, 11.5, { font: INTER, weight: 700, color: p.deep }),
      ],
    };
  },
  dayCover: (p) => ({
    elements: [
      shape("ellipse", { ...box(196, 42, 150, 150), fill: p.main }),
      shape("ring", { ...box(216, 62, 110, 110), fill: "#ffffff", opacity: 0.9 }),
      text(t("Bagan", { ctx: "satu" }), 22, 72, 150, 22, { font: INTER, weight: 700, color: p.deep }),
      text("{judul_pembatas}", 22, 83, 172, 46, { font: INTER, weight: 900, color: "#0f172a", spacing: -0.03 }),
      rect(22, 108, 40, 1.4, { fill: p.main }),
      text("{nama_event}", 22, 114, 160, 16, { font: INTER, weight: 600, color: "#334155", maxLines: 2, h: 14 }),
      text("{tanggal_pembatas}", 22, 131, 150, 13, { font: INTER, color: "#334155" }),
    ],
  }),
  sheet: (p, kind, w, h) => {
    const low = kind === "bracket" || kind === "roster";
    const y = low ? 7 : 10;
    return {
      top: low ? 23 : 31, bottom: h - 11, side: low ? 8 : 12, style: styleOf(p),
      under: [rect(low ? 8 : 12, y, 2.2, low ? 12 : 15, { fill: p.main })],
      over: [
        text(TITLE[kind]!, low ? 13.5 : 18, y - 0.8, w - 74, low ? 16 : 21, { font: INTER, weight: 900, color: "#0f172a", spacing: -0.03 }),
        text(under(kind), low ? 13.5 : 18, y + (low ? 7.6 : 10), w - 74, 9, { font: INTER, weight: 500, color: "#475569" }),
        forki(w - (low ? 45 : 49), y, 11),
        ambrilindo(w - (low ? 31 : 35), y + 2.2, 7),
        ...foot(p, w, h, "#475569"),
      ],
    };
  },
};

/** Black and gold, formal; the event logo in the middle. */
const GOLD = "#d4af37", GOLD2 = "#f3e3a2";
const emas: Make = {
  cover: (_, back) => {
    const s = sayings(back), M = { align: "center" as const };
    return {
      fill: "#0b0b0d",
      elements: [
        rect(7, 7, C.w - 14, C.h - 14, { fill: undefined, stroke: GOLD, strokeW: 0.8 }),
        rect(9.5, 9.5, C.w - 19, C.h - 19, { fill: undefined, stroke: GOLD, strokeW: 0.25 }),
        ...corners(C.w, C.h, 5, 15),
        text("{tulisan_atas}", 40, 20, 217, 11, { ...M, font: GEORGIA, color: GOLD2, spacing: 0.14 }),
        logo(C.w / 2 - 12, 30, 24),
        text(s.small, 48, 60, 201, 11, { ...M, font: GEORGIA, color: GOLD, spacing: 0.22, caps: true }),
        text(s.big, 26, 67, 245, 46, { ...M, font: GEORGIA, weight: 700, color: GOLD2, line: 1.12, maxLines: 1 }),
        rect(C.w / 2 - 52, 91, 42, 0.4, { fill: GOLD }),
        rect(C.w / 2 + 10, 91, 42, 0.4, { fill: GOLD }),
        shape("star", { ...box(C.w / 2 - 4, 87, 8, 8), fill: GOLD }),
        text("{nama_event_sampul}", 34, 98, 229, 21, { ...M, font: GEORGIA, weight: 700, color: "#ffffff", line: 1.2, maxLines: 2, h: 18 }),
        text(s.info, 50, 121, 197, 12, { ...M, font: GEORGIA, color: "#e7e5e4", line: 1.4, maxLines: 2, h: 12 }),
        text("{tanggal_sampul}", 60, 136, 177, 12, { ...M, font: GEORGIA, weight: 700, color: GOLD }),
      ],
    };
  },
  dayCover: () => ({
    fill: "#0b0b0d",
    elements: [
      rect(8, 8, L.w - 16, L.h - 16, { fill: undefined, stroke: GOLD, strokeW: 0.8 }),
      rect(10.5, 10.5, L.w - 21, L.h - 21, { fill: undefined, stroke: GOLD, strokeW: 0.25 }),
      ...corners(L.w, L.h, 6, 18),
      text(t("BAGAN PERTANDINGAN"), 40, 64, 217, 15, { align: "center", font: GEORGIA, color: GOLD, spacing: 0.24 }),
      text("{judul_pembatas}", 24, 76, 249, 50, { align: "center", font: GEORGIA, weight: 700, color: GOLD2 }),
      rect(L.w / 2 - 52, 106, 42, 0.4, { fill: GOLD }),
      rect(L.w / 2 + 10, 106, 42, 0.4, { fill: GOLD }),
      shape("star", { ...box(L.w / 2 - 4, 102, 8, 8), fill: GOLD }),
      text("{nama_event}", 34, 114, 229, 19, { align: "center", font: GEORGIA, weight: 700, color: "#ffffff", maxLines: 2, h: 16 }),
      text("{tanggal_pembatas}", 60, 134, 177, 13, { align: "center", font: GEORGIA, color: GOLD }),
    ],
  }),
  sheet: (_, kind, w, h) => {
    const low = kind === "bracket" || kind === "roster";
    const top = low ? 20 : 27;
    return {
      top: top + 5, bottom: h - 14, side: 10, style: { head: "#17150f", headText: GOLD2, soft: "#fbf7e9", win: "#f6e7b0" },
      under: [
        rect(5, 5, w - 10, h - 10, { fill: undefined, stroke: "#b8932a", strokeW: 0.5 }),
        rect(5, 5, w - 10, top - 4, { fill: "#0b0b0d", name: t("Bidang atas") }),
        rect(5, top + 1, w - 10, 0.9, { fill: GOLD }),
      ],
      over: [
        text(TITLE[kind]!, 38, low ? 6.6 : 9, w - 76, low ? 15 : 20, { align: "center", font: GEORGIA, weight: 700, color: GOLD2 }),
        text(under(kind), 38, low ? 13.6 : 18.5, w - 76, 9, { align: "center", font: GEORGIA, color: "#f5f5f4" }),
        forki(11, low ? 6.5 : 9.5, low ? 12 : 14),
        ambrilindoCard(w - 34, low ? 8.5 : 12, 6),
        text("{nama_event}", 12, h - 11, w * 0.6, 7.5, { font: GEORGIA, color: "#57534e" }),
        text("{halaman} / {jumlah_halaman}", w - 52, h - 11, 40, 7.5, { font: GEORGIA, weight: 700, color: "#57534e", align: "right" }),
      ],
    };
  },
};
function corners(w: number, h: number, at: number, s: number): ShapeElement[] {
  const o = { w: s, h: s, fill: GOLD };
  return [
    shape("corner", { ...o, x: at, y: at }),
    shape("corner", { ...o, x: w - at - s, y: at, rot: 90 }),
    shape("corner", { ...o, x: w - at - s, y: h - at - s, rot: 180 }),
    shape("corner", { ...o, x: at, y: h - at - s, rot: 270 }),
  ];
}

/** The rising sun with the athletes in it, and a belt along the bottom. */
const sabuk: Make = {
  cover: (p, back) => {
    const s = sayings(back);
    return {
      fill: "#fbf7f0",
      elements: [
        shape("burst", { ...box(142, -26, 210, 210), fill: mix(p.main, "#fbf7f0", 0.84) }),
        shape("ellipse", { ...box(173, 7, 128, 128), fill: p.main }),
        athletes(180, 14, 114, 114, { radius: 57 }),
        shape("belt", { ...box(0, 134, C.w, 31), fill: p.dark }),
        forki(16, 14, 16),
        logo(36, 14, 16),
        text(s.small, 16, 42, 140, 13, { font: BAHN, weight: 600, color: p.deep, spacing: 0.08, caps: true }),
        text(s.big, 16, 50, 154, 44, { font: BAHN, weight: 700, color: "#1c1917", line: 1.06, maxLines: 2, h: 33 }),
        text("{nama_event_sampul}", 16, 87, 148, 18, { font: BAHN, weight: 600, color: p.deep, line: 1.15, maxLines: 2, h: 15 }),
        text(s.info, 16, 106, 144, 12, { font: BAHN, color: "#292524", line: 1.35, maxLines: 2, h: 11.5 }),
        text("{tanggal_sampul}", 16, 119.5, 140, 12, { font: BAHN, weight: 700, color: "#292524" }),
      ],
    };
  },
  dayCover: (p) => ({
    fill: "#fbf7f0",
    elements: [
      shape("ellipse", { ...box(L.w / 2 - 66, 24, 132, 132), fill: p.main }),
      text(t("BAGAN"), 78, 62, 141, 22, { align: "center", font: BAHN, weight: 600, color: inkOn(p.main), spacing: 0.18 }),
      text("{judul_pembatas}", 91, 74, 115, 34, { align: "center", font: BAHN, weight: 700, color: inkOn(p.main), line: 1.1, maxLines: 2, h: 27 }),
      text("{tanggal_pembatas}", 93, 108, 111, 14, { align: "center", font: BAHN, color: inkOn(p.main) }),
      shape("belt", { ...box(0, 150, L.w, 36), fill: p.dark }),
      text("{nama_event}", 30, 190, 237, 15, { align: "center", font: BAHN, weight: 700, color: "#1c1917" }),
    ],
  }),
  sheet: (p, kind, w, h) => {
    const low = kind === "bracket" || kind === "roster";
    const d = low ? 13 : 17, y = low ? 5 : 7;
    return {
      top: low ? 25 : 33, bottom: h - 11, side: low ? 8 : 10, style: styleOf(p),
      under: [
        shape("ellipse", { ...box(8, y, d, d), fill: p.main }),
        shape("belt", { ...box(0, low ? 18.5 : 25, w, 6.5), fill: p.dark }),
      ],
      over: [
        image("img:forki", { ...box(8 + d * 0.2, y + d * 0.2, d * 0.6, d * 0.6), name: t("Logo FORKI") }),
        text(TITLE[kind]!, 12 + d, y + (low ? 0.4 : 1.2), w - d - 48, low ? 16 : 21, { font: BAHN, weight: 700, color: "#1c1917", caps: kind === "bracket" || undefined }),
        text(under(kind), 12 + d, y + (low ? 7.8 : 10.5), w - d - 48, 9.5, { font: BAHN, color: "#44403c" }),
        ambrilindo(w - 30, y + (low ? 2.5 : 4.5), 7.2),
        ...foot(p, w, h, "#57534e", { font: BAHN }),
      ],
    };
  },
};

/** AO against AKA. */
const BLUE = "#1d4ed8", RED = "#dc2626", NIGHT = "#0b1020";
const arena: Make = {
  cover: (_, back) => {
    const s = sayings(back), M = { align: "center" as const };
    return {
      fill: NIGHT,
      elements: [
        rect(0, 0, C.w, C.h, { fill: BLUE, fill2: "#0b2a7a", angle: 90, locked: true, name: t("Sisi biru") }),
        shape("slant", { ...box(126, 0, 240, C.h), fill: RED, fill2: "#7f1212", angle: 90, locked: true, name: t("Sisi merah") }),
        shape("slant", { ...box(121, 0, 63, C.h), fill: "#ffffff" }),
        shape("slant", { ...box(125, 0, 55, C.h), fill: NIGHT }),
        rect(0, 48, C.w, 67, { fill: NIGHT, name: t("Pita tengah") }),
        rect(0, 47, C.w / 2, 1.4, { fill: "#60a5fa" }),
        rect(C.w / 2, 114, C.w / 2, 1.4, { fill: "#f87171" }),
        forki(16, 14, 19),
        image("field:logo_sampul", { ...box(C.w - 35, 14, 19, 19), name: t("Logo event") }),
        text(s.small, 40, 52, 217, 13, { ...M, font: BAHN, weight: 600, color: "#fde047", spacing: 0.2, caps: true }),
        text(s.big, 12, 59, 273, 58, { ...M, font: BAHN, weight: 700, color: "#ffffff", line: 1.1 }),
        text("{nama_event_sampul}", 24, 86, 249, 22, { ...M, font: BAHN, weight: 600, color: "#ffffff", line: 1.18, maxLines: 2, h: 19 }),
        text(s.info, 50, 126, 197, 13, { ...M, font: BAHN, weight: 600, color: "#ffffff", fill: NIGHT, hug: true, pad: [1.6, 5], radius: 1.5, line: 1.3, maxLines: 2, h: 9.3 }),
        text("{tanggal_sampul}", 60, 146, 177, 13, { ...M, font: BAHN, weight: 700, color: NIGHT, fill: "#ffffff", hug: true, pad: [1.6, 5], radius: 1.5, line: 1.3, h: 9.3 }),
      ],
    };
  },
  dayCover: () => ({
    fill: NIGHT,
    elements: [
      rect(0, 0, L.w, L.h, { fill: BLUE, fill2: "#0b2a7a", angle: 90, locked: true, name: t("Sisi biru") }),
      shape("slant", { ...box(118, 0, 260, L.h), fill: RED, fill2: "#7f1212", angle: 90, locked: true, name: t("Sisi merah") }),
      rect(0, 67, L.w, 76, { fill: NIGHT, name: t("Pita tengah") }),
      rect(0, 66, L.w / 2, 1.6, { fill: "#60a5fa" }),
      rect(L.w / 2, 142, L.w / 2, 1.6, { fill: "#f87171" }),
      text(t("BAGAN"), 40, 72, 217, 20, { align: "center", font: BAHN, weight: 600, color: "#fde047", spacing: 0.24 }),
      text("{judul_pembatas}", 12, 82, 273, 58, { align: "center", font: BAHN, weight: 700, color: "#ffffff" }),
      text("{nama_event}", 24, 111, 249, 19, { align: "center", font: BAHN, weight: 600, color: "#ffffff", maxLines: 2, h: 16 }),
      text("{tanggal_pembatas}", 60, 130, 177, 13, { align: "center", font: BAHN, color: "#e5e7eb" }),
    ],
  }),
  sheet: (_, kind, w, h) => {
    const low = kind === "bracket" || kind === "roster";
    const top = low ? 19 : 25;
    return {
      top: top + 6, bottom: h - 12, side: 8, style: { head: NIGHT, headText: "#ffffff", soft: "#eef2ff", win: "#fef08a" },
      under: [
        rect(0, 0, w, top, { fill: NIGHT, name: t("Bidang atas") }),
        rect(0, top, w / 2, 1.8, { fill: BLUE }),
        rect(w / 2, top, w / 2, 1.8, { fill: RED }),
        rect(0, h - 2.5, w / 2, 2.5, { fill: BLUE }),
        rect(w / 2, h - 2.5, w / 2, 2.5, { fill: RED }),
      ],
      over: [
        forki(8, top / 2 - 6, 12),
        text(TITLE[kind]!, 36, top / 2 - (low ? 6.6 : 7.8), w - 72, low ? 16 : 21, { align: "center", font: BAHN, weight: 700, color: "#ffffff", caps: true }),
        text(under(kind), 36, top / 2 + (low ? 1.3 : 2.2), w - 72, 9.5, { align: "center", font: BAHN, color: "#e2e8f0" }),
        ambrilindoCard(w - 30, top / 2 - 4.3, 6),
        ...foot({} as Palette, w, h - 1.5, "#475569", { font: BAHN }),
      ],
    };
  },
};

export interface Template {
  id: string;
  name: string;
  /** Has colours of its own */
  fixed?: boolean;
  make: Make | null;
}
export const TEMPLATES: Template[] = [
  { id: "bawaan", get name() { return t("Bawaan"); }, fixed: true, make: null },
  { id: "dojo", name: "Dojo", make: dojo },
  { id: "bersih", get name() { return t("Bersih"); }, make: bersih },
  { id: "emas", get name() { return t("Emas"); }, fixed: true, make: emas },
  { id: "sabuk", get name() { return t("Matahari"); }, make: sabuk },
  { id: "arena", name: "Arena", fixed: true, make: arena },
];

const NAMES = { get text() { return t("Teks"); }, get image() { return t("Gambar"); } } as const;
/** Short names that stay the same: the pages of one template look alike, also in a file. */
const named = (list: DesignElement[]) => list.map((e, i) => ({ ...e, id: `${e.type}-${i + 1}`, ...(e.name || e.type === "shape" || e.type === "data" ? {} : { name: NAMES[e.type] }) }));

export function pageOf(t: Template, page: DesignPage, p: Palette): DesignPage {
  if (!t.make) return { ...page, fill: undefined, elements: null };
  if (page.kind === "cover" || page.kind === "back" || page.kind === "day-cover") {
    const { fill, elements } = page.kind === "day-cover" ? t.make.dayCover(p) : t.make.cover(p, page.kind === "back");
    return { ...page, fill, elements: named(elements) };
  }
  const s = t.make.sheet(p, page.kind, page.w, page.h);
  const list: DataElement = { id: "isi", type: "data", name: KIND_NAMES[page.kind], x: s.side, y: s.top, w: page.w - s.side * 2, h: s.bottom - s.top, style: s.style };
  return { ...page, fill: s.fill, elements: [...named(s.under), list, ...named(s.over).map((e) => ({ ...e, id: `atas-${e.id}` }))] };
}
/** A template for a document as it comes, to look at. */
export const designOf = (t: Template, doc: DesignDoc, p: Palette): PrintDesign => ({ version: 1, pages: plainDesign(doc).pages.map((q) => pageOf(t, q, p)) });

/** Uses the pages of `from`; own pages stay, and so do the order and what is hidden. */
export function useDesign(store: DesignStore, from: PrintDesign, wholly = false) {
  store.deselect();
  store.active = null;
  store.apply((d) => {
    if (wholly) return from;
    const look = new Map(from.pages.filter((p) => p.kind !== "custom").map((p) => [p.kind, p]));
    return { ...d, pages: d.pages.map((p) => { const t = look.get(p.kind); return t ? { ...p, fill: t.fill, elements: t.elements } : p; }) };
  });
  void store.fetchPictures();
}
