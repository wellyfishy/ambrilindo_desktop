import { t } from "$lib/i18n.svelte";

/**
 * Design of a printed document (channel Cetak). Every kind of sheet has one design, however many
 * sheets it takes. Places and sizes are millimetres on the whole sheet, text sizes are points.
 */

export type PageKind =
  | "cover"
  | "back"
  | "klasemen-kontingen"
  | "klasemen-perguruan"
  | "juara"
  | "roster"
  | "day-cover"
  | "bracket"
  | "custom";

interface ElementBase {
  id: string;
  /** What the list of layers calls it. */
  name?: string;
  x: number;
  y: number;
  w: number;
  h: number;
  /** Degrees, clockwise. */
  rot?: number;
  /** 0 to 1 */
  opacity?: number;
  locked?: boolean;
  /** Elements with the same group are taken together. */
  group?: string;
}

export interface TextElement extends ElementBase {
  type: "text";
  /** May hold fields such as {nama_event}. */
  text: string;
  /** The text with its fields, from before somebody typed over it. */
  auto?: string;
  /** CSS font stack */
  font: string;
  size: number;
  weight: number;
  italic?: boolean;
  underline?: boolean;
  color: string;
  align: "left" | "center" | "right";
  /** Line height as a multiple of the size. */
  line: number;
  /** Space between letters, in em. */
  spacing?: number;
  caps?: boolean;
  /** CSS text-shadow */
  shadow?: string;
  /** CSS background behind the text */
  fill?: string;
  /** The background goes around the text, not around the whole box. */
  hug?: boolean;
  /** Space inside the background: above and below, left and right (mm). */
  pad?: [number, number];
  radius?: number;
  /** Then the text gets smaller until it takes no more lines than this. */
  maxLines?: number;
}

export interface ImageElement extends ElementBase {
  type: "image";
  /** "field:…" (follows the event), "img:…" (from the app), or the path of a stored picture. */
  src: string;
  fit: "cover" | "contain";
  /** Where the picture lies in its frame, in % of the frame. Without it: in the middle, by `fit`. */
  crop?: { x: number; y: number; w: number; h: number };
  flip?: boolean;
  fill?: string;
  pad?: number;
  radius?: number;
  /** CSS box-shadow */
  shadow?: string;
}

export type ShapeKind = "rect" | "ellipse" | "triangle" | "slant" | "hexagon" | "star" | "ring" | "arrow" | "belt" | "wave" | "corner" | "burst" | "chevron" | "brush";

export interface ShapeElement extends ElementBase {
  type: "shape";
  shape: ShapeKind;
  fill?: string;
  /** Second colour: the fill runs from one to the other. */
  fill2?: string;
  /** Direction of that, in degrees. */
  angle?: number;
  stroke?: string;
  /** mm */
  strokeW?: number;
  dash?: boolean;
  radius?: number;
  shadow?: boolean;
  flip?: boolean;
}

/** Look of a list, the roster or a bracket. What it says comes from the tournament. */
export interface BlockStyle {
  /** 1 = as it comes */
  scale?: number;
  /** Bars and heads */
  head?: string;
  headText?: string;
  /** Names */
  ink?: string;
  /** Every second row, cards */
  soft?: string;
  /** Winner in a bracket */
  win?: string;
  /** Words that can be changed, by name (heads of columns, notes). */
  words?: Record<string, string>;
  /** Parts that are left out, by name. */
  hide?: string[];
  /** Cards beside each other */
  cols?: number;
}

export interface DataElement extends ElementBase {
  type: "data";
  style?: BlockStyle;
}

export type DesignElement = TextElement | ImageElement | ShapeElement | DataElement;

export interface DesignPage {
  id: string;
  kind: PageKind;
  /** Only for own pages: the others have a fixed name. */
  name?: string;
  w: number;
  h: number;
  hidden?: boolean;
  /** Colour of the paper */
  fill?: string;
  /** null = as it comes, drawn by the sheet itself. */
  elements: DesignElement[] | null;
}

export interface PrintDesign {
  version: 1;
  pages: DesignPage[];
}

export type DesignDoc = "hasil" | "roster_bagan";

export const PX_PER_MM = 96 / 25.4;
export const PT_PER_PX = 0.75;

export const SIZES = {
  cover: { w: 297, h: 167.0625, get label() { return t("Layar lebar"); } },
  landscape: { w: 297, h: 210, get label() { return t("A4 mendatar"); } },
  portrait: { w: 210, h: 297, get label() { return t("A4 tegak"); } },
} as const;
export type SizeName = keyof typeof SIZES;

/** Which paper a page is printed on. */
export function sizeName(p: Pick<DesignPage, "w" | "h">): SizeName {
  return p.w < p.h ? "portrait" : p.h < 190 ? "cover" : "landscape";
}

export const KIND_NAMES: Record<PageKind, string> = {
  get cover() { return t("Sampul depan"); },
  get back() { return t("Sampul penutup"); },
  get "klasemen-kontingen"() { return t("Juara umum kontingen"); },
  get "klasemen-perguruan"() { return t("Juara umum perguruan"); },
  get juara() { return t("Juara per bagan"); },
  get roster() { return t("Roster"); },
  get "day-cover"() { return t("Pembatas hari dan tatami"); },
  get bracket() { return t("Bagan", { ctx: "satu" }); },
  get custom() { return t("Halaman baru"); },
};

/** "Juara saja" and "Bagan saja": where a kind of page belongs. Own pages go along with the page before them. */
export function partOf(kind: PageKind): "portrait" | "landscape" | null {
  if (kind === "custom") return null;
  return kind === "roster" || kind === "day-cover" || kind === "bracket" ? "landscape" : "portrait";
}

const page = (kind: PageKind, size: SizeName): DesignPage => ({ id: kind, kind, w: SIZES[size].w, h: SIZES[size].h, elements: null });

/** The document as it comes: every sheet draws itself. */
export function plainDesign(doc: DesignDoc): PrintDesign {
  const pages =
    doc === "hasil"
      ? [
          page("cover", "cover"),
          page("klasemen-kontingen", "portrait"),
          page("klasemen-perguruan", "portrait"),
          page("juara", "portrait"),
          page("back", "cover"),
          page("roster", "landscape"),
          page("day-cover", "landscape"),
          page("bracket", "landscape"),
        ]
      : [page("cover", "cover"), page("roster", "landscape"), page("bracket", "landscape")];
  return { version: 1, pages };
}

let count = 0;
export const newId = (kind = "b") => `${kind}-${Date.now().toString(36)}${(count++ % 1296).toString(36)}${Math.floor(Math.random() * 1296).toString(36)}`;
