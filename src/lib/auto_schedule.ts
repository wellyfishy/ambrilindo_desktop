/**
 * Timetable (jadwal pertandingan) time model. The schedule itself is made by roster_scheduler.ts.
 *
 * One time model for everything: the grid, the printed roster, the result banner and
 * the checks all compute start/end times with `computeColumnTimes`, so the times the
 * scheduler plans with are exactly the times the operator sees.
 *
 * A tatami column runs top to bottom from the day's start time:
 * - a category takes its estimated duration;
 * - a text cell takes the minutes written in it ("JEDA 12 MENIT", "SESI FESTIVAL (90 MENIT)"),
 *   otherwise 60 for ISHOMA / ISTIRAHAT / BREAK, 15 for JEDA and 45 for anything else;
 * - a label row (whole-day break, e.g. "12:00 - 13:00") resumes at the end of its window,
 *   or after the window's length when the tatami reaches it more than 15 minutes late.
 * Only `custom_text` is stored for text cells, which is why durations live in the text.
 */
import type {
  AthleteConflictDetail,
  EnrichedTimetableCell,
  EnrichedTimetableRow,
} from "$lib/types";
import { canon } from "$lib/category_name";
import { BREAK_TOLERANCE_MIN } from "$lib/roster_scheduler";

export const LUNCH_MINUTES = 60;
const JEDA_DEFAULT_MINUTES = 15;
const CUSTOM_DEFAULT_MINUTES = 45;
const LUNCH_FROM = 12 * 60;

export function parseTimeToMinutes(time: string): number {
  const parts = (time || "08:30").split(/[:.]/);
  const h = parseInt(parts[0], 10);
  const m = parseInt(parts[1], 10);
  return (Number.isFinite(h) ? h : 8) * 60 + (Number.isFinite(m) ? m : 0);
}

export function formatMinutesToTime(min: number): string {
  const h = Math.floor(min / 60) % 24;
  const m = Math.floor(min % 60);
  return `${String(h).padStart(2, "0")}:${String(m).padStart(2, "0")}`;
}

// ---------------------------------------------------------------------------
// Text cells (same keywords the backend uses to flag festival/break cells)
// ---------------------------------------------------------------------------

export function isFestivalText(text: string): boolean {
  return /FESTIVAL/i.test(text || "");
}

export function isJedaText(text: string): boolean {
  return /JEDA/i.test(text || "");
}

export function isLunchText(text: string): boolean {
  return /ISHOMA|ISTIRAHAT|BREAK/i.test(text || "");
}

export function isBreakText(text: string): boolean {
  return !isFestivalText(text) && (isLunchText(text) || isJedaText(text));
}

export function customTextMinutes(text: string): number {
  const m = (text || "").match(/(\d+)\s*MENIT/i);
  if (m) return parseInt(m[1], 10);
  if (isFestivalText(text)) return CUSTOM_DEFAULT_MINUTES;
  if (isLunchText(text)) return LUNCH_MINUTES;
  if (isJedaText(text)) return JEDA_DEFAULT_MINUTES;
  return CUSTOM_DEFAULT_MINUTES;
}

/** Athlete count written in a text cell, e.g. "FESTIVAL (24 Atlet)". */
export function customTextAthletes(text: string): number {
  const m = (text || "").match(/(\d+)\s*ATLET/i);
  return m ? parseInt(m[1], 10) : 0;
}

/** Bout count written in a text cell, e.g. "FESTIVAL (24 ATLET, 12 PARTAI, 50 MENIT)". */
export function customTextMatches(text: string): number {
  const m = (text || "").match(/(\d+)\s*PARTAI/i);
  return m ? parseInt(m[1], 10) : 0;
}

/**
 * Text of a roster-format festival session cell. Only custom_text is stored, so the numbers
 * the time model needs (athletes, bouts, minutes) are written into it; the grid and the print
 * show it as plain "FESTIVAL".
 */
export function festivalSessionText(athletes: number, matches: number, minutes: number): string {
  return `FESTIVAL (${athletes} ATLET, ${matches} PARTAI, ${minutes} MENIT)`;
}

