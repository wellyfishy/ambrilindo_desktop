/** Moving, sizing, turning and lining up elements. Millimetres, y goes down, angles clockwise. */
import type { DesignElement } from "./types";

export interface Box { x: number; y: number; w: number; h: number }
export type Placed = Box & { id: string; rot?: number };
/** Corner or side that is pulled: n, e, s, w and what is between them. */
export type Handle = "nw" | "n" | "ne" | "e" | "se" | "s" | "sw" | "w";
export interface Guide { axis: "x" | "y"; at: number; from: number; to: number }

export const MIN_SIZE = 1;
const rad = (deg: number) => (deg * Math.PI) / 180;
export const tidy = (n: number) => Math.round(n * 100) / 100;

/** Upright box around an element, also when it is turned. */
export function bounds(e: Box & { rot?: number }): Box {
  if (!e.rot) return { x: e.x, y: e.y, w: e.w, h: e.h };
  const c = Math.abs(Math.cos(rad(e.rot))), s = Math.abs(Math.sin(rad(e.rot)));
  const w = e.w * c + e.h * s, h = e.w * s + e.h * c;
  return { x: e.x + e.w / 2 - w / 2, y: e.y + e.h / 2 - h / 2, w, h };
}

export function around(list: (Box & { rot?: number })[]): Box {
  const all = list.map(bounds);
  const x = Math.min(...all.map((b) => b.x)), y = Math.min(...all.map((b) => b.y));
  return { x, y, w: Math.max(...all.map((b) => b.x + b.w)) - x, h: Math.max(...all.map((b) => b.y + b.h)) - y };
}

/**
 * How far a box still has to go to lie in line with something else, and the lines that show it.
 * The middle of the sheet and its edges count too.
 */
export function snap(box: Box, others: Box[], sheet: { w: number; h: number }, near: number, edges: { x?: ("start" | "mid" | "end")[]; y?: ("start" | "mid" | "end")[] } = {}): { dx: number; dy: number; guides: Guide[] } {
  const run = (axis: "x" | "y") => {
    const size = axis === "x" ? "w" : "h";
    const cross = axis === "x" ? "y" : "x", crossSize = axis === "x" ? "h" : "w";
    const mine = (edges[axis] ?? ["start", "mid", "end"]).map((k) => box[axis] + (k === "start" ? 0 : k === "mid" ? box[size] / 2 : box[size]));
    const lines = [
      ...[0, sheet[size] / 2, sheet[size]].map((at) => ({ at, from: 0, to: sheet[crossSize] })),
      ...others.flatMap((o) => [o[axis], o[axis] + o[size] / 2, o[axis] + o[size]].map((at) => ({ at, from: o[cross], to: o[cross] + o[crossSize] }))),
    ];
    let best: number | null = null;
    for (const m of mine) for (const l of lines) if (Math.abs(l.at - m) <= near && (best === null || Math.abs(l.at - m) < Math.abs(best))) best = l.at - m;
    if (best === null) return { d: 0, guides: [] as Guide[] };
    const guides = new Map<number, Guide>();
    for (const m of mine) for (const l of lines) {
      if (Math.abs(l.at - m - best) > 0.02) continue;
      const g = guides.get(tidy(l.at)) ?? { axis, at: l.at, from: box[cross], to: box[cross] + box[crossSize] };
      guides.set(tidy(l.at), { ...g, from: Math.min(g.from, l.from), to: Math.max(g.to, l.to) });
    }
    return { d: best, guides: [...guides.values()] };
  };
  const x = run("x"), y = run("y");
  return { dx: x.d, dy: y.d, guides: [...x.guides, ...y.guides] };
}

