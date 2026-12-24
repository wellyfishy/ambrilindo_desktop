import { describe, expect, it } from "vitest";
import { textCell } from "$lib/auto_schedule";
import { buildRoster, rosterDay, rosterEntries, rosterName } from "$lib/roster_sheet";
import type { EnrichedTimetableCell, EnrichedTimetableRow } from "$lib/types";

const cat = (tid: number, id: number, nama: string, minutes: number): EnrichedTimetableCell => ({
  ...textCell(tid, tid, ""),
  nomor_tanding_id: id,
  nomor_tanding_nama: nama,
  atlet_count: 8,
  est_duration_minutes: minutes,
});
const row = (...cells: EnrichedTimetableCell[]): EnrichedTimetableRow => ({
  id: 0, day_id: 1, order: 0, row_type: "slot", time_label: "", label_text: "", cells, conflicts: [],
});
const label = (label_text: string, time_label: string): EnrichedTimetableRow => ({ ...row(), row_type: "label", label_text, time_label });
const flat = (rows: EnrichedTimetableRow[]) =>
  buildRoster(rows, [1, 2], 9 * 60).map((b) =>
    b.type === "band" ? `= ${b.text} ${b.time}`.trim() : b.rows.map((r) => r.map((i) => (i ? `#${i.seq} ${i.time} ${i.title}` : "")).join(" | ")),
  );

describe("printed roster", () => {
  it("separate ISHOMA cells become one line and take no number", () => {
    const rows = [
      row(cat(1, 1, "A", 60), cat(2, 2, "B", 30)),
      row(textCell(1, 1, "ISHOMA"), cat(2, 3, "C", 60)),
      row(cat(1, 4, "D", 30), textCell(2, 2, "ISHOMA")),
      row(textCell(1, 1, ""), cat(2, 5, "E", 30)),
    ];
    expect(flat(rows)).toEqual([["#1 09:00 A | #1 09:00 B", " | #2 09:30 C"], "= ISHOMA", ["#2 11:00 D | #3 11:30 E"]]);
  });

  it("a tatami without its own ISHOMA is split by the clock", () => {
    const rows = [
      row(cat(1, 1, "A", 60), cat(2, 2, "B", 60)),
      row(textCell(1, 1, "ISHOMA"), cat(2, 3, "C", 30)),
    ];
    expect(flat(rows)).toEqual([["#1 09:00 A | #1 09:00 B"], "= ISHOMA 10:00 - 11:00", [" | #2 10:00 C"]]);
  });

  it("keeps label rows, leaves no gaps and gives a short break no number", () => {
    const rows = [
      label("UPACARA", "09:00 - 09:30"),
      row(cat(1, 1, "A", 30), cat(2, 2, "B", 30)),
      row(textCell(1, 1, ""), textCell(2, 2, "JEDA 10 MENIT")),
      row(cat(1, 3, "C", 30), cat(2, 4, "D", 30)),
      label("ISHOMA", "12:00 - 13:00"),
      row(cat(1, 5, "E", 30), textCell(2, 2, "")),
    ];
    expect(flat(rows)).toEqual([
      "= UPACARA 09:00 - 09:30",
      ["#1 09:30 A | #1 09:30 B", "#2 10:00 C | #0 10:00 JEDA 10 MENIT", " | #2 10:10 D"],
      "= ISHOMA 12:00 - 13:00",
      ["#3 13:00 E | "],
    ]);
  });

  it("writes the date once, in Indonesian", () => {
    const date = "Minggu, 20 Desember 2026";
    expect(rosterDay({ label: "Day 1, 20 Desember 2026", tanggal: "2026-12-20" })).toEqual({ title: "Hari 1", date });
    expect(rosterDay({ label: "Day 1", tanggal: null })).toEqual({ title: "Hari 1", date: "" });
  });

  it("splits the name into age group and category, and counts teams as teams", () => {
    expect(rosterName("TOURNAMENT PRA USIA DINI - KUMITE -20 KG PUTRA")).toEqual({ group: "PRA USIA DINI", title: "KUMITE -20\u00a0KG PUTRA" });
    expect(rosterName("KATA PERORANGAN PUTRA")).toEqual({ group: "", title: "KATA PERORANGAN PUTRA" });
    expect(rosterEntries("SENIOR - KATA BEREGU PUTRI", 3)).toBe("3 tim");
    expect(rosterEntries("SENIOR - KATA PERORANGAN PUTRI", 3)).toBe("3 atlet");
  });
});
