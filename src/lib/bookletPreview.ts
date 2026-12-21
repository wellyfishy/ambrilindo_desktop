/**
 * Screen-only preview scaling helpers for ResultsBookletView (Buku Hasil & Roster Bagan).
 *
 * Every printed sheet keeps its true physical paper width (297 mm for A4 landscape and 16:9
 * covers, 210 mm for A4 portrait) so line wrapping, table column widths, and bracket geometry
 * match the printed output 1:1. Only the outer preview wrapper scales to fit the viewport.
 */

export type BookletZoomMode = "fit" | "75" | "85" | "100";

export const CSS_PX_PER_MM = 96 / 25.4;
export const A4_LANDSCAPE_WIDTH_PX = 297 * CSS_PX_PER_MM;
export const A4_PORTRAIT_WIDTH_PX = 210 * CSS_PX_PER_MM;

/** Widest physical sheet width (CSS px) currently visible in the preview canvas. */
export function widestVisibleSheetPx(opts: {
  mode: "hasil" | "roster_bagan";
  viewFilter: "all" | "portrait" | "landscape";
  coverEnabled: boolean;
  penutupEnabled: boolean;
}): number {
  if (opts.mode === "roster_bagan") return A4_LANDSCAPE_WIDTH_PX;
  if (opts.viewFilter === "landscape" || opts.viewFilter === "all") {
    return A4_LANDSCAPE_WIDTH_PX;
  }
  // Portrait filter still includes 16:9 covers (297 mm wide) when enabled.
  if (opts.coverEnabled || opts.penutupEnabled) {
    return A4_LANDSCAPE_WIDTH_PX;
  }
  return A4_PORTRAIT_WIDTH_PX;
}

/**
 * Computes the CSS zoom scale factor for the booklet preview wrapper.
 * - "fit": shrinks proportionally so the widest sheet fits inside the preview canvas with
 *   zero horizontal clipping, never upscaling above 1.0 (100%).
 * - "75" / "85" / "100": fixed percentage scales.
 */
export function computeBookletPreviewScale(opts: {
  canvasWidthPx: number;
  zoomMode: BookletZoomMode;
  widestSheetPx: number;
  horizontalPaddingPx?: number;
}): number {
  if (opts.zoomMode === "100") return 1;
  if (opts.zoomMode === "85") return 0.85;
  if (opts.zoomMode === "75") return 0.75;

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
  id: string;
  label: string;
  badge: "16:9" | "PORTRAIT" | "LANDSCAPE";
  section: "portrait" | "landscape";
  isBracket?: boolean;
}

/** Builds the accurate Lompat Halaman list for the current booklet mode and visible sections. */
export function buildBookletJumpItems(opts: {
  mode: "hasil" | "roster_bagan";
  coverEnabled: boolean;
  penutupEnabled: boolean;
  hasRoster: boolean;
  lampiran: Array<
    | { kind: "cover"; key: string; title: string }
    | { kind: "bracket"; id: string; label: string }
  >;
}): BookletJumpItem[] {
  const items: BookletJumpItem[] = [];
  if (opts.coverEnabled) {
    items.push({
      id: "page-cover",
      label: opts.mode === "roster_bagan" ? "Sampul Roster Bagan" : "Sampul Depan Resmi",
      badge: "16:9",
      section: "portrait",
    });
  }
  if (opts.mode === "hasil") {
    items.push({
      id: "page-klasemen",
      label: "Rekapitulasi Medali (Kontingen & Perguruan)",
      badge: "PORTRAIT",
      section: "portrait",
    });
    items.push({
      id: "page-daftar-juara",
      label: "Rekapan Podium Juara",
      badge: "PORTRAIT",
      section: "portrait",
    });
    if (opts.penutupEnabled) {
      items.push({
        id: "page-back-cover",
        label: "Sampul Penutup",
        badge: "16:9",
        section: "portrait",
      });
    }
  }
  if (opts.hasRoster) {
    items.push({
      id: "page-roster",
      label: "Roster Pertandingan (Run Sheet)",
      badge: "LANDSCAPE",
      section: "landscape",
    });
  }
  for (const item of opts.lampiran) {
    if (item.kind === "cover") {
      items.push({
        id: `page-${item.key}`,
        label: `Grup: ${item.title}`,
        badge: "LANDSCAPE",
        section: "landscape",
        isBracket: true,
      });
    } else {
      items.push({
        id: item.id,
        label: item.label,
        badge: "LANDSCAPE",
        section: "landscape",
        isBracket: true,
      });
    }
  }
  return items;
}
