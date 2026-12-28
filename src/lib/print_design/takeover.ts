/**
 * Turns a sheet that draws itself into loose elements, at the very places where they are now.
 * The parts are marked with `piece()`; everything is read from what the browser has drawn.
 */
import { hexOf } from "./colors";
import { PX_PER_MM, PT_PER_PX, type DesignElement, type DesignPage, type ShapeElement } from "./types";

const round = (n: number) => Math.round(n * 1000) / 1000;
const none = (color: string) => color === "transparent" || /^rgba\(.*, 0\)$/.test(color);

/** Scale of an element against the sheet: `zoom` and `transform` of everything in between. */
function scaleIn(el: HTMLElement, sheet: HTMLElement): number {
  const zoomOf = (e: HTMLElement) => (e as HTMLElement & { currentCSSZoom?: number }).currentCSSZoom ?? 1;
  let s = zoomOf(el) / zoomOf(sheet);
  for (let p: HTMLElement | null = el; p && p !== sheet; p = p.parentElement) {
    const t = getComputedStyle(p).transform;
    if (t && t !== "none") s *= new DOMMatrix(t).a || 1;
  }
  return s;
}

export function takeOver(sheet: HTMLElement, page: DesignPage): DesignElement[] {
  const box = sheet.getBoundingClientRect();
  const mm = box.width / page.w;
  const place = (r: DOMRect) => ({ x: round((r.left - box.left) / mm), y: round((r.top - box.top) / mm), w: round(r.width / mm), h: round(r.height / mm) });
  const found: DesignElement[] = [];
  /** Texts whose box is only as wide as the words in it. */
  const tight = new Set<DesignElement>();
  let block: DesignElement | undefined;

  for (const el of sheet.querySelectorAll<HTMLElement>("[data-piece]")) {
    const r = el.getBoundingClientRect();
    if (r.width === 0 && r.height === 0) continue;
    const css = getComputedStyle(el);
    const k = scaleIn(el, sheet);
    /** CSS px of the element in mm on the sheet */
    const len = (value: string) => round(((parseFloat(value) || 0) * k) / PX_PER_MM);
    const base = { id: el.dataset.piece!, name: el.dataset.name, ...place(r) };
    const d = el.dataset;

    if ("block" in d) {
      const foot = sheet.querySelector<HTMLElement>("[data-part='foot']");
      if (foot) base.h = round((foot.getBoundingClientRect().top - r.top) / mm);
      block = { ...base, type: "data" };
      found.push(block);
    } else if (d.line) {
      const side = d.line === "bottom" ? "Bottom" : "Top";
      const h = len(css[`border${side}Width`]);
      const line: ShapeElement = { ...base, type: "shape", shape: "rect", h, y: side === "Bottom" ? round(base.y + base.h - h) : base.y, fill: hexOf(css[`border${side}Color`]) };
      found.push(line);
    } else if ("shape" in d) {
      const strokeW = len(css.borderTopWidth);
      found.push({
        ...base,
        type: "shape",
        shape: "rect",
        fill: none(css.backgroundColor) ? undefined : hexOf(css.backgroundColor),
        ...(strokeW > 0 ? { stroke: hexOf(css.borderTopColor), strokeW } : {}),
        radius: len(css.borderTopLeftRadius) || undefined,
      });
    } else if (el instanceof HTMLImageElement || "image" in d) {
      const isCard = !(el instanceof HTMLImageElement);
      const style = el.style;
      const own = style.left.endsWith("%");
      found.push({
        ...base,
        ...(own ? { x: 0, y: 0, w: page.w, h: page.h, crop: { x: parseFloat(style.left), y: parseFloat(style.top), w: parseFloat(style.width), h: parseFloat(style.height) } } : {}),
        type: "image",
        src: d.src || (el as HTMLImageElement).currentSrc,
        fit: !isCard && css.objectFit === "cover" ? "cover" : "contain",
        locked: "locked" in d || undefined,
        ...(isCard && !none(css.backgroundColor) ? { fill: hexOf(css.backgroundColor), pad: len(css.paddingTop) } : {}),
        ...(css.boxShadow !== "none" ? { shadow: "0 0.93mm 2.78mm rgb(0 0 0 / 0.55)" } : {}),
      });
    } else {
      const px = parseFloat(css.fontSize);
      const line = parseFloat(css.lineHeight);
      const pad = parseFloat(css.paddingTop) + parseFloat(css.paddingBottom);
      const range = document.createRange();
      range.selectNodeContents(el);
      const tops = new Set([...range.getClientRects()].map((q) => Math.round(q.top)));
      const rows = Math.max(1, Number.isFinite(line) ? Math.round((el.offsetHeight - pad) / line) : tops.size);
      const filled = css.backgroundImage !== "none" ? css.backgroundImage : none(css.backgroundColor) ? undefined : hexOf(css.backgroundColor);
      const padX = parseFloat(css.paddingLeft);
      const text: DesignElement = {
        ...base,
        type: "text",
        text: d.text ?? (el.textContent ?? "").replace(/\s+/g, " ").trim(),
        font: css.fontFamily,
        size: round(px * k * PT_PER_PX),
        weight: Number(css.fontWeight) || 400,
        italic: css.fontStyle === "italic" || undefined,
        color: hexOf(css.color),
        align: css.textAlign === "center" ? "center" : css.textAlign === "right" || css.textAlign === "end" ? "right" : "left",
        line: round((Number.isFinite(line) ? line : (el.offsetHeight - pad) / rows) / px),
        spacing: round((parseFloat(css.letterSpacing) || 0) / px) || undefined,
        caps: css.textTransform === "uppercase" || undefined,
        shadow: css.textShadow === "none" ? undefined : scaleShadow(css.textShadow, k),
        ...(filled ? { fill: filled, hug: range.getBoundingClientRect().width / mm > base.w - 2 * len(css.paddingLeft) - 1, pad: [len(css.paddingTop), len(css.paddingLeft)] as [number, number], radius: len(css.borderTopLeftRadius) || undefined } : {}),
        maxLines: Number(d.lines) || rows,
      };
      found.push(text);
      if (range.getBoundingClientRect().width / mm > base.w - ((padX * 2 * k) / PX_PER_MM) - 0.6 && !("fixed" in d)) tight.add(text);
    }
  }

  // Under a list: at the foot of the sheet, as on a full one, with room for the list above it.
  if (block && page.kind !== "bracket" && page.kind !== "roster") {
    const under = found.filter((e) => e !== block && e.y > block!.y);
    const down = under.length ? round(page.h - 8.6 - Math.max(...under.map((e) => e.y + e.h))) : 0;
    if (down > 0) {
      under.forEach((e) => (e.y = round(e.y + down)));
      block.h = round(block.h + down);
    }
  }

  // Another name may be longer: a text may use the free space beside it.
  const margin = Math.min(8, ...found.filter((e) => e.type !== "image").map((e) => e.x));
  for (const e of tight) {
    if (e.type !== "text") continue;
    const beside = found.filter((o) => o !== e && o.type !== "data" && !(o.type === "shape" && o.w > page.w / 4) && o.y < e.y + e.h && o.y + o.h > e.y);
    if (e.align === "center") {
      // As much on both sides, so that the words stay in the middle
      const mid = e.x + e.w / 2;
      const left = Math.max(margin, ...beside.filter((o) => o.x + o.w <= mid).map((o) => o.x + o.w + 3)), right = Math.min(page.w - margin, ...beside.filter((o) => o.x >= mid).map((o) => o.x - 3));
      const half = Math.max(e.w / 2 + 0.15, Math.min(mid - left, right - mid));
      e.x = round(mid - half);
      e.w = round(half * 2);
    } else if (e.align === "left") {
      const right = Math.min(page.w - margin, ...beside.filter((o) => o.x >= e.x + e.w - 0.5).map((o) => o.x - 3));
      e.w = round(Math.max(e.w + 0.3, right - e.x));
    } else {
      const left = Math.max(margin, ...beside.filter((o) => o.x + o.w <= e.x + 0.5).map((o) => o.x + o.w + 3));
      const x = Math.min(e.x - 0.3, left);
      e.w = round(e.x + e.w - x);
      e.x = round(x);
    }
  }
  // What lies on top is drawn last: the background first, then lines and lists, then the rest.
  const layer = (e: DesignElement) => (e.locked ? 0 : e.type === "data" ? 1 : e.type === "shape" ? 2 : 3);
  return found.map((e, i) => ({ e, i })).sort((a, b) => layer(a.e) - layer(b.e) || a.i - b.i).map(({ e }) => e);
}

/** "rgba(0, 0, 0, 0.8) 0px 1.2px 3.5px" at the size it has on the sheet */
function scaleShadow(shadow: string, k: number): string {
  return k === 1 ? shadow : shadow.replace(/(-?[\d.]+)px/g, (_, n) => `${round(Number(n) * k)}px`);
}
