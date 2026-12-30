import { describe, expect, it } from "vitest";
import { textCell } from "$lib/auto_schedule";
import type { DaySchedule, ScheduledClass } from "$lib/roster_scheduler";
import { classLabel, dayWarnings, rosterDay, rosterName, rosterTitle, dayParts, daysTitle, hasOpenClasses } from "$lib/roster_sheet";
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

describe("printed roster", () => {
  it("warns about a day without lunch, without a date or with a category nobody can win", () => {
    const tatamis = [{ id: 1, tatami_number: 1 }, { id: 2, tatami_number: 2 }];
    const kinds = (rows: EnrichedTimetableRow[], tanggal: string | null = "2026-12-20") =>
      dayWarnings({ label: "Day 1", tanggal, rows }, tatamis, 9 * 60).map((w) => w.short);
    const morning = row(cat(1, 1, "A", 180), cat(2, 2, "B", 180));
    const later = row(cat(1, 3, "C", 120), cat(2, 4, "D", 120));
    const lunch = label("ISHOMA / ISTIRAHAT SIANG", "12:00 - 13:00");

    expect(kinds([morning, later], null)).toEqual(["Belum ada istirahat siang", "Tanggal belum diisi"]);
    expect(kinds([morning, lunch, later])).toEqual([]);
    expect(kinds([morning, later, lunch])).toEqual(["Belum ada istirahat siang"]);
    expect(kinds([morning, row(textCell(1, 1, "ISHOMA"), textCell(2, 2, "")), later])).toEqual(["Belum ada istirahat siang di Tatami 2"]);
    expect(kinds([morning])).toEqual([]);
    // done at 10:00, on again after lunch: that tatami had its break
    expect(kinds([row(cat(1, 1, "A", 60), cat(2, 2, "B", 180)), lunch, later])).toEqual([]);
    expect(kinds([], null)).toEqual([]);
    expect(kinds([row({ ...cat(1, 1, "SENIOR - KATA PERORANGAN PUTRA", 15), atlet_count: 1 })])).toEqual(["1 nomor tanding tanpa lawan"]);
  });

  it("writes the date once, in Indonesian", () => {
    const date = "Minggu, 20 Desember 2026";
    expect(rosterDay({ label: "Day 1, 20 Desember 2026", tanggal: "2026-12-20" })).toEqual({ title: "Hari 1", date });
    expect(rosterDay({ label: "Day 1", tanggal: null })).toEqual({ title: "Hari 1", date: "" });
  });

  it("splits the name into age group and category", () => {
    expect(rosterName("TOURNAMENT PRA USIA DINI - KUMITE -20 KG PUTRA")).toEqual({ group: "PRA USIA DINI", title: "KUMITE -20\u00a0KG PUTRA" });
    expect(rosterName("KATA PERORANGAN PUTRA")).toEqual({ group: "", title: "KATA PERORANGAN PUTRA" });
  });

  it("names a class the way coaches say it, merged festival classes with all their names", () => {
    expect(classLabel("FESTIVAL PRA USIA DINI - KUMITE -20 KG PUTRA")).toBe("Pra Usia Dini Kumite -20\u00a0Kg Putra");
    expect(classLabel("TOURNAMENT UNDER 21 - KATA PERORANGAN PUTRI")).toBe("Under 21 Kata Perorangan Putri");
    expect(rosterTitle({ id: 1, name: "FESTIVAL PEMULA - KATA PERORANGAN PUTRA" }, new Map([[1, ["FESTIVAL PEMULA - KATA PERORANGAN PUTRA", "FESTIVAL PRA PEMULA - KATA PERORANGAN PUTRA"]]]))).toBe(
      "Pemula Kata Perorangan Putra + Pra Pemula Kata Perorangan Putra",
    );
  });

  const paperDay = (blocks: string[][][]) =>
    ({
      dayIndex: 1, dateIso: null, startMin: 480, targetEndMin: 1020,
      breaks: blocks.slice(1).map(() => ({ label: "ISHOMA", startMin: 720, endMin: 780, overflowToleranceMin: 15 })),
      tatamis: blocks[0].map((_, k) => ({
        tatamiIndex: k, tatamiNumber: k + 1,
        items: blocks.flatMap((b, blockIndex) => b[k].map((name, i) => ({ id: i, name, blockIndex, entryCount: 3, category: name.startsWith("FESTIVAL") ? "FESTIVAL" : "OPEN" }) as ScheduledClass)),
      })),
    }) as unknown as DaySchedule;
  const flat = (parts: ReturnType<typeof dayParts>) => parts.map((p) => p.rows.map((r) => r.map((c) => (c ? `#${c.no} ${c.name} (${c.count})` : "-"))));

  it("the festival is one row per tatami, and the turns go on counting after it", () => {
    const day = paperDay([[["FESTIVAL A - KATA PUTRA", "FESTIVAL B - KUMITE PUTRA", "PEMULA - KATA PUTRA"], ["PEMULA - KATA PUTRI"]], [["SENIOR - KATA PUTRA"], []]]);
    expect(hasOpenClasses([day])).toBe(true);
    expect(flat(dayParts(day, true))).toEqual([
      [["#1 FESTIVAL (6)", "#1 PEMULA KATA PUTRI (3)"], ["#2 PEMULA KATA PUTRA (3)", "-"]],
      [["#3 SENIOR KATA PUTRA (3)", "-"]],
    ]);
  });

  it("an event with only festival keeps its classes, or nothing would be left to read", () => {
    const day = paperDay([[["FESTIVAL A - KATA PUTRA", "FESTIVAL B - KUMITE PUTRA"]]]);
    expect(hasOpenClasses([day])).toBe(false);
    expect(flat(dayParts(day, false))).toEqual([[["#1 FESTIVAL A KATA PUTRA (3)"], ["#2 FESTIVAL B KUMITE PUTRA (3)"]]]);
  });

  it("names the days on the sheet together", () => {
    const d = (dayIndex: number, dateIso: string | null = null) => ({ dayIndex, dateIso });
    expect(daysTitle([d(1), d(2), d(3)])).toBe("HARI 1–3");
    expect(daysTitle([d(2, "2026-12-20")])).toBe("HARI 2 • Minggu, 20 Desember 2026");
    expect(daysTitle([])).toBe("");
  });
});
