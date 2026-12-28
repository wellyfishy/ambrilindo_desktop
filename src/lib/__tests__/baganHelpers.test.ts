import { describe, expect, it } from "vitest";
import {
  computeDefaultDrawingSelection,
  detectCandidateGender,
  filterActiveVrCategoryIds,
  initialDrawingSelection,
  isBobBaganName,
  isFestivalBaganName,
} from "../bagan_helpers";

describe("bagan_helpers", () => {
  it("matches BOB brackets on whole words only (no false positives)", () => {
    expect(isBobBaganName("BEST OF THE BEST KUMITE SENIOR PUTRA")).toBe(true);
    expect(isBobBaganName("BOB KATA PUTRI")).toBe(true);
    expect(isBobBaganName("KUMITE SENIOR - BOB")).toBe(true);
    expect(isBobBaganName("BOBBY OPEN KUMITE")).toBe(false);
    expect(isBobBaganName("KABOB CHAMPIONSHIP")).toBe(false);
    expect(isBobBaganName("KUMITE SENIOR -67 KG PUTRA")).toBe(false);
  });

  it("classifies festival brackets by name or F-prefixed code", () => {
    expect(isFestivalBaganName("FESTIVAL KATA USIA DINI PUTRA", "001")).toBe(true);
    expect(isFestivalBaganName("KUMITE PEMULA", "F01")).toBe(true);
    expect(isFestivalBaganName("KUMITE SENIOR -67 KG PUTRA", "006")).toBe(false);
  });

  it("detects Putra / Putri / Campuran accurately for BOB filtering", () => {
    expect(detectCandidateGender("KUMITE SENIOR -67 KG PUTRA")).toBe("putra");
    expect(detectCandidateGender("KATA PERORANGAN SENIOR PUTRI")).toBe("putri");
    expect(detectCandidateGender("KATA BEREGU CAMPURAN PUTRA PUTRI")).toBe("campuran");
    expect(detectCandidateGender("KATA BEREGU SENIOR")).toBe("campuran");
  });

  it("selects only undrawn, unlocked categories with athletes by default", () => {
    const selected = computeDefaultDrawingSelection([
      { id: 1, athlete_count: 8, bagan_count: 0, finished_matches: 0 },
      { id: 2, athlete_count: 8, bagan_count: 1, finished_matches: 0 }, // already drawn
      { id: 3, athlete_count: 0, bagan_count: 0, finished_matches: 0 }, // 0 athletes
      { id: 4, athlete_count: 4, bagan_count: 1, finished_matches: 2 }, // locked
      { id: 5, athlete_count: 2, bagan_count: 0, finished_matches: 0 },
    ]);
    expect(selected).toEqual([1, 5]);
  });

  it("scopes active VR IDs strictly to selected Kumite categories", () => {
    const categories = [
      { id: 10, is_kumite: true },
      { id: 11, is_kumite: false }, // Kata
      { id: 12, is_kumite: true }, // Kumite but not selected
    ];
    expect(filterActiveVrCategoryIds([10, 11, 12], [10, 11], categories)).toEqual([10]);
  });

  it("chooses only the category whose drawing button was pressed", () => {
    const categories = [
      { id: 1, athlete_count: 4, bagan_count: 0, finished_matches: 0 },
      { id: 2, athlete_count: 8, bagan_count: 0, finished_matches: 0 },
      { id: 3, athlete_count: 8, bagan_count: 1, finished_matches: 2 },
      { id: 4, athlete_count: 0, bagan_count: 0, finished_matches: 0 },
    ];
    expect(initialDrawingSelection(categories, 2)).toEqual([2]);
    expect(initialDrawingSelection(categories)).toEqual([1, 2]);
    // Played already, without athletes, or gone: as if the dialog was opened without a category.
    for (const id of [3, 4, 99]) expect(initialDrawingSelection(categories, id)).toEqual([1, 2]);
  });
});
