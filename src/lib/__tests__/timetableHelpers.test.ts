import { describe, expect, it } from "vitest";
import {
  computeDayConflicts,
  computeSessionNumbers,
  countUnscheduledCategories,
  isCategoryFullyScheduled,
  moveOrSwapCellAcrossDays,
  sessionNumberAt,
  dayName,
  readStartTime,
  saveStartTime,
} from "$lib/timetable_helpers";
import type { EnrichedTimetableCell, EnrichedTimetableDay, EnrichedTimetableRow, SplitPart } from "$lib/types";

function makeCell(
  tatamiId: number,
  tatamiNumber: number,
  overrides: Partial<EnrichedTimetableCell> = {}
): EnrichedTimetableCell {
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
    part: null,
    ...overrides,
  };
}

function makeSlotRow(cells: EnrichedTimetableCell[]): EnrichedTimetableRow {
  return {
    id: 0,
    day_id: 1,
    order: 0,
    row_type: "slot",
    time_label: "",
    label_text: "",
    cells,
    conflicts: [],
  };
}

function makeLabelRow(label = "ISHOMA / ISTIRAHAT SIANG"): EnrichedTimetableRow {
  return {
    id: 0,
    day_id: 1,
    order: 0,
    row_type: "label",
    time_label: "12:00 - 13:00",
    label_text: label,
    cells: [],
    conflicts: [],
  };
}

