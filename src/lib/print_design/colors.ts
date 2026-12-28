import type { PrintDesign } from "./types";

/** Any CSS colour as #rrggbb (or #rrggbbaa); a gradient or nothing stays as it is. */
let pixel: CanvasRenderingContext2D | null = null;
const known = new Map<string, string>();
export function hexOf(color: string | undefined): string {
  if (!color) return "";
  if (/^#[0-9a-f]{6}([0-9a-f]{2})?$/i.test(color)) return color.toLowerCase();
  if (color.includes("gradient") || color === "none") return color;
  const had = known.get(color);
  if (had) return had;
  pixel ??= Object.assign(document.createElement("canvas"), { width: 1, height: 1 }).getContext("2d", { willReadFrequently: true });
  if (!pixel) return color;
  pixel.clearRect(0, 0, 1, 1);
  pixel.fillStyle = "#000";
  pixel.fillStyle = color;
  pixel.fillRect(0, 0, 1, 1);
  const [r, g, b, a] = pixel.getImageData(0, 0, 1, 1).data;
  const hex = `#${[r, g, b, ...(a < 255 ? [a] : [])].map((n) => n.toString(16).padStart(2, "0")).join("")}`;
  known.set(color, hex);
  return hex;
}

const rgb = (hex: string) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
export const hex = (r: number, g: number, b: number) => `#${[r, g, b].map((n) => Math.max(0, Math.min(255, Math.round(n))).toString(16).padStart(2, "0")).join("")}`;
/** How light it looks, 0 to 1 */
export function light(color: string): number {
  const [r, g, b] = rgb(color).map((n) => ((n /= 255) <= 0.04045 ? n / 12.92 : ((n + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}
export const contrast = (a: string, b: string) => {
  const [x, y] = [light(a), light(b)].sort((p, q) => q - p);
  return (x + 0.05) / (y + 0.05);
};
/** White or nearly black: what can be read best on this colour */
export const inkOn = (color: string) => (contrast(color, "#ffffff") >= contrast(color, "#0f172a") ? "#ffffff" : "#0f172a");
/** Towards another colour, 0 to 1 */
export const mix = (a: string, b: string, k: number) => {
  const p = rgb(a), q = rgb(b);
  return hex(p[0] + (q[0] - p[0]) * k, p[1] + (q[1] - p[1]) * k, p[2] + (q[2] - p[2]) * k);
};

/** The colours a picture is made of, the most important first. White, grey and black do not count. */
export function mainColors(data: Uint8ClampedArray, most = 5): string[] {
  const bins = new Map<number, { n: number; r: number; g: number; b: number }>();
  for (let i = 0; i < data.length; i += 4) {
    const r = data[i], g = data[i + 1], b = data[i + 2];
    const high = Math.max(r, g, b), low = Math.min(r, g, b);
    if (data[i + 3] < 200 || high - low < 38 || high < 45) continue;
    const key = ((r >> 5) << 6) | ((g >> 5) << 3) | (b >> 5);
    const bin = bins.get(key) ?? { n: 0, r: 0, g: 0, b: 0 };
    // Bright colours are what people remember of a logo
    const k = 1 + ((high - low) / 255) * 1.5;
    bin.n += k; bin.r += r * k; bin.g += g * k; bin.b += b * k;
    bins.set(key, bin);
  }
  const all = [...bins.values()].sort((a, b) => b.n - a.n);
  const least = (all[0]?.n ?? 0) * 0.04;
  const out: { r: number; g: number; b: number }[] = [];
  for (const { n, r, g, b } of all) {
    if (n < least) break;
    const c = { r: r / n, g: g / n, b: b / n };
    if (out.every((o) => Math.hypot(o.r - c.r, o.g - c.g, o.b - c.b) > 70)) out.push(c);
    if (out.length === most) break;
  }
  return out.map((c) => hex(c.r, c.g, c.b));
}

const read = new Map<string, Promise<string[]>>();
export function colorsOf(url: string | null | undefined): Promise<string[]> {
  if (!url) return Promise.resolve([]);
  let job = read.get(url);
  if (!job) {
    job = new Promise<string[]>((done) => {
      const img = new Image();
      if (!url.startsWith("data:")) img.crossOrigin = "anonymous";
      img.onerror = () => done([]);
      img.onload = () => {
        try {
          const k = Math.min(1, 120 / Math.max(img.naturalWidth, img.naturalHeight));
          const c = Object.assign(document.createElement("canvas"), { width: Math.max(1, img.naturalWidth * k), height: Math.max(1, img.naturalHeight * k) });
          const g = c.getContext("2d")!;
          g.drawImage(img, 0, 0, c.width, c.height);
          done(mainColors(g.getImageData(0, 0, c.width, c.height).data));
        } catch {
          done([]);
        }
      };
      img.src = url;
    });
    read.set(url, job);
  }
  return job;
}

/** Colours on the sheets now, the most used first */
export function colorsIn(design: PrintDesign, most = 8): string[] {
  const n = new Map<string, number>();
  const add = (c: string | undefined) => {
    const h = hexOf(c);
    if (/^#[0-9a-f]{6}$/.test(h)) n.set(h, (n.get(h) ?? 0) + 1);
  };
  for (const p of design.pages) {
    add(p.fill);
    for (const e of p.elements ?? []) {
      if (e.type === "text") [e.color, e.fill].forEach(add);
      else if (e.type === "shape") [e.fill, e.fill2, e.stroke].forEach(add);
      else if (e.type === "image") add(e.fill);
      else [e.style?.head, e.style?.ink, e.style?.soft, e.style?.win].forEach(add);
    }
  }
  return [...n].sort((a, b) => b[1] - a[1]).slice(0, most).map(([c]) => c);
}

export const BASIC = [
  "#000000", "#334155", "#64748b", "#94a3b8", "#cbd5e1", "#ffffff",
  "#7f1d1d", "#dc2626", "#ef4444", "#f97316", "#f59e0b", "#facc15",
  "#14532d", "#16a34a", "#84cc16", "#0d9488", "#06b6d4", "#0ea5e9",
  "#0f172a", "#1e3a8a", "#2563eb", "#7c3aed", "#c026d3", "#ec4899",
];
