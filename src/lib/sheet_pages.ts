/**
 * Divides a printed list over A4 sheets. What the preview shows as a sheet is the sheet that is
 * printed: nothing is left to the page breaks of the browser.
 */

/** Room for the content of an A4 portrait sheet with 8 mm margins, in CSS px (one mm to spare). */
export const PORTRAIT_ROOM_PX = (280 * 96) / 25.4;

export interface SheetPart {
  height: number;
  /** Space above it. Not used at the top of a sheet. */
  gap?: number;
  /** Never the last one on a sheet: a heading goes along with what comes after it. */
  keepNext?: boolean;
}

/** The parts of every sheet, by index and in the same order. A part is never cut in two. */
export function fillSheets(parts: SheetPart[], room: number): number[][] {
  const sheets: number[][] = [];
  let sheet: number[] = [];
  let used = 0;
  for (let i = 0; i < parts.length; ) {
    // What has to stay together
    let end = i;
    while (parts[end].keepNext && end + 1 < parts.length) end++;
    let need = 0;
    for (let k = i; k <= end; k++) need += parts[k].height + (k > i || sheet.length > 0 ? parts[k].gap ?? 0 : 0);
    if (sheet.length > 0 && used + need > room) {
      sheets.push(sheet);
      sheet = [];
      used = 0;
      need -= parts[i].gap ?? 0;
    }
    for (let k = i; k <= end; k++) sheet.push(k);
    used += need;
    i = end + 1;
  }
  if (sheet.length > 0 || sheets.length === 0) sheets.push(sheet);
  return sheets;
}

/**
 * Heights on paper (CSS px) of the parts inside `root`, whatever the zoom of the preview. `ruler` is
 * a sheet that is `rulerPx` high on paper. Null when nothing is drawn (hidden).
 */
export function partHeights(root: HTMLElement, ruler: HTMLElement, rulerPx: number): Map<string, number> | null {
  const zoom = ruler.getBoundingClientRect().height / rulerPx;
  if (!Number.isFinite(zoom)) return null;
  if (!(zoom > 0)) return null;
  // Lines of one pixel stay one pixel in a smaller preview, which makes everything look higher
  // than on paper: measured at full size, before anything is drawn.
  const sheets = [...root.querySelectorAll<HTMLElement>(".a4-content")];
  sheets.forEach((s) => (s.style.zoom = String(1 / zoom)));
  const heights = new Map([...root.querySelectorAll<HTMLElement>("[data-part]")].map((el) => [el.dataset.part!, el.getBoundingClientRect().height]));
  sheets.forEach((s) => (s.style.zoom = ""));
  return heights;
}