/** Break window of a label row; "12:00 - 13:00" when its time label has none. */
export function labelRowWindow(row: Pick<EnrichedTimetableRow, "time_label">): { start: number; end: number } {
  const m = (row.time_label || "").match(/(\d{1,2})[:.](\d{2})\s*[-–—]\s*(\d{1,2})[:.](\d{2})/);
  if (m) {
    const start = +m[1] * 60 + +m[2];
    const end = +m[3] * 60 + +m[4];
    if (end > start) return { start, end };
  }
  return { start: LUNCH_FROM, end: LUNCH_FROM + LUNCH_MINUTES };
}

/** A tatami that is a little late for the break still goes on when it ends. */
function labelRowResume(cur: number, row: Pick<EnrichedTimetableRow, "time_label">): number {
  const w = labelRowWindow(row);
  return cur <= w.start + BREAK_TOLERANCE_MIN ? w.end : cur + (w.end - w.start);
}

/** Minutes a cell occupies on its tatami, or null for an empty cell. */
export function cellMinutes(cell: EnrichedTimetableCell | undefined | null): number | null {
  if (!cell) return null;
  if (cell.nomor_tanding_id) return Math.max(0, cell.est_duration_minutes || 0);
  if (cell.custom_text) return customTextMinutes(cell.custom_text);
  return null;
}

export interface ColumnTimes {
  /** Start/end minutes per row index (only rows where this tatami has something). */
  slots: Record<number, { start: number; end: number }>;
  /** When the tatami is free again, breaks included. */
  finish: number;
  /** End of the last category or session, without a break or closing after it. */
  lastEnd: number;
  matches: number;
  athletes: number;
}

export function computeColumnTimes(rows: EnrichedTimetableRow[], tatamiId: number, startMin: number): ColumnTimes {
  const slots: ColumnTimes["slots"] = {};
  let cur = startMin;
  let lastEnd = startMin;
  let matches = 0;
  let athletes = 0;
  rows.forEach((row, rIdx) => {
    if (row.row_type === "label") {
      cur = labelRowResume(cur, row);
      return;
    }
    const cell = row.cells.find((c) => c.tatami_id === tatamiId);
    const dur = cellMinutes(cell);
    if (!cell || dur === null) return;
    slots[rIdx] = { start: cur, end: cur + dur };
    cur += dur;
    if (cell.nomor_tanding_id || !isBreakText(cell.custom_text)) lastEnd = cur;
    if (cell.nomor_tanding_id) {
      matches += cell.matches || 0;
      // a final on its own plays the winners of the two pools: no new athletes
      if (cell.part !== "final") athletes += cell.atlet_count || 0;
    } else if (!cell.is_break) {
      const n = cell.atlet_count || customTextAthletes(cell.custom_text);
      athletes += n;
      matches += cell.matches || customTextMatches(cell.custom_text) || n;
    }
  });
  return { slots, finish: cur, lastEnd, matches, athletes };
}

// ---------------------------------------------------------------------------
// Athlete clashes
// ---------------------------------------------------------------------------

function isDisjointSplitPair(a: EnrichedTimetableCell, b: EnrichedTimetableCell): boolean {
  if (a.nomor_tanding_id !== b.nomor_tanding_id) return false;
  // The two halves are different athletes, also when one of them ends with the final (the usual
  // split). A separate final overlaps with both halves; two finals or two whole cells are duplicates.
  const parts = [a.part, b.part].sort().join("+");
  return parts === "bottom+top" || parts === "bottom+top_final" || parts === "bottom_final+top";
}

/** Clashes between cells of one session (same row, different tatami). */
export function rowConflicts(cells: EnrichedTimetableCell[], ntAthletes: Record<number, string[]>): AthleteConflictDetail[] {
  const out: AthleteConflictDetail[] = [];
  for (let i = 0; i < cells.length; i++) {
    for (let j = i + 1; j < cells.length; j++) {
      const a = cells[i];
      const b = cells[j];
      if (a.tatami_id === b.tatami_id || !a.nomor_tanding_id || !b.nomor_tanding_id) continue;
      if (isDisjointSplitPair(a, b)) continue; // pool atas + pool bawah of one category
      const setB = new Set(ntAthletes[b.nomor_tanding_id] || []);
      for (const ath of ntAthletes[a.nomor_tanding_id] || []) {
        if (setB.has(ath)) {
          out.push({
            athlete_name: ath,
            tatami1_number: a.tatami_number,
            category1_id: a.nomor_tanding_id,
            category1_name: a.nomor_tanding_nama || "",
            tatami2_number: b.tatami_number,
            category2_id: b.nomor_tanding_id,
            category2_name: b.nomor_tanding_nama || "",
          });
        }
      }
    }
  }
  return out;
}

