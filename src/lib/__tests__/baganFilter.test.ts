import { describe, expect, it } from "vitest";
import {
  extractDayOptions,
  extractTatamiOptions,
  filterBagansBySchedule,
  normalizeDayDate,
  resolveDefaultBaganFilter,
  tatamiFromRole,
} from "../baganFilter";
import type { BaganItem, BracketGroup } from "../types";

const sampleGroups: BracketGroup[] = [
  {
    day_id: 10,
    day_order: 0,
    day_label: "Hari 1",
    day_date: "2026-12-20",
    tatami_id: 1,
    tatami_number: 1,
    bagan_ids: [101, 102],
  },
  {
    day_id: 10,
    day_order: 0,
    day_label: "Hari 1",
    day_date: "2026-12-20",
    tatami_id: 2,
    tatami_number: 2,
    bagan_ids: [103],
  },
  {
    day_id: 20,
    day_order: 1,
    day_label: "Hari 2",
    day_date: "2026-12-21",
    tatami_id: 1,
    tatami_number: 1,
    bagan_ids: [201],
  },
  {
    day_id: 20,
    day_order: 1,
    day_label: "Hari 2",
    day_date: "2026-12-21",
    tatami_id: 2,
    tatami_number: 2,
    bagan_ids: [203, 202],
  },
];

function makeBagan(id: number, kode: string): BaganItem {
  return {
    id,
    event_id: 1,
    nama_bagan: `Bagan ${id}`,
    nomor_tanding_id: id,
    tipe_tanding: "2",
    juara_1_id: null,
    juara_2_id: null,
    juara_3a_id: null,
    juara_3b_id: null,
    peringkat_5_id: null,
    peringkat_6_id: null,
    peringkat_7_id: null,
    peringkat_8_id: null,
    round_robin: false,
    pool: 1,
    kode,
    is_bob: false,
    has_vr: false,
  };
}

describe("baganFilter", () => {
  it("normalizes ISO and DMY date formats", () => {
    expect(normalizeDayDate("2026-12-21")).toBe("2026-12-21");
    expect(normalizeDayDate("2026-12-21T08:30:00")).toBe("2026-12-21");
    expect(normalizeDayDate("21-12-2026")).toBe("2026-12-21");
    expect(normalizeDayDate("5/1/2026")).toBe("2026-01-05");
    expect(normalizeDayDate("")).toBeNull();
    expect(normalizeDayDate(null)).toBeNull();
  });

  it("extracts tatami number from role", () => {
    expect(tatamiFromRole("admin_tatami_2")).toBe(2);
    expect(tatamiFromRole("admin_tatami_12")).toBe(12);
    expect(tatamiFromRole("admin_utama")).toBeNull();
    expect(tatamiFromRole("admin_tatami_0")).toBeNull();
  });

  it("extracts sorted day and tatami options and marks today", () => {
    const days = extractDayOptions(sampleGroups, "2026-12-21");
    expect(days.map((d) => [d.label, d.dayId, d.isToday])).toEqual([
      ["Hari 1", 10, false],
      ["Hari 2", 20, true],
    ]);

    const tatamis = extractTatamiOptions(sampleGroups);
    expect(tatamis.map((t) => [t.tatamiNumber, t.shortLabel])).toEqual([
      [1, "T1"],
      [2, "T2"],
    ]);
  });

  it("defaults to matching day AND tatami when both match (Day 2 + Tatami 2)", () => {
    expect(
      resolveDefaultBaganFilter(sampleGroups, {
        activeRole: "admin_tatami_2",
        todayIso: "2026-12-21",
      })
    ).toEqual({ dayId: 20, tatami: 2 });
  });

  it("defaults to matching day + all tatami when role is admin_utama", () => {
    expect(
      resolveDefaultBaganFilter(sampleGroups, {
        activeRole: "admin_utama",
        todayIso: "2026-12-21",
      })
    ).toEqual({ dayId: 20, tatami: "all" });
  });

  it("defaults to all days + matching tatami when date differs from schedule", () => {
    expect(
      resolveDefaultBaganFilter(sampleGroups, {
        activeRole: "admin_tatami_2",
        todayIso: "2026-12-25",
      })
    ).toEqual({ dayId: "all", tatami: 2 });
  });

  it("defaults to all + all when neither day nor tatami matches", () => {
    expect(
      resolveDefaultBaganFilter(sampleGroups, {
        activeRole: "admin_utama",
        todayIso: "2026-12-25",
      })
    ).toEqual({ dayId: "all", tatami: "all" });

    expect(
      resolveDefaultBaganFilter(sampleGroups, {
        activeRole: "admin_tatami_9",
        todayIso: "2026-12-25",
      })
    ).toEqual({ dayId: "all", tatami: "all" });
  });

  it("defaults to all + all when schedule is empty", () => {
    expect(
      resolveDefaultBaganFilter([], {
        activeRole: "admin_tatami_2",
        todayIso: "2026-12-21",
      })
    ).toEqual({ dayId: "all", tatami: "all" });
  });

  it("filters bagans by day/tatami and preserves schedule order when filtered", () => {
    const bagans = [
      makeBagan(101, "001"),
      makeBagan(102, "002"),
      makeBagan(103, "003"),
      makeBagan(201, "004"),
      makeBagan(202, "005"),
      makeBagan(203, "006"),
      makeBagan(999, "007"), // unscheduled
    ];

    // All + All keeps every bagan including unscheduled in original order
    expect(filterBagansBySchedule(bagans, sampleGroups, "all", "all").map((b) => b.id)).toEqual([
      101, 102, 103, 201, 202, 203, 999,
    ]);

    // Day 2 + Tatami 2 returns [203, 202] in timetable slot order!
    expect(filterBagansBySchedule(bagans, sampleGroups, 20, 2).map((b) => b.id)).toEqual([
      203, 202,
    ]);

    // Day 1 + All returns [101, 102, 103]
    expect(filterBagansBySchedule(bagans, sampleGroups, 10, "all").map((b) => b.id)).toEqual([
      101, 102, 103,
    ]);

    // All + Tatami 2 returns [103, 203, 202]
    expect(filterBagansBySchedule(bagans, sampleGroups, "all", 2).map((b) => b.id)).toEqual([
      103, 203, 202,
    ]);
  });
});