/** Pulls a handle by (dx, dy); the opposite side stays where it is, also when it is turned. */
export function resize<T extends Box & { rot?: number }>(e: T, handle: Handle, dx: number, dy: number, keepShape = false, min = MIN_SIZE): T {
  const a = rad(e.rot ?? 0), cos = Math.cos(a), sin = Math.sin(a);
  const lx = dx * cos + dy * sin, ly = -dx * sin + dy * cos;
  const sx = handle.includes("e") ? 1 : handle.includes("w") ? -1 : 0;
  const sy = handle.includes("s") ? 1 : handle.includes("n") ? -1 : 0;
  let w = Math.max(min, e.w + sx * lx), h = Math.max(min, e.h + sy * ly);
  if (keepShape && sx && sy) {
    const k = Math.max(min / Math.min(e.w, e.h), ((w / e.w) * e.w ** 2 + (h / e.h) * e.h ** 2) / (e.w ** 2 + e.h ** 2));
    w = e.w * k;
    h = e.h * k;
  }
  // Middle of the element: half of what was added, in its own direction
  const mx = (sx * (w - e.w)) / 2, my = (sy * (h - e.h)) / 2;
  const cx = e.x + e.w / 2 + mx * cos - my * sin, cy = e.y + e.h / 2 + mx * sin + my * cos;
  return { ...e, x: cx - w / 2, y: cy - h / 2, w, h };
}

/** Everything in `list` goes along when the box around it changes size; k = how much larger. */
export function scaleAll(list: DesignElement[], from: Box, to: Box): DesignElement[] {
  const k = to.w / from.w;
  return list.map((e) => sized({ ...e, x: to.x + (e.x - from.x) * k, y: to.y + (e.y - from.y) * k }, k));
}

/** An element k times as large, with everything in it. The place stays. */
export function sized<T extends DesignElement>(e: T, k: number): T {
  const out = { ...e, w: e.w * k, h: e.h * k } as DesignElement;
  if (out.type === "text") {
    out.size *= k;
    if (out.pad) out.pad = [out.pad[0] * k, out.pad[1] * k];
    if (out.radius) out.radius *= k;
  } else if (out.type === "data") out.style = { ...out.style, scale: (out.style?.scale ?? 1) * k };
  else if (out.type === "image") {
    if (out.pad) out.pad *= k;
    if (out.radius) out.radius *= k;
  }
  return out as T;
}

export type Align = "left" | "center" | "right" | "top" | "middle" | "bottom";
/** Distance everything has to go; one element alone lines up with the sheet. */
export function alignBy(items: Placed[], how: Align, sheet: { w: number; h: number }): Map<string, { dx: number; dy: number }> {
  const area = items.length > 1 ? around(items) : { x: 0, y: 0, ...sheet };
  return new Map(
    items.map((e) => {
      const b = bounds(e);
      const dx = how === "left" ? area.x - b.x : how === "right" ? area.x + area.w - b.x - b.w : how === "center" ? area.x + (area.w - b.w) / 2 - b.x : 0;
      const dy = how === "top" ? area.y - b.y : how === "bottom" ? area.y + area.h - b.y - b.h : how === "middle" ? area.y + (area.h - b.h) / 2 - b.y : 0;
      return [e.id, { dx, dy }];
    }),
  );
}

/** The same space between three or more elements; the outer two stay. */
export function spread(items: Placed[], axis: "x" | "y"): Map<string, { dx: number; dy: number }> {
  const size = axis === "x" ? "w" : "h";
  const list = items.map((e) => ({ id: e.id, b: bounds(e) })).sort((p, q) => p.b[axis] + p.b[size] / 2 - q.b[axis] - q.b[size] / 2);
  const out = new Map<string, { dx: number; dy: number }>();
  if (list.length < 3) return out;
  const first = list[0].b, last = list[list.length - 1].b;
  const gap = (last[axis] + last[size] - first[axis] - list.reduce((n, i) => n + i.b[size], 0)) / (list.length - 1);
  let at = first[axis];
  for (const { id, b } of list) {
    out.set(id, axis === "x" ? { dx: at - b.x, dy: 0 } : { dx: 0, dy: at - b.y });
    at += b[size] + gap;
  }
  return out;
}

/** Angle from the middle of an element to the pointer; stays on every 45 degrees when it is near. */
export function turnTo(e: Box, px: number, py: number, exact = false): number {
  const deg = (Math.atan2(py - e.y - e.h / 2, px - e.x - e.w / 2) * 180) / Math.PI + 90;
  const full = ((deg % 360) + 360) % 360;
  const nearest = Math.round(full / 45) * 45;
  return tidy(!exact && Math.abs(full - nearest) < 4 ? nearest % 360 : full);
}