export interface TimeClash {
  athlete: string;
  a: { tatamiNumber: number; categoryId: number; categoryName: string; start: number; end: number };
  b: { tatamiNumber: number; categoryId: number; categoryName: string; start: number; end: number };
}

/** Athletes due on two tatamis at overlapping times, using the grid's own times. */
export function findTimeClashes(
  rows: EnrichedTimetableRow[],
  tatamiIds: number[],
  startMin: number,
  ntAthletes: Record<number, string[]>
): TimeClash[] {
  const items: { cell: EnrichedTimetableCell; start: number; end: number }[] = [];
  for (const tid of tatamiIds) {
    const { slots } = computeColumnTimes(rows, tid, startMin);
    for (const [rIdx, t] of Object.entries(slots)) {
      const cell = rows[+rIdx].cells.find((c) => c.tatami_id === tid);
      if (cell?.nomor_tanding_id && t.end > t.start) items.push({ cell, start: t.start, end: t.end });
    }
  }
  const out: TimeClash[] = [];
  for (let i = 0; i < items.length; i++) {
    for (let j = i + 1; j < items.length; j++) {
      const x = items[i];
      const y = items[j];
      if (x.cell.tatami_id === y.cell.tatami_id || !(x.start < y.end && y.start < x.end)) continue;
      if (isDisjointSplitPair(x.cell, y.cell)) continue; // split category: disjoint top vs bottom halves
      const setY = new Set(ntAthletes[y.cell.nomor_tanding_id!] || []);
      for (const ath of ntAthletes[x.cell.nomor_tanding_id!] || []) {
        if (!setY.has(ath)) continue;
        const side = (it: typeof x) => ({
          tatamiNumber: it.cell.tatami_number,
          categoryId: it.cell.nomor_tanding_id!,
          categoryName: it.cell.nomor_tanding_nama || "",
          start: it.start,
          end: it.end,
        });
        out.push({ athlete: ath, a: side(x), b: side(y) });
      }
    }
  }
  return out;
}

// ---------------------------------------------------------------------------
// Category ordering
// ---------------------------------------------------------------------------

export const AGE_GROUP_ORDER = [
  "Pra Usia Dini",
  "Usia Dini",
  "Pra Pemula",
  "Pemula",
  "Kadet",
  "Junior",
  "Under-21",
  "Senior",
  "Veteran",
  "Lainnya",
];

export function getAgeGroupRank(ageGroup: string, categoryName = ""): number {
  const s = `${ageGroup || ""} ${canon(categoryName)}`.toLowerCase();
  if (s.includes("pra usia dini")) return 0;
  if (s.includes("usia dini")) return 1;
  if (s.includes("pra pemula")) return 2;
  if (s.includes("pemula")) return 3;
  if (s.includes("kadet") || s.includes("cadet")) return 4;
  if (s.includes("junior")) return 5;
  if (s.includes("under-21") || s.includes("under 21") || s.includes("u-21") || s.includes("u21")) return 6;
  if (s.includes("senior")) return 7;
  if (s.includes("veteran")) return 8;
  return 9;
}

// ---------------------------------------------------------------------------
// Text cells of the grid
// ---------------------------------------------------------------------------

function blankCell(tatamiId: number, tatamiNumber: number): EnrichedTimetableCell {
  return {
    id: 0,
    row_id: 0,
    tatami_id: tatamiId,
    tatami_number: tatamiNumber,
    nomor_tanding_id: null,
    nomor_tanding_nama: null,
    custom_text: "",
    atlet_count: 0,
    matches: 0,
    discipline: "kumite",
    est_duration_minutes: 0,
    progress_status: "belum_disentuh",
    progress_pct: 0,
    finished_matches: 0,
    remaining_matches: 0,
    is_festival: false,
    is_break: false,
  };
}

export function textCell(tatamiId: number, tatamiNumber: number, text: string): EnrichedTimetableCell {
  const cell = blankCell(tatamiId, tatamiNumber);
  cell.custom_text = text;
  cell.is_festival = isFestivalText(text);
  cell.is_break = isBreakText(text);
  cell.discipline = "kata";
  cell.est_duration_minutes = customTextMinutes(text);
  cell.progress_status = cell.is_festival ? "festival" : cell.is_break ? "break" : "belum_disentuh";
  return cell;
}
