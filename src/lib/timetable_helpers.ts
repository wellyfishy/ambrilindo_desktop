import { t } from "$lib/i18n.svelte";
import { translateMonth } from "$lib/cover_settings";
import { findTimeClashes, formatMinutesToTime, rowConflicts } from "$lib/auto_schedule";
import type {
  EnrichedTimetableCell,
  EnrichedTimetableDay,
  EnrichedTimetableRow,
  SplitPart,
  TimetableCategoryOption,
} from "$lib/types";

export interface UnifiedConflict {
  athleteName: string;
  tatami1Number: number;
  category1Id: number;
  category1Name: string;
  time1?: string;
  tatami2Number: number;
  category2Id: number;
  category2Name: string;
  time2?: string;
  source: "time" | "row";
}

/**
 * Computes 1-based session numbers for each row in a day, skipping `label` (ISHOMA/break) rows
 * so numbering stays sequential (Sesi 1, Sesi 2, [ISHOMA], Sesi 3 instead of jumping to Sesi 4).
 * Label rows receive 0.
 */
export function computeSessionNumbers(rows: Pick<EnrichedTimetableRow, "row_type">[]): number[] {
  const result: number[] = [];
  let seq = 0;
  for (const row of rows) {
    if (row.row_type === "slot") {
      seq += 1;
      result.push(seq);
    } else {
      result.push(0);
    }
  }
  return result;
}

/** Returns the 1-based session number at `rowIdx` (skipping `label` rows). */
export function sessionNumberAt(rows: Pick<EnrichedTimetableRow, "row_type">[], rowIdx: number): number {
  if (rowIdx < 0 || rowIdx >= rows.length) return rowIdx + 1;
  const nums = computeSessionNumbers(rows);
  return nums[rowIdx] || rowIdx + 1;
}

/** Returns true only when a category is placed AND has no missing split parts left. */
/** The database names days "Day 1, 5 Jan 2026"; on screen and on paper it is "Hari 1, …". */
export function dayName(label: string): string {
  return translateMonth(label.replace(/^(?:Day|Hari)\s+(\d+)/, (_, n) => t("Hari {n}", { n })));
}

/** A break of the schedule on screen and on paper. In the database it is always ISHOMA or JEDA …, which the time model reads. */
export function breakName(label: string): string {
  const text = label.trim();
  const wait = text.match(/^JEDA (\d+) MENIT$/i);
  if (wait) return t("JEDA {n} MENIT", { n: wait[1] });
  if (/^JEDA MAGHRIB$/i.test(text)) return t("JEDA MAGHRIB");
  if (/^ISHOMA$/i.test(text)) return t("ISHOMA");
  if (/^ISHOMA \/ ISTIRAHAT SIANG$/i.test(text)) return t("ISHOMA / ISTIRAHAT SIANG");
  return label;
}

const START_TIME_KEY = (eventId: number) => `ambrilindo_jadwal_mulai_${eventId}`;

export const DEFAULT_START_TIME = "08:00";

/** Start of the competition day. Kept on this laptop: the database has no field for it. */
export function readStartTime(eventId: number): string {
  try {
    const saved = localStorage.getItem(START_TIME_KEY(eventId));
    if (saved && /^\d{2}:\d{2}$/.test(saved)) return saved;
  } catch {}
  return DEFAULT_START_TIME;
}

export function saveStartTime(eventId: number, time: string) {
  if (!/^\d{2}:\d{2}$/.test(time)) return;
  try {
    localStorage.setItem(START_TIME_KEY(eventId), time);
  } catch {}
}

export function isCategoryFullyScheduled(
  categoryId: number,
  assignedIds: Set<number>,
  missingPartsByCat: Map<number, SplitPart[]>
): boolean {
  if (!assignedIds.has(categoryId)) return false;
  const missing = missingPartsByCat.get(categoryId);
  return !missing || missing.length === 0;
}

/** Counts categories that are either unassigned OR still missing a split part (e.g. FINAL). */
export function countUnscheduledCategories(
  categories: Pick<TimetableCategoryOption, "id">[],
  assignedIds: Set<number>,
  missingPartsByCat: Map<number, SplitPart[]>
): number {
  let count = 0;
  for (const cat of categories) {
    if (!isCategoryFullyScheduled(cat.id, assignedIds, missingPartsByCat)) {
      count += 1;
    }
  }
  return count;
}

function conflictDedupeKey(
  athleteName: string,
  cat1: number,
  cat2: number,
  t1: number,
  t2: number
): string {
  const cA = Math.min(cat1, cat2);
  const cB = Math.max(cat1, cat2);
  const ta = Math.min(t1, t2);
  const tb = Math.max(t1, t2);
  return `${athleteName.trim().toUpperCase()}|${cA}|${cB}|${ta}|${tb}`;
}

