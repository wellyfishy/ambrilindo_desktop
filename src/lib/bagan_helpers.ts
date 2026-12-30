import { canon } from "$lib/category_name";
import { t } from "$lib/i18n.svelte";

/** Pure helpers for bracket classification, drawing defaults, and BOB filtering. */

export function isBobBaganName(name?: string | null): boolean {
  return /\b(BEST OF THE BEST|BOB)\b/i.test(name || "");
}

export function isFestivalBaganName(name?: string | null, kode?: string | null): boolean {
  const n = (name || "").toUpperCase();
  const k = (kode || "").toUpperCase();
  return n.includes("FESTIVAL") || k.startsWith("F");
}

export type CandidateGender = "putra" | "putri" | "campuran";

export function detectCandidateGender(name?: string | null): CandidateGender {
  const upper = canon(name);
  const hasPutri = /\b(PUTRI|PEREMPUAN|WANITA)\b/.test(upper);
  const hasPutra = /\b(PUTRA|LAKI|PRIA)\b/.test(upper);
  if (hasPutri && !hasPutra) return "putri";
  if (hasPutra && !hasPutri) return "putra";
  return "campuran";
}

export interface DrawableCategoryLike {
  id: number;
  athlete_count: number;
  bagan_count: number;
  finished_matches?: number;
}

/**
 * Default drawing selection: only unlocked categories that have athletes and have NOT been drawn yet.
 * Prevents accidentally overwriting already-drawn brackets on subsequent draws.
 */
export function computeDefaultDrawingSelection(categories: DrawableCategoryLike[]): number[] {
  return categories
    .filter((c) => c.athlete_count > 0 && c.bagan_count === 0 && (c.finished_matches ?? 0) === 0)
    .map((c) => c.id);
}

/**
 * What is chosen when a drawing dialog opens: only the category whose "Drawing" button was pressed,
 * or the usual selection when there is none (or when that one cannot be drawn).
 */
export function initialDrawingSelection(categories: DrawableCategoryLike[], only?: number): number[] {
  const pressed = categories.find((c) => c.id === only);
  return pressed && pressed.athlete_count > 0 && (pressed.finished_matches ?? 0) === 0 ? [pressed.id] : computeDefaultDrawingSelection(categories);
}

/** 4 pools of 16, the most the drawing can hold (`MAX_DRAW_ENTRIES` in db.rs). */
export const MAX_DRAW_ATHLETES = 64;

/** Why a category cannot be drawn now, or null. Its results would be lost when it already played. */
export function drawingBlocked(c: { athlete_count: number; finished_matches?: number }): string | null {
  if ((c.finished_matches ?? 0) > 0) return t("Sudah bertanding");
  if (c.athlete_count <= 0) return t("Belum ada atlet");
  if (c.athlete_count > MAX_DRAW_ATHLETES) return t("Lebih dari {n} atlet", { n: MAX_DRAW_ATHLETES });
  return null;
}

/** Bouts that are really fought in a knock-out: everybody but the winner loses once. The number the
 *  drawing answers with also counts the empty places of the bracket. */
export function knockoutBouts(cats: { athlete_count: number }[]): number {
  return cats.reduce((n, c) => n + Math.max(0, c.athlete_count - 1), 0);
}

/**
 * Restricts VR category IDs to those that are both Kumite and currently selected for drawing.
 */
export function filterActiveVrCategoryIds(
  vrIds: number[],
  selectedIds: number[],
  categories: { id: number; is_kumite: boolean }[]
): number[] {
  const selectedSet = new Set(selectedIds);
  const kumiteSet = new Set(categories.filter((c) => c.is_kumite).map((c) => c.id));
  return vrIds.filter((id) => selectedSet.has(id) && kumiteSet.has(id));
}
