import { describe, expect, it } from "vitest";
import { computeColumnTimes, findTimeClashes, rowConflicts, textCell } from "$lib/auto_schedule";
import { applyTiming, makeRoster } from "$lib/roster_adapter";
import { DEFAULT_CONFIG, validateSchedule } from "$lib/roster_scheduler";
import { defaultRosterSettings } from "$lib/roster_settings";
import { computeDayConflicts } from "$lib/timetable_helpers";
import type { EnrichedTimetableCell, EnrichedTimetableRow } from "$lib/types";
import { demoCategories, demoTatamis } from "./demo_event";

const cat = (tid: number, id: number, minutes: number): EnrichedTimetableCell => ({ ...textCell(tid, tid, ""), nomor_tanding_id: id, nomor_tanding_nama: `K${id}`, atlet_count: 8, est_duration_minutes: minutes });
const row = (...cells: EnrichedTimetableCell[]): EnrichedTimetableRow => ({ id: 0, day_id: 1, order: 0, row_type: "slot", time_label: "", label_text: "", cells, conflicts: [] });
const ishoma: EnrichedTimetableRow = { ...row(), row_type: "label", label_text: "ISHOMA", time_label: "12:00 - 13:00" };
const same = { 1: ["A"], 2: ["A"] };

describe("times of the rows", () => {
  it("a tatami up to 15 minutes late still starts when the break ends; later than that it gets its full break", () => {
    const resume = (end: number) => computeColumnTimes([row(cat(1, 1, end - 480)), ishoma, row(cat(1, 2, 10))], 1, 480).slots[2].start;
    expect([700, 735, 750].map(resume)).toEqual([780, 780, 810]);
  });

  it("JEDA moves what follows", () => {
    const rows = [row(cat(1, 1, 30)), row(textCell(1, 1, "JEDA 10 MENIT")), row(cat(1, 2, 20))];
    expect(computeColumnTimes(rows, 1, 480).slots[2]).toMatchObject({ start: 520, end: 540 });
  });
});

describe("athletes that are needed twice", () => {
  it("side by side in one row is only a clash when the times overlap", () => {
    // tatami 2 is an hour behind: the second row holds both, but not at the same time
    const apart = [row(cat(1, 5, 10), cat(2, 6, 90)), row(cat(1, 1, 20), cat(2, 2, 20))];
    expect(rowConflicts(apart[1].cells, same)).toHaveLength(1);
    expect(findTimeClashes(apart, [1, 2], 480, same)).toHaveLength(0);
    expect(computeDayConflicts(apart, [1, 2], 480, same)).toHaveLength(0);

    const together = [row(cat(1, 1, 20), cat(2, 2, 20))];
    expect(findTimeClashes(together, [1, 2], 480, same)).toHaveLength(1);
    expect(computeDayConflicts(together, [1, 2], 480, same)).toHaveLength(1);
  });

  it("Susun otomatis keeps them apart: kata, kumite and team of one age group, and two age groups", () => {
    const categories = demoCategories();
    applyTiming([], categories, defaultRosterSettings());
    const of = (test: RegExp) => categories.filter((c) => test.test(c.nama) && c.atlet_count > 1);
    const people: Record<number, string[]> = {};
    const enter = (name: string, classes: typeof categories) => classes.forEach((c) => (people[c.id] = [...(people[c.id] ?? []), name]));
    for (const group of ["PEMULA", "JUNIOR", "KADET", "SENIOR"])
      for (const gender of ["PUTRA", "PUTRI"]) {
        const mine = of(new RegExp(`^TOURNAMENT ${group} - .*${gender}$`));
        enter(`${group} ${gender}`, [...mine.filter((c) => /KATA/.test(c.nama)), ...mine.filter((c) => /KUMITE BEREGU/.test(c.nama)), ...mine.filter((c) => /KUMITE -/.test(c.nama)).slice(0, 1)]);
      }
    // young athletes who also start with the seniors
    for (const gender of ["PUTRA", "PUTRI"])
      for (const what of ["KATA PERORANGAN", "KATA BEREGU", "KUMITE -"]) enter(`U21+SENIOR ${what} ${gender}`, of(new RegExp(`^TOURNAMENT (UNDER 21|SENIOR|JUNIOR) - ${what}.*${gender}$`)).filter((c, i, all) => all.findIndex((o) => o.nama.split(" - ")[0] === c.nama.split(" - ")[0]) === i));
    expect(Object.keys(people).length).toBeGreaterThan(25);
    const roster = makeRoster({
      days: [{ id: 1, event_id: 1, order: 0, tanggal: null, label: "Day 1", rows: [] }], dayIndexes: [0], rebuild: true, categories, tatamis: demoTatamis, startMin: 480,
      settings: defaultRosterSettings(), includeLunch: true, include: () => true, ntAthletes: people,
    });
    expect(roster.clashes).toEqual([]);
    expect(validateSchedule(roster.schedules, DEFAULT_CONFIG).checks.filter((c) => !c.ok)).toEqual([]);
  });
});
