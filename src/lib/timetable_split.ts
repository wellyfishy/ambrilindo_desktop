// One category played on two tatamis at once: the top half of the bracket (pool atas) on
// one tatami, the bottom half (pool bawah) on the other, and the final on one of them or
// in a session of its own. Mirrors `split_part_share` / `missing_split_parts` in
// src-tauri/src/db.rs — keep the two in step.

import { t } from "$lib/i18n.svelte";
import type { EnrichedTimetableCell, SplitPart } from "./types";

export const SPLIT_PART_LABEL: Record<SplitPart, string> = {
  get top() { return t("POOL ATAS"); },
  get bottom() { return t("POOL BAWAH"); },
  get final() { return t("FINAL"); },
  get top_final() { return t("POOL ATAS + FINAL"); },
  get bottom_final() { return t("POOL BAWAH + FINAL"); },
};

/** Fewest entries worth splitting: two per half. */
export const MIN_SPLIT_ENTRIES = 4;

type Half = "top" | "bottom" | "final";

export function normalizeSplitPart(part: string | null | undefined): SplitPart | null {
  if (!part) return null;
  const cleaned = part.trim().toLowerCase();
  if (
    cleaned === "top" ||
    cleaned === "bottom" ||
    cleaned === "final" ||
    cleaned === "top_final" ||
    cleaned === "bottom_final"
  ) {
    return cleaned;
  }
  return null;
}

export function partCovers(part: SplitPart | string | null | undefined, half: Half): boolean {
  const normalized = normalizeSplitPart(part);
  if (!normalized) return false;
  if (half === "top") return normalized === "top" || normalized === "top_final";
  if (half === "bottom") return normalized === "bottom" || normalized === "bottom_final";
  return normalized === "final" || normalized === "top_final" || normalized === "bottom_final";
}

/** Entries, bouts and minutes of one part, from the whole category's numbers. */
export function splitPartShare(
  entries: number,
  matches: number,
  minutes: number,
  part: SplitPart | string | null | undefined
): { entries: number; matches: number; minutes: number } {
  const safeEntries = Math.max(0, entries);
  const normalized = normalizeSplitPart(part);
  if (!normalized) return { entries: safeEntries, matches, minutes };
  const top = Math.floor((safeEntries + 1) / 2);
  const bottom = Math.floor(safeEntries / 2);
  const fin = safeEntries >= 2 ? 1 : 0;
  const [e, m] =
    normalized === "top"
      ? [top, Math.max(0, top - 1)]
      : normalized === "bottom"
        ? [bottom, Math.max(0, bottom - 1)]
        : normalized === "final"
          ? [Math.min(safeEntries, 2), fin]
          : normalized === "top_final"
            ? [top, Math.max(0, top - 1) + fin]
            : normalized === "bottom_final"
              ? [bottom, Math.max(0, bottom - 1) + fin]
              : [safeEntries, matches];
  // Rust rounds half away from zero; Math.round rounds half up. Same for positive values.
  const est = matches > 0 ? Math.round((minutes * m) / matches) : 0;
  return { entries: e, matches: m, minutes: m > 0 ? Math.max(5, est) : 0 };
}

/**
 * Parts of a split category that are not on the timetable yet. `placed` holds the part of
 * every cell of the category (null = whole). Empty when fully scheduled or not at all.
 */
export function missingSplitParts(placed: (SplitPart | string | null | undefined)[]): Half[] {
  if (placed.length === 0) return [];
  const normalized = placed.map((p) => normalizeSplitPart(p));
  if (normalized.some((p) => p === null)) return [];
  return (["top", "bottom", "final"] as Half[]).filter(
    (h) => !normalized.some((p) => p !== null && partCovers(p, h))
  );
}

/** Category name with its part, e.g. "KATA PERORANGAN PUTRA (POOL ATAS)". */
export function cellDisplayName(
  cell: Pick<EnrichedTimetableCell, "nomor_tanding_nama" | "custom_text"> & {
    part?: SplitPart | string | null;
  }
): string {
  const base = cell.nomor_tanding_nama || cell.custom_text || "";
  const normalized = normalizeSplitPart(cell.part);
  if (!normalized) return base;
  const label = SPLIT_PART_LABEL[normalized];
  return base ? `${base} (${label})` : label;
}
