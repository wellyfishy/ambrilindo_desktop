/** What the keyboard, the bars and the menu can do with the chosen elements. */
import { t } from "$lib/i18n.svelte";
import { around, bounds, alignBy, spread, type Align } from "./geometry";
import type { DesignStore } from "./store.svelte";
import { newId, type DesignElement, type ImageElement } from "./types";

const CLIP = "ambrilindo-desain:";
let clip: DesignElement[] = [];
/** How often the same thing was pasted: every next one lies a little further. */
let pasted = 0;

export const hasClip = () => clip.length > 0;

export function copy(store: DesignStore): string {
  const list = store.chosen.filter((e) => e.type !== "data");
  if (!list.length) return "";
  clip = list.map((e) => ({ ...e }));
  pasted = 0;
  return CLIP + JSON.stringify(clip);
}
/** True when `text` came out of the editor, also from another window. */
export function readClip(text: string): boolean {
  if (!text.startsWith(CLIP)) return false;
  try {
    const list = JSON.parse(text.slice(CLIP.length)) as DesignElement[];
    if (JSON.stringify(list) !== JSON.stringify(clip)) {
      clip = list;
      pasted = 0;
    }
    return clip.length > 0;
  } catch {
    return false;
  }
}
export function paste(store: DesignStore) {
  if (!clip.length || !store.active) return;
  pasted++;
  const page = store.activePage!;
  let list = store.copies(clip, pasted * 4);
  // From a larger sheet: into view
  const b = around(list);
  const dx = Math.min(0, page.w - b.x - b.w) || Math.max(0, -b.x), dy = Math.min(0, page.h - b.y - b.h) || Math.max(0, -b.y);
  if (b.w <= page.w && b.h <= page.h) list = list.map((e) => ({ ...e, x: e.x + dx, y: e.y + dy }));
  store.add(list);
  void store.fetchPictures();
}
export function cut(store: DesignStore): string {
  const text = copy(store);
  store.removeChosen();
  return text;
}
export function duplicate(store: DesignStore) {
  const list = store.chosen;
  if (list.some((e) => e.type !== "data")) store.add(store.copies(list, 4));
}

export function toggleLock(store: DesignStore) {
  const on = store.chosen.some((e) => !e.locked);
  store.update((e) => ({ ...e, locked: on || undefined }));
}
export function group(store: DesignStore) {
  const list = store.chosen;
  if (list.length < 2) return;
  const id = isGroup(store) ? undefined : newId("g");
  store.update((e) => ({ ...e, group: id }));
}
export function isGroup(store: DesignStore): boolean {
  const list = store.chosen;
  return list.length > 1 && !!list[0].group && list.every((e) => e.group === list[0].group);
}

/** Front and back: the last element of a sheet lies on top. */
export function order(store: DesignStore, how: "front" | "forward" | "backward" | "back") {
  const all = store.here;
  const ids = new Set(store.selected);
  const mine = all.filter((e) => ids.has(e.id)), rest = all.filter((e) => !ids.has(e.id));
  if (!mine.length || !rest.length) return;
  const top = all.findLastIndex((e) => ids.has(e.id)), low = all.findIndex((e) => ids.has(e.id));
  // How many of the others lie under it afterwards
  const under = all.slice(0, how === "forward" ? top : low).filter((e) => !ids.has(e.id)).length;
  // A background stays behind everything
  const floor = rest.filter((e) => e.locked && rest.indexOf(e) === 0).length;
  const at = how === "front" ? rest.length : how === "back" ? Math.min(floor, under) : how === "forward" ? Math.min(rest.length, under + 1) : Math.max(0, under - 1);
  const next = [...rest.slice(0, at), ...mine, ...rest.slice(at)];
  if (next.some((e, i) => e !== all[i])) store.setElements(next);
}

const shift = (store: DesignStore, by: Map<string, { dx: number; dy: number }>) =>
  store.update((e) => {
    const d = by.get(e.id);
    return d && !e.locked ? { ...e, x: e.x + d.dx, y: e.y + d.dy } : e;
  });
export function align(store: DesignStore, how: Align) {
  const page = store.activePage;
  if (!page) return;
  const list = store.chosen.map((e) => store.real(e));
  if (isGroup(store)) {
    // A group is one thing: all of it goes the same way
    const [d] = alignBy([{ ...around(list), id: "all" }], how, page).values();
    return shift(store, new Map(list.map((e) => [e.id, d])));
  }
  shift(store, alignBy(list, how, page));
}
export const distribute = (store: DesignStore, axis: "x" | "y") => shift(store, spread(store.chosen.map((e) => store.real(e)), axis));

/** With the arrow keys */
export const nudge = (store: DesignStore, dx: number, dy: number) => store.update((e) => (e.locked ? e : { ...e, x: e.x + dx, y: e.y + dy }), "nudge");

/** A picture over the whole sheet, behind everything. The old background goes. */
export function asBackground(store: DesignStore, id: string) {
  const page = store.activePage;
  const e = store.here.find((x) => x.id === id);
  if (!page || e?.type !== "image") return;
  const rest = store.here.filter((x) => x.id !== id && !isBackground(x, page));
  const back: ImageElement = { ...e, x: 0, y: 0, w: page.w, h: page.h, rot: undefined, crop: undefined, fit: "cover", pad: undefined, radius: undefined, shadow: undefined, fill: undefined, group: undefined, locked: true, name: t("Gambar latar") };
  store.setElements([back, ...rest]);
}
export const isBackground = (e: DesignElement, page: { w: number; h: number }) => {
  const b = bounds(e);
  return e.type === "image" && !!e.locked && b.x <= 0.5 && b.y <= 0.5 && b.x + b.w >= page.w - 0.5 && b.y + b.h >= page.h - 0.5;
};
/** Out of the background again: a picture like the others. */
export function fromBackground(store: DesignStore, id: string) {
  const page = store.activePage;
  if (page) store.update((e) => ({ ...e, locked: undefined, name: undefined, x: page.w * 0.15, y: page.h * 0.15, w: page.w * 0.7, h: page.h * 0.7 }), "", [id]);
}
