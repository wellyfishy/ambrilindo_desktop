/** New elements, as they come from the panels. */
import type { DesignStore } from "./store.svelte";
import { newId, type DesignElement, type ImageElement, type ShapeElement, type ShapeKind, type TextElement } from "./types";

const INTER = "'Inter Cetak', 'Segoe UI', sans-serif";
const OSWALD = "'Oswald Cetak', 'Arial Narrow', sans-serif";
export const FAMILY = { inter: INTER, oswald: OSWALD, roboto: "'Roboto Cetak', Arial, sans-serif", impact: "'Impact', sans-serif", script: "'Segoe Script', cursive", bahn: "'Bahnschrift', sans-serif", georgia: "'Georgia', serif" };

export const words = (text: string, o: Partial<TextElement> = {}): TextElement => ({ id: newId("text"), type: "text", x: 0, y: 0, w: 100, h: 10, text, font: INTER, size: 14, weight: 400, color: "#0f172a", align: "center", line: 1.25, ...o });
export const shape = (kind: ShapeKind, o: Partial<ShapeElement> = {}): ShapeElement => ({ id: newId("shape"), type: "shape", shape: kind, x: 0, y: 0, w: 40, h: 40, fill: "#dc2626", ...o });
export const image = (src: string, o: Partial<ImageElement> = {}): ImageElement => ({ id: newId("image"), type: "image", x: 0, y: 0, w: 50, h: 50, src, fit: "contain", ...o });

/** Colour that can be read on this paper: covers have a dark picture behind the words. */
export const inkFor = (store: DesignStore) => {
  const p = store.activePage;
  return p && (p.kind === "cover" || p.kind === "back") && store.here.some((e) => e.type === "image" && e.locked) ? "#ffffff" : "#0f172a";
};

/**
 * Puts new elements on the sheet that is worked on, in the middle of what one sees of it. A
 * second one does not land exactly on the first.
 */
export function put(store: DesignStore, list: DesignElement[], at?: { x: number; y: number }): boolean {
  if (!store.openInView()) return false;
  const page = store.activePage!, el = store.sheetEl!;
  const right = Math.max(...list.map((e) => e.x + e.w)), low = Math.max(...list.map((e) => e.y + e.h));
  if (!at) {
    const r = el.getBoundingClientRect(), mm = r.height / page.h;
    const from = Math.max(0, -(r.top - 130) / mm), to = Math.min(page.h, (window.innerHeight - r.top) / mm);
    at = { x: page.w / 2, y: to - from > low ? (from + to) / 2 : Math.min(page.h / 2, Math.max(low / 2, from)) };
  }
  let dx = at.x - right / 2, dy = Math.max(2, Math.min(page.h - low - 2, at.y - low / 2));
  while (store.here.some((e) => Math.abs(e.x - list[0].x - dx) < 0.5 && Math.abs(e.y - list[0].y - dy) < 0.5)) {
    // Never off the paper
    if (dx + 5 + right > page.w - 2 || dy + 5 + low > page.h - 2) break;
    dx += 5;
    dy += 5;
  }
  const g = list.length > 1 ? newId("g") : undefined;
  store.add(list.map((e) => ({ ...e, x: e.x + dx, y: e.y + dy, group: g })));
  return true;
}
