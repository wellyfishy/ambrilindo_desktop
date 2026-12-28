/**
 * Screen-only preview scaling helpers for ResultsBookletView (Buku Hasil & Roster Bagan).
 *
 * Every printed sheet keeps its true physical paper width (297 mm for A4 landscape and 16:9
 * covers, 210 mm for A4 portrait) so line wrapping, table column widths, and bracket geometry
 * match the printed output 1:1. Only the outer preview wrapper scales to fit the viewport.
 */

import { KIND_NAMES, type PageKind } from "$lib/print_design/types";

/** "portrait": cover, medals and winners. "landscape": roster and brackets. */
export type BookletPart = "all" | "portrait" | "landscape";

export const CSS_PX_PER_MM = 96 / 25.4;
export const A4_LANDSCAPE_WIDTH_PX = 297 * CSS_PX_PER_MM;
export const A4_PORTRAIT_WIDTH_PX = 210 * CSS_PX_PER_MM;

/**
 * Zoom of the preview that makes the widest sheet fit in the window, never larger than the
 * real paper.
 */
export function computeBookletPreviewScale(opts: {
  canvasWidthPx: number;
  widestSheetPx: number;
  horizontalPaddingPx?: number;
}): number {
  const pad = opts.horizontalPaddingPx ?? 52;
  const available = opts.canvasWidthPx - pad;
  if (
    !Number.isFinite(available) ||
    available <= 0 ||
    !Number.isFinite(opts.widestSheetPx) ||
    opts.widestSheetPx <= 0
  ) {
    return 1;
  }
  const clamped = Math.max(0.25, Math.min(1, available / opts.widestSheetPx));
  return Math.round(clamped * 1000) / 1000;
}

export interface BookletJumpItem {
  /** Id of the sheet on the page. */
  id: string;
  label: string;
  /** Name of a group of brackets ("Hari 1, Tatami 1"): the brackets after it belong to it. */
  isGroup?: boolean;
}

/** The pages that can be chosen from the page menu, in the order of the book. */
export function buildBookletJumpItems(pages: { id: string; kind: PageKind; name?: string }[], brackets: BookletJumpItem[]): BookletJumpItem[] {
  return pages.flatMap((p) => (p.kind === "bracket" ? brackets : [{ id: p.id, label: p.name || KIND_NAMES[p.kind] }]));
}
