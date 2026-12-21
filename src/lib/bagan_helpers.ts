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
  const upper = (name || "").toUpperCase();
  const hasPutri = /\b(PUTRI|FEMALE|PEREMPUAN|WANITA|GIRLS?)\b/.test(upper);
  const hasPutra = /\b(PUTRA|MALE|LAKI|PRIA|BOYS?)\b/.test(upper);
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