/**
 * Live athlete conflict detector for a full day: combines wall-clock overlap clashes
 * across rows (`findTimeClashes`) with same-row clashes (`rowConflicts`) of categories without a
 * duration. Every tatami is a queue of its own: next to each other is not at the same time.
 */
export function computeDayConflicts(
  rows: EnrichedTimetableRow[],
  tatamiIds: number[],
  startMin: number,
  ntAthletes: Record<number, string[]>
): UnifiedConflict[] {
  const out: UnifiedConflict[] = [];
  const seen = new Set<string>();

  const timeClashes = findTimeClashes(rows, tatamiIds, startMin, ntAthletes);
  for (const c of timeClashes) {
    const key = conflictDedupeKey(c.athlete, c.a.categoryId, c.b.categoryId, c.a.tatamiNumber, c.b.tatamiNumber);
    if (seen.has(key)) continue;
    seen.add(key);
    out.push({
      athleteName: c.athlete,
      tatami1Number: c.a.tatamiNumber,
      category1Id: c.a.categoryId,
      category1Name: c.a.categoryName,
      time1: `${formatMinutesToTime(c.a.start)}–${formatMinutesToTime(c.a.end)}`,
      tatami2Number: c.b.tatamiNumber,
      category2Id: c.b.categoryId,
      category2Name: c.b.categoryName,
      time2: `${formatMinutesToTime(c.b.start)}–${formatMinutesToTime(c.b.end)}`,
      source: "time",
    });
  }

  for (const row of rows) {
    if (row.row_type !== "slot") continue;
    const timed = new Set(row.cells.filter((c) => c.est_duration_minutes > 0).map((c) => c.nomor_tanding_id));
    const rc = rowConflicts(row.cells, ntAthletes).filter((c) => !timed.has(c.category1_id) || !timed.has(c.category2_id));
    for (const c of rc) {
      const key = conflictDedupeKey(c.athlete_name, c.category1_id, c.category2_id, c.tatami1_number, c.tatami2_number);
      if (seen.has(key)) continue;
      seen.add(key);
      out.push({
        athleteName: c.athlete_name,
        tatami1Number: c.tatami1_number,
        category1Id: c.category1_id,
        category1Name: c.category1_name,
        tatami2Number: c.tatami2_number,
        category2Id: c.category2_id,
        category2Name: c.category2_name,
        source: "row",
      });
    }
  }

  return out;
}

export const CELL_CONTENT_KEYS = [
  "nomor_tanding_id",
  "nomor_tanding_nama",
  "custom_text",
  "atlet_count",
  "matches",
  "discipline",
  "est_duration_minutes",
  "progress_status",
  "progress_pct",
  "finished_matches",
  "remaining_matches",
  "is_festival",
  "is_break",
  "part",
] as const;

export interface CellCoord {
  dayIndex: number;
  rowIdx: number;
  tatamiId: number;
}

/**
 * Moves or swaps cell contents between any two coordinates (same-day OR cross-day),
 * keeping each cell's row/tatami identity intact and refreshing row conflicts on both sides.
 */
export function moveOrSwapCellAcrossDays(
  days: EnrichedTimetableDay[],
  src: CellCoord,
  dst: CellCoord,
  ensureCell: (row: EnrichedTimetableRow, tatamiId: number) => EnrichedTimetableCell | null,
  ntAthletes: Record<number, string[]>
): { moved: boolean; swapped: boolean; crossDay: boolean } {
  if (src.dayIndex === dst.dayIndex && src.rowIdx === dst.rowIdx && src.tatamiId === dst.tatamiId) {
    return { moved: false, swapped: false, crossDay: false };
  }
  const fromRow = days[src.dayIndex]?.rows[src.rowIdx];
  const toRow = days[dst.dayIndex]?.rows[dst.rowIdx];
  if (!fromRow || !toRow || fromRow.row_type !== "slot" || toRow.row_type !== "slot") {
    return { moved: false, swapped: false, crossDay: false };
  }
  const from = ensureCell(fromRow, src.tatamiId);
  const to = ensureCell(toRow, dst.tatamiId);
  if (!from || !to) {
    return { moved: false, swapped: false, crossDay: false };
  }

  const swapped = Boolean(to.nomor_tanding_id || to.custom_text);
  for (const key of CELL_CONTENT_KEYS) {
    const tmp = (to as any)[key];
    (to as any)[key] = (from as any)[key];
    (from as any)[key] = tmp;
  }

  fromRow.conflicts = rowConflicts(fromRow.cells, ntAthletes);
  if (toRow !== fromRow) {
    toRow.conflicts = rowConflicts(toRow.cells, ntAthletes);
  }

  return {
    moved: true,
    swapped,
    crossDay: src.dayIndex !== dst.dayIndex,
  };
}
