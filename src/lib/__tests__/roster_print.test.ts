import { render } from "svelte/server";
import { describe, expect, it } from "vitest";
import { computeColumnTimes, textCell } from "$lib/auto_schedule";
import RosterSheet from "$lib/components/RosterSheet.svelte";
import TatamiRosterSheet from "$lib/components/TatamiRosterSheet.svelte";
import { applyTiming, festivalAssignments, makeRoster, notPlayed, prepareTimetable, readSchedule, scheduleSlots, type RosterRequest } from "$lib/roster_adapter";
import { DEFAULT_CONFIG, validateSchedule } from "$lib/roster_scheduler";
import { defaultRosterSettings, mergeRosterSettings } from "$lib/roster_settings";
import { dayParts } from "$lib/roster_sheet";
import type { BaganItem, EnrichedTimetableDay, FestivalRosterData, TatamiItem as Tatami, TimetableEditorData } from "$lib/types";
import PaperFrame from "./PaperFrame.svelte";
import { category, demoCategories, demoTatamis } from "./demo_event";

const START = 480;
const emptyDay = (i: number): EnrichedTimetableDay => ({ id: 40 + i, event_id: 1, order: i, tanggal: null, label: `Day ${i + 1}`, rows: [] });
const request = (over: Partial<RosterRequest> = {}): RosterRequest => {
  const categories = demoCategories();
  applyTiming([], categories, defaultRosterSettings());
  return {
    days: [emptyDay(0)], dayIndexes: [0], rebuild: true, categories, tatamis: demoTatamis, startMin: START,
    settings: defaultRosterSettings(), includeLunch: true, include: () => true, ntAthletes: {}, ...over,
  };
};
const text = (html: string) => html.replace(/<style[\s\S]*?<\/style>/g, "").replace(/<!--[\s\S]*?-->/g, "").replace(/<[^>]+>/g, " ").replace(/&nbsp;|\u00a0/g, " ").replace(/&amp;/g, "&").replace(/\s+/g, " ").trim();

