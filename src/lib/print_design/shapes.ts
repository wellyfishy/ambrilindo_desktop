/** Outlines of the shapes, drawn in a box of w × h mm. */
import { t } from "$lib/i18n.svelte";
import type { ShapeKind } from "./types";

export const SHAPES: { kind: ShapeKind; name: string }[] = [
  { kind: "rect", get name() { return t("Kotak", { ctx: "bentuk" }); } },
  { kind: "ellipse", get name() { return t("Lingkaran"); } },
  { kind: "triangle", get name() { return t("Segitiga"); } },
  { kind: "slant", get name() { return t("Kotak miring"); } },
  { kind: "hexagon", get name() { return t("Segi enam"); } },
  { kind: "star", get name() { return t("Bintang"); } },
  { kind: "ring", get name() { return t("Cincin"); } },
  { kind: "arrow", get name() { return t("Panah"); } },
  { kind: "chevron", get name() { return t("Tanda panah"); } },
  { kind: "belt", get name() { return t("Sabuk karate"); } },
  { kind: "wave", get name() { return t("Gelombang"); } },
  { kind: "corner", get name() { return t("Sudut"); } },
  { kind: "burst", get name() { return t("Sinar"); } },
  { kind: "brush", get name() { return t("Sapuan kuas"); } },
];

const at = (points: [number, number][], w: number, h: number) => `M${points.map(([x, y]) => `${(x * w).toFixed(3)} ${(y * h).toFixed(3)}`).join("L")}Z`;

const star = (n: number, inner: number): [number, number][] =>
  Array.from({ length: n * 2 }, (_, i) => {
    const a = (Math.PI * i) / n - Math.PI / 2;
    const r = i % 2 ? inner : 0.5;
    return [0.5 + Math.cos(a) * r, 0.5 + Math.sin(a) * r];
  });

/** A stroke of a dry brush: rough at the end, the same every time. */
const brush: [number, number][] = [
  [0.01, 0.3], [0.05, 0.12], [0.2, 0.06], [0.42, 0.09], [0.63, 0.02], [0.82, 0.07], [0.93, 0.04], [0.9, 0.15], [0.99, 0.2], [0.92, 0.29],
  [1, 0.38], [0.94, 0.47], [0.98, 0.58], [0.9, 0.64], [0.95, 0.77], [0.84, 0.8], [0.88, 0.93], [0.66, 0.9], [0.45, 0.98], [0.24, 0.91],
  [0.07, 0.95], [0.03, 0.78], [0, 0.55],
];

/** Path of a shape; null = a rectangle or an ellipse, which have an element of their own. */
export function shapePath(kind: ShapeKind, w: number, h: number): string | null {
  switch (kind) {
    case "triangle":
      return at([[0.5, 0], [1, 1], [0, 1]], w, h);
    case "slant": {
      const s = Math.min(0.45, (h * 0.35) / Math.max(w, 0.1));
      return at([[s, 0], [1, 0], [1 - s, 1], [0, 1]], w, h);
    }
    case "hexagon": {
      const s = Math.min(0.5, (h * 0.29) / Math.max(w, 0.1));
      return at([[s, 0], [1 - s, 0], [1, 0.5], [1 - s, 1], [s, 1], [0, 0.5]], w, h);
    }
    case "star":
      return at(star(5, 0.2), w, h);
    case "burst":
      return at(star(20, 0.33), w, h);
    case "brush":
      return at(brush, w, h);
    case "arrow":
      return at([[0, 0.3], [0.62, 0.3], [0.62, 0], [1, 0.5], [0.62, 1], [0.62, 0.7], [0, 0.7]], w, h);
    case "chevron":
      return at([[0, 0], [0.62, 0], [1, 0.5], [0.62, 1], [0, 1], [0.38, 0.5]], w, h);
    case "corner":
      return at([[0, 0], [1, 0], [0, 1]], w, h);
    case "wave":
      return `M0 ${h * 0.35}C${w * 0.22} ${-h * 0.15} ${w * 0.38} ${h * 0.75} ${w * 0.62} ${h * 0.35}S${w * 0.9} ${h * 0.05} ${w} ${h * 0.3}V${h}H0Z`;
    case "ring": {
      const ry = h / 2, rx = w / 2, t = Math.min(w, h) * 0.13;
      const oval = (a: number, b: number, sweep: number) => `M${rx - a} ${ry}A${a} ${b} 0 1 ${sweep} ${rx + a} ${ry}A${a} ${b} 0 1 ${sweep} ${rx - a} ${ry}Z`;
      return oval(rx, ry, 1) + oval(rx - t, ry - t, 0);
    }
    case "belt": {
      // The band, the knot, and the two ends that hang down
      const t = h * 0.34, m = w / 2, k = Math.min(h * 0.32, w * 0.12);
      return (
        `M0 ${h * 0.08}H${w}V${h * 0.08 + t}H0Z` +
        `M${m - k} 0H${m + k}L${m + k * 0.8} ${t * 1.45}H${m - k * 0.8}Z` +
        `M${m - k * 0.7} ${t * 1.4}L${m} ${t * 1.4}L${m - k * 1.1} ${h}H${m - k * 2.3}Z` +
        `M${m} ${t * 1.4}L${m + k * 0.7} ${t * 1.4}L${m + k * 2.3} ${h}H${m + k * 1.1}Z`
      );
    }
    default:
      return null;
  }
}
