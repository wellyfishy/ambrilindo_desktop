import { describe, expect, it } from "vitest";
import { textCell } from "$lib/auto_schedule";
import type { DaySchedule, ScheduledClass } from "$lib/roster_scheduler";
import { classLabel, dayWarnings, rosterDay, rosterName, rosterTitle, splitPage, wholePages } from "$lib/roster_sheet";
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
    expect(kinds([row({ ...cat(1, 1, "SENIOR - KATA PERORANGAN PUTRA", 15), atlet_count: 1 })])).toEqual(["1 kategori tanpa lawan"]);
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

  describe("pages", () => {
    const day = (rows: number[][]): DaySchedule => ({
      dayIndex: 1, dateIso: null, startMin: 480, targetEndMin: 1020,
      breaks: rows.slice(1).map(() => ({ label: "ISHOMA", startMin: 720, endMin: 780, overflowToleranceMin: 15 })),
      tatamis: rows[0].map((_, k) => ({
        tatamiIndex: k, tatamiNumber: k + 1, homeGender: null, totalMatches: 0, totalEntries: 0, totalTeams: 0, endMin: 0,
        items: rows.flatMap((block, b) => Array.from({ length: block[k] }, () => ({ blockIndex: b }) as ScheduledClass)),
      })),
    });
    const sizes = (d: DaySchedule, room: number) => {
      const [page] = wholePages([d]);
      return { room, banner: 20, blockFrame: 40, rows: page.blocks.map((b) => b.to.map((n) => Array(n).fill(10) as number[])) };
    };

    it("four tatamis on a page at most", () => {
      expect(wholePages([day([[1, 1, 1, 1, 1, 1]])]).map((p) => p.columns)).toEqual([[0, 1, 2, 3], [4, 5]]);
    });

    it("a day that is too long goes on on a next page, every row once and none cut", () => {
      const d = day([[12, 9], [20, 31]]);
      const pages = splitPage(wholePages([d])[0], sizes(d, 250));
      expect(pages.length).toBeGreaterThan(1);
      expect(pages.map((p) => p.part)).toEqual(pages.map((_, i) => i));
      for (const block of [0, 1])
        for (const k of [0, 1]) {
          const parts = pages.flatMap((p) => p.blocks.filter((b) => b.block === block).map((b) => [b.from[k], b.to[k]]));
          expect(parts[0][0]).toBe(0);
          parts.slice(1).forEach((p, i) => expect(p[0]).toBe(parts[i][1]));
          expect(parts[parts.length - 1][1]).toBe([[12, 9], [20, 31]][block][k]);
        }
      for (const p of pages) {
        const used = p.blocks.reduce((n, b) => n + (b.block > 0 ? 20 : 0) + 40 + 10 * Math.max(...b.to.map((to, k) => to - b.from[k])), 0);
        expect(used).toBeLessThanOrEqual(250);
      }
    });

    it("ends also when nothing fits", () => {
      const d = day([[3]]);
      expect(splitPage(wholePages([d])[0], sizes(d, 5))).toHaveLength(3);
    });
  });
});
