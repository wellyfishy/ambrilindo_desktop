/** Where a picture lies in its frame, in % of the frame. */
export interface Crop { x: number; y: number; w: number; h: number }
interface Size { w: number; h: number }

/** The picture fills the frame, or is in it as a whole; in the middle. `ratio` = width / height. */
export function fitCrop(frame: Size, ratio: number, how: "cover" | "contain"): Crop {
  const wide = (ratio * frame.h) / frame.w;
  const k = how === "cover" ? Math.max(1, 1 / wide) : Math.min(1, 1 / wide);
  const w = 100 * wide * k, h = 100 * k;
  return { x: (100 - w) / 2, y: (100 - h) / 2, w, h };
}

/** Always some of it in the frame, or nobody finds it again. */
export function keepCrop(c: Crop): Crop {
  const at = (p: number, size: number) => Math.min(88, Math.max(12 - size, p));
  return { ...c, x: at(c.x, c.w), y: at(c.y, c.h) };
}

/** Larger or smaller around a point of the frame (%). */
export function zoomCrop(c: Crop, k: number, at = { x: 50, y: 50 }): Crop {
  const by = Math.min(Math.max(k, 8 / Math.max(c.w, c.h)), 1500 / Math.max(c.w, c.h));
  return keepCrop({ x: at.x - (at.x - c.x) * by, y: at.y - (at.y - c.y) * by, w: c.w * by, h: c.h * by });
}

/** The frame gets another size and the picture stays where it is; it grows only to leave no gap. */
export function cropInto(c: Crop, from: Size & { x: number; y: number }, to: Size & { x: number; y: number }): Crop {
  let x = from.x + (c.x / 100) * from.w - to.x, y = from.y + (c.y / 100) * from.h - to.y;
  let w = (c.w / 100) * from.w, h = (c.h / 100) * from.h;
  const filled = c.x <= 0.1 && c.y <= 0.1 && c.x + c.w >= 99.9 && c.y + c.h >= 99.9;
  if (filled) {
    const k = Math.max(1, to.w / w, to.h / h);
    x -= (w * k - w) / 2;
    y -= (h * k - h) / 2;
    w *= k;
    h *= k;
    x = Math.min(0, Math.max(to.w - w, x));
    y = Math.min(0, Math.max(to.h - h, y));
  }
  return { x: (x / to.w) * 100, y: (y / to.h) * 100, w: (w / to.w) * 100, h: (h / to.h) * 100 };
}