describe("timetable_helpers", () => {
  it("numbers sessions sequentially while skipping ISHOMA/label rows", () => {
    const rows: Pick<EnrichedTimetableRow, "row_type">[] = [
      { row_type: "slot" },
      { row_type: "slot" },
      { row_type: "label" },
      { row_type: "slot" },
      { row_type: "label" },
      { row_type: "slot" },
    ];
    expect(computeSessionNumbers(rows)).toEqual([1, 2, 0, 3, 0, 4]);
    expect(sessionNumberAt(rows, 0)).toBe(1);
    expect(sessionNumberAt(rows, 3)).toBe(3);
    expect(sessionNumberAt(rows, 5)).toBe(4);
  });

  it("counts categories with missing split parts as still unscheduled", () => {
    const categories = [{ id: 1 }, { id: 2 }, { id: 3 }];
    const assigned = new Set<number>([1, 2]);
    const missing = new Map<number, SplitPart[]>([[2, ["final"]]]);

    expect(isCategoryFullyScheduled(1, assigned, missing)).toBe(true);
    expect(isCategoryFullyScheduled(2, assigned, missing)).toBe(false);
    expect(isCategoryFullyScheduled(3, assigned, missing)).toBe(false);
    expect(countUnscheduledCategories(categories, assigned, missing)).toBe(2);
  });

  it("moves and swaps cells across different days without corrupting either day", () => {
    const day1: EnrichedTimetableDay = {
      id: 10,
      event_id: 1,
      order: 0,
      tanggal: "2026-10-03",
      label: "Day 1",
      rows: [
        makeSlotRow([
          makeCell(1, 1, { nomor_tanding_id: 101, nomor_tanding_nama: "KATA PUTRA", atlet_count: 8, matches: 7, est_duration_minutes: 30 }),
          makeCell(2, 2, { nomor_tanding_id: 102, nomor_tanding_nama: "KUMITE -55", atlet_count: 8, matches: 7, est_duration_minutes: 30 }),
        ]),
      ],
    };
    const day2: EnrichedTimetableDay = {
      id: 11,
      event_id: 1,
      order: 1,
      tanggal: "2026-10-04",
      label: "Day 2",
      rows: [
        makeSlotRow([
          makeCell(1, 1, { nomor_tanding_id: 201, nomor_tanding_nama: "KUMITE -67", atlet_count: 6, matches: 5, est_duration_minutes: 25 }),
          makeCell(2, 2),
        ]),
      ],
    };
    const days = [day1, day2];
    const ensureCell = (row: EnrichedTimetableRow, tid: number) => row.cells.find((c) => c.tatami_id === tid) ?? null;
    const ntAthletes = {
      101: ["BUDI"],
      102: ["BUDI"],
      201: ["ANDI"],
    };

    // Move Day 1 T1 -> Day 2 T2 (empty target): resolves conflict on Day 1!
    const moveRes = moveOrSwapCellAcrossDays(
      days,
      { dayIndex: 0, rowIdx: 0, tatamiId: 1 },
      { dayIndex: 1, rowIdx: 0, tatamiId: 2 },
      ensureCell,
      ntAthletes
    );
    expect(moveRes).toEqual({ moved: true, swapped: false, crossDay: true });
    expect(day1.rows[0].cells[0].nomor_tanding_id).toBeNull();
    expect(day1.rows[0].conflicts).toHaveLength(0);
    expect(day2.rows[0].cells[1].nomor_tanding_id).toBe(101);
    expect(day2.rows[0].cells[1].tatami_id).toBe(2); // cell identity preserved

    // Swap Day 1 T2 <-> Day 2 T1 (occupied target)
    const swapRes = moveOrSwapCellAcrossDays(
      days,
      { dayIndex: 0, rowIdx: 0, tatamiId: 2 },
      { dayIndex: 1, rowIdx: 0, tatamiId: 1 },
      ensureCell,
      ntAthletes
    );
    expect(swapRes).toEqual({ moved: true, swapped: true, crossDay: true });
    expect(day1.rows[0].cells[1].nomor_tanding_id).toBe(201);
    expect(day2.rows[0].cells[0].nomor_tanding_id).toBe(102);
    // Day 2 now has 102 (BUDI) on T1 and 101 (BUDI) on T2 -> conflict detected immediately!
    expect(day2.rows[0].conflicts).toHaveLength(1);
    expect(day2.rows[0].conflicts[0].athlete_name).toBe("BUDI");
  });

  it("detects both same-row and cross-row wall-clock athlete overlaps reactively", () => {
    // T1 Row 0: 08:30–09:30 (60m, cat 1: BUDI)
    // T2 Row 0: 08:30–08:50 (20m, cat 2: CITRA)
    // T2 Row 1: 08:50–09:20 (30m, cat 3: BUDI) -> overlaps T1 Row 0 even though in Row 1!
    const rows = [
      makeSlotRow([
        makeCell(1, 1, { nomor_tanding_id: 1, nomor_tanding_nama: "KATA SENIOR", est_duration_minutes: 60 }),
        makeCell(2, 2, { nomor_tanding_id: 2, nomor_tanding_nama: "KATA JUNIOR", est_duration_minutes: 20 }),
      ]),
      makeSlotRow([
        makeCell(1, 1),
        makeCell(2, 2, { nomor_tanding_id: 3, nomor_tanding_nama: "KUMITE SENIOR", est_duration_minutes: 30 }),
      ]),
      makeLabelRow(),
    ];
    const ntAthletes = {
      1: ["BUDI"],
      2: ["CITRA"],
      3: ["BUDI"],
    };

    const clashes = computeDayConflicts(rows, [1, 2], 8 * 60 + 30, ntAthletes);
    expect(clashes).toHaveLength(1);
    expect(clashes[0].athleteName).toBe("BUDI");
    expect(clashes[0].source).toBe("time");
    expect(clashes[0].time1).toBe("08:30–09:30");
    expect(clashes[0].time2).toBe("08:50–09:20");
  });
});

describe("dayName and start time", () => {
  it("shows days in Indonesian, whatever follows the number", () => {
    expect(dayName("Day 1")).toBe("Hari 1");
    expect(dayName("Day 2, 5 Januari 2026")).toBe("Hari 2, 5 Januari 2026");
    expect(dayName("Hari 3")).toBe("Hari 3");
  });

  it("falls back to 08:00 without storage", () => {
    expect(readStartTime(1)).toBe("08:00");
    expect(() => saveStartTime(1, "09:00")).not.toThrow();
  });
});
