import { describe, expect, it } from "vitest";
import { drawingBlocked, knockoutBouts } from "../bagan_helpers";

describe("drawingBlocked", () => {
  it("allows a category with athletes and no finished bouts", () => {
    expect(drawingBlocked({ athlete_count: 1 })).toBeNull();
    expect(drawingBlocked({ athlete_count: 64, finished_matches: 0 })).toBeNull();
  });
  it("says why a category cannot be drawn", () => {
    expect(drawingBlocked({ athlete_count: 8, finished_matches: 1 })).toBe("Sudah bertanding");
    expect(drawingBlocked({ athlete_count: 0 })).toBe("Belum ada atlet");
    expect(drawingBlocked({ athlete_count: 65 })).toBe("Lebih dari 64 atlet");
  });
});

describe("knockoutBouts", () => {
  it("counts one bout less than the athletes, per category", () => {
    expect(knockoutBouts([{ athlete_count: 9 }, { athlete_count: 36 }])).toBe(43);
    expect(knockoutBouts([{ athlete_count: 1 }, { athlete_count: 0 }])).toBe(0);
  });
});
