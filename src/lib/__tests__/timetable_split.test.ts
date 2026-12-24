import { describe, expect, it } from "vitest";
import { cellDisplayName, missingSplitParts, partCovers, splitPartShare } from "../timetable_split";
import { rowConflicts } from "../auto_schedule";
import type { EnrichedTimetableCell } from "../types";

describe("split category over two tatamis", () => {
  it("shares entries, bouts and minutes like the Rust side (split_part_share)", () => {
    // same cases as qa_tests::split_part_math
    expect(splitPartShare(9, 8, 40, "top")).toEqual({ entries: 5, matches: 4, minutes: 20 });
    expect(splitPartShare(9, 8, 40, "bottom")).toEqual({ entries: 4, matches: 3, minutes: 15 });
    expect(splitPartShare(9, 8, 40, "final")).toEqual({ entries: 2, matches: 1, minutes: 5 });
    expect(splitPartShare(9, 8, 40, "top_final")).toEqual({ entries: 5, matches: 5, minutes: 25 });
    expect(splitPartShare(9, 8, 40, "bottom_final")).toEqual({ entries: 4, matches: 4, minutes: 20 });
    expect(splitPartShare(9, 8, 40, null)).toEqual({ entries: 9, matches: 8, minutes: 40 });
    expect(splitPartShare(9, 8, 40, "unknown_part")).toEqual({ entries: 9, matches: 8, minutes: 40 });
  });

  it("handles small/zero entries and enforces the 5-minute floor when bouts exist", () => {
    expect(splitPartShare(0, 0, 0, "top")).toEqual({ entries: 0, matches: 0, minutes: 0 });
    expect(splitPartShare(-2, 0, 0, "bottom")).toEqual({ entries: 0, matches: 0, minutes: 0 });
    expect(splitPartShare(1, 0, 5, "final")).toEqual({ entries: 1, matches: 0, minutes: 0 });
    expect(splitPartShare(2, 1, 2, "final")).toEqual({ entries: 2, matches: 1, minutes: 5 });
    expect(splitPartShare(4, 3, 10, "bottom_final")).toEqual({ entries: 2, matches: 2, minutes: 7 });
  });

  it("computes partCovers truth table safely", () => {
    expect(partCovers("top", "top")).toBe(true);
    expect(partCovers("top", "bottom")).toBe(false);
    expect(partCovers("top_final", "top")).toBe(true);
    expect(partCovers("top_final", "final")).toBe(true);
    expect(partCovers("top_final", "bottom")).toBe(false);
    expect(partCovers("bottom_final", "bottom")).toBe(true);
    expect(partCovers("bottom_final", "final")).toBe(true);
    expect(partCovers("bottom_final", "top")).toBe(false);
    expect(partCovers("bogus_final", "final")).toBe(false);
  });

  it("knows which parts are still to place", () => {
    expect(missingSplitParts([])).toEqual([]);
    expect(missingSplitParts([null])).toEqual([]);
    expect(missingSplitParts(["top", "bottom"])).toEqual(["final"]);
    expect(missingSplitParts(["top_final", "bottom"])).toEqual([]);
    expect(missingSplitParts(["bottom_final"])).toEqual(["top"]);
    expect(missingSplitParts(["unknown_part"])).toEqual([]);
  });

  it("labels printed names safely and does not flag its own halves as a clash", () => {
    const cell = (tatami: number, part: EnrichedTimetableCell["part"] | string) =>
      ({ tatami_id: tatami, tatami_number: tatami, nomor_tanding_id: 7, nomor_tanding_nama: "KATA PERORANGAN PUTRA", custom_text: "", part }) as EnrichedTimetableCell;
    expect(cellDisplayName(cell(1, "top"))).toBe("KATA PERORANGAN PUTRA (POOL ATAS)");
    expect(cellDisplayName(cell(1, null))).toBe("KATA PERORANGAN PUTRA");
    expect(cellDisplayName(cell(1, "unknown_part"))).toBe("KATA PERORANGAN PUTRA");
    expect(
      cellDisplayName({ nomor_tanding_nama: "", custom_text: "", part: "bottom_final" })
    ).toBe("POOL BAWAH + FINAL");
    expect(rowConflicts([cell(1, "top"), cell(2, "bottom")], { 7: ["A", "B", "C", "D"] })).toEqual([]);
    // the half that ends with the final is still another half
    expect(rowConflicts([cell(1, "top_final"), cell(2, "bottom")], { 7: ["A", "B"] })).toEqual([]);
    expect(rowConflicts([cell(1, "top"), cell(2, "bottom_final")], { 7: ["A", "B"] })).toEqual([]);
    expect(rowConflicts([cell(1, "top"), cell(2, "final")], { 7: ["A", "B"] })).toHaveLength(2);
  });
});