describe("Jadwal rows and the roster say the same", () => {
  const req = request();
  const result = makeRoster(req);
  const day = { ...req.days[0], rows: result.rows.get(0)! };

  it("what is read back from the rows passes every check", () => {
    const report = validateSchedule(result.schedules, DEFAULT_CONFIG);
    expect(report.checks.filter((c) => !c.ok)).toEqual([]);
    expect(result.schedules[0].tatamis.reduce((n, t) => n + t.items.length, 0)).toBe(61);
    expect(result.scheduled).toBe(61);
  });

  it("keeps its times after a save: only ids and texts are stored, the backend has other minutes", () => {
    const stored = structuredClone(day);
    for (const r of stored.rows) for (const c of r.cells) if (c.nomor_tanding_id) Object.assign(c, { est_duration_minutes: 15, matches: 99, atlet_count: 3 });
    const categories = demoCategories().map((c) => ({ ...c, roster_class: undefined, est_duration_minutes: 15 }));
    applyTiming([stored], categories, defaultRosterSettings());
    expect(readSchedule(stored, demoTatamis, categories, START)).toEqual(result.schedules[0]);
  });

  it("the grid shows the times of the roster", () => {
    demoTatamis.forEach((t, k) => {
      const items = result.schedules[0].tatamis[k].items;
      const slots = Object.entries(computeColumnTimes(day.rows, t.id, START).slots).filter(([r]) => day.rows[+r].cells[k].nomor_tanding_id);
      expect(slots.map(([, s]) => s.start)).toEqual(items.map((c) => c.startMin));
    });
  });

  it("adds what is missing after what is there, and leaves other days alone", () => {
    const festival = makeRoster(request({ include: (c) => c.is_festival }));
    const first = { ...emptyDay(0), rows: festival.rows.get(0)! };
    const added = makeRoster(request({ days: [first], rebuild: false }));
    expect(added.rows.get(0)!.slice(0, first.rows.length)).toEqual(first.rows);
    expect(added.schedules[0].tatamis.reduce((n, t) => n + t.items.length, 0)).toBe(61);
    expect(validateSchedule(added.schedules, DEFAULT_CONFIG).checks.filter((c) => !c.ok)).toEqual([]);

    const second = makeRoster(request({ days: [first, emptyDay(1)], dayIndexes: [1] }));
    expect(second.scheduled).toBe(50);
    expect([...second.rows.keys()]).toEqual([1]);
  });

  it("adding after lunch does not stop for lunch again", () => {
    const morning = makeRoster(request({ include: (c) => c.discipline === "kata" }));
    const first = { ...emptyDay(0), rows: morning.rows.get(0)! };
    const added = makeRoster(request({ days: [first], rebuild: false }));
    expect(added.rows.get(0)!.filter((r) => r.label_text === "ISHOMA").length).toBeLessThanOrEqual(1);
    expect(validateSchedule(added.schedules, DEFAULT_CONFIG).checks[3].problems).toEqual([]);
  });

  it("an old FESTIVAL session fails the check and an old ISHOMA cell is still a break", () => {
    const [a, b] = demoTatamis;
    const row = (x: string, y: string) => ({ id: 0, day_id: 1, order: 0, row_type: "slot" as const, time_label: "", label_text: "", conflicts: [], cells: [textCell(a.id, 1, x), textCell(b.id, 2, y)] });
    const old = readSchedule({ order: 0, tanggal: null, rows: [row("FESTIVAL (15 ATLET, 9 PARTAI, 35 MENIT)", "UPACARA 30 MENIT"), row("ISHOMA", "ISHOMA"), row("FINAL", "")] }, [a, b], demoCategories(), START);
    expect(validateSchedule([old], DEFAULT_CONFIG).checks[1].problems).toHaveLength(1);
    expect(old.breaks).toHaveLength(1);
    expect(old.tatamis[0].items.map((c) => [c.name.split(" ")[0], c.blockIndex, c.matchCount])).toEqual([["FESTIVAL", 0, 9], ["FINAL", 1, 0]]);
  });

  it("drawn brackets give the bouts, merged festival classes are one class", () => {
    const data = {
      categories: [category(1, "FESTIVAL PEMULA - KATA PERORANGAN PUTRA", 1), category(2, "FESTIVAL PRA PEMULA - KATA PERORANGAN PUTRA", 1), category(3, "SENIOR - KUMITE -60 KG PUTRA", 8)],
      days: [], festival_session: [],
    } as unknown as TimetableEditorData;
    const member = (id: number) => ({ id, nama: data.categories[id - 1].nama, atlet_count: 1 });
    const festival = { sections: [{ tatami_id: 71, categories: [{ id: 1, atlet_count: 2, mixed_from: [member(1), member(2)], matches: [] }] }, { tatami_id: 72, categories: [] }] } as unknown as FestivalRosterData;
    const bagans = [{ nomor_tanding_id: 3, total_matches: 6 }, { nomor_tanding_id: 3, total_matches: 3 }] as BaganItem[];
    const out = prepareTimetable(data, bagans, festival, defaultRosterSettings());
    expect(out.categories.map((c) => [c.id, c.atlet_count, c.matches])).toEqual([[1, 2, 1], [3, 8, 9]]);
    expect(out.categories[0].merged_names).toHaveLength(2);

    const cell = { ...textCell(72, 2, ""), nomor_tanding_id: 1 };
    const days = [{ ...emptyDay(0), rows: [{ id: 0, day_id: 1, order: 0, row_type: "slot" as const, time_label: "", label_text: "", conflicts: [], cells: [cell] }] }];
    expect(festivalAssignments(days, festival)).toEqual({ "71": [], "72": [1] });
    expect(festivalAssignments([], festival)).toBeNull();

    // Merged after both were scheduled: one place stays. Only the second was scheduled: the merge takes it.
    const placed = (...ids: number[]) => {
      const d = [{ ...emptyDay(0), rows: ids.map((id, i) => ({ ...days[0].rows[0], order: i, cells: [{ ...textCell(72, 2, ""), nomor_tanding_id: id }] })) }];
      prepareTimetable({ ...data, days: d }, [], festival, defaultRosterSettings());
      return d[0].rows.map((r) => r.cells[0].nomor_tanding_id);
    };
    expect(placed(2, 3, 1)).toEqual([null, 3, 1]);
    expect(placed(2, 3)).toEqual([1, 3]);
    const at = [{ ...emptyDay(0), rows: days[0].rows.map((r) => ({ ...r, cells: [{ ...cell, est_duration_minutes: 10 }] })) }];
    expect([...scheduleSlots(at, [{ id: 72 }] as Tatami[], 8 * 60)]).toEqual([[1, { tatami_id: 72, day: "Hari 1", time: "08:00" }]]);
  });

  it("settings that make no sense fall back", () => {
    const s = mergeRosterSettings({ targetEnd: "abc", changeoverMin: -4, minutesPerMatch: { KATA_MUDA: 0 }, pins: { FESTIVAL: 1, SENIOR: 0 } });
    expect([s.targetEnd, s.changeoverMin, s.minutesPerMatch.KATA_MUDA, s.pins]).toEqual(["17:00", 4, 3, { FESTIVAL: 1 }]);
  });
});

