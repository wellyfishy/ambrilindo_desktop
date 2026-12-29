import { describe, expect, it } from "vitest";
import { scheduledTatami } from "../baganFilter";
import type { BracketGroup } from "../types";

const group = (day_date: string, tatami_number: number, bagan_ids: number[]) =>
  ({ day_id: 1, day_order: 1, day_label: "", day_date, tatami_id: 80 + tatami_number, tatami_number, bagan_ids }) as BracketGroup;

describe("scheduledTatami", () => {
  const groups = [group("2026-12-28", 1, [5]), group("2026-12-28", 2, [7]), group("2026-12-29", 3, [7])];

  it("gives the tatami of the jadwal, today's first", () => {
    expect(scheduledTatami(groups, 7, "2026-12-28")).toBe(2);
    expect(scheduledTatami(groups, 7, "2026-12-29")).toBe(3);
    expect(scheduledTatami(groups, 7, "2027-01-05")).toBe(2);
  });

  it("knows nothing about a bagan outside the jadwal", () => {
    expect(scheduledTatami(groups, 9, "2026-12-28")).toBeNull();
  });
});