describe("sheets", () => {
  const req = request();
  const { schedules } = makeRoster(req);
  const base = { days: schedules, timezone: "WITA", eventName: "Kejuaraan Demo", kopNama: "Panitia" };
  const master = render(PaperFrame, { props: { sheet: RosterSheet, props: { ...base, notPlayed: notPlayed(req.categories) } } }).body;
  const perTatami = render(PaperFrame, { props: { sheet: TatamiRosterSheet, props: base } }).body;

  it("8. no rowspan; the days share one sheet, the tatami roster has a table per tatami", () => {
    for (const html of [master, perTatami]) {
      expect(html).not.toMatch(/rowspan/i);
      expect(validateSchedule(schedules, DEFAULT_CONFIG, html).ok).toBe(true);
    }
    expect(perTatami.match(/<table/g)).toHaveLength(4);
    const days = makeRoster(request({ days: [emptyDay(0), emptyDay(1), emptyDay(2)], dayIndexes: [0, 1, 2] })).schedules;
    const html = render(PaperFrame, { props: { sheet: RosterSheet, props: { ...base, days, notPlayed: [] } } }).body;
    const filled = days.filter((d) => d.tatamis.some((t) => t.items.length));
    expect(filled.length).toBeGreaterThan(1);
    expect(html.match(/class="paper"/g)).toHaveLength(1);
    expect(html.match(/<table/g)).toHaveLength(filled.length);
  });

  /** The columns as they are on paper: "#1 NAME (8)" from the top. */
  const columns = (html: string) => {
    const rows = [...html.matchAll(/<tr[^>]*>([\s\S]*?)<\/tr>/g)].map((m) => [...m[1].matchAll(/<td[^>]*>([\s\S]*?)<\/td>/g)].map((x) => text(x[1]))).filter((r) => r.length === demoTatamis.length);
    return demoTatamis.map((_, k) => rows.map((r) => r[k]).filter((x) => x !== "-"));
  };

  it("every open class is there once, in its order, under its tatami; the festival is one row", () => {
    const parts = dayParts(schedules[0], true);
    const items = (k: number) => parts.flatMap((p) => p.rows.map((r) => r[k])).filter((c) => c !== null);
    expect(columns(master)).toEqual(demoTatamis.map((_, k) => items(k).map((c) => `#${c.no} ${c.name} (${c.count})`.replace(/\u00a0/g, " "))));
    schedules[0].tatamis.forEach((t, k) => {
      expect(items(k).filter((c) => !c.festival)).toHaveLength(t.items.filter((c) => c.category === "OPEN").length);
      expect(items(k).filter((c) => c.festival).map((c) => c.name)).toEqual(t.items.some((c) => c.category === "FESTIVAL") ? ["FESTIVAL"] : []);
      expect(items(k).map((c) => c.no)).toEqual(items(k).map((_, i) => i + 1));
    });
  });

  it("7. the totals on paper are the sum of the rows on paper", () => {
    const heads = [...master.matchAll(/<th[^>]*>([\s\S]*?)<\/th>/g)].map((m) => text(m[1]));
    columns(master).forEach((rows, k) => {
      const head = heads[k].match(/^TATAMI (\d+) \((\d+) partai(?: • (\d+) atlet)?(?: • (\d+) tim)?\)$/)!;
      const sum = (list: string[]) => list.reduce((n, x) => n + +x.match(/\((\d+)\)$/)![1], 0);
      expect(+head[1]).toBe(schedules[0].tatamis[k].tatamiNumber);
      expect(+head[2]).toBe(schedules[0].tatamis[k].items.reduce((n, c) => n + c.matchCount, 0));
      expect(+(head[3] ?? 0)).toBe(sum(rows.filter((x) => !x.includes("BEREGU"))));
      expect(+(head[4] ?? 0)).toBe(sum(rows.filter((x) => x.includes("BEREGU"))));
    });
  });

  it("is short: start, break, one warning, and who has no opponent", () => {
    const t = text(master);
    for (const part of ["ROSTER PERTANDINGAN", "Hari 1 Mulai 08:00 WITA", "ISHOMA • 12:00 – 13:00", "30 menit sebelum partai dimulai"]) expect(t).toContain(part);
    expect(t).toMatch(/Tidak ditandingkan: Senior Kata Perorangan Putra, .*Festival Usia Dini Kumite -45 Kg Putra/);
    // nobody entered
    expect(t).not.toMatch(/[:,] Kadet Kata Perorangan Putri/);
    for (const gone of ["Legenda", "Psrt", "Selesai Pagi", "MERGE"]) expect(t).not.toContain(gone);
    expect(t).not.toContain("DRAF");
    expect(text(perTatami)).toContain("No Est. Jam Durasi Kelas Pertandingan Psrt/Tim Prt Panggil Mulai Selesai");
    expect(text(perTatami)).toContain("FESTIVAL KATA");
  });
});

