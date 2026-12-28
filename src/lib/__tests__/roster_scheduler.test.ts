import { describe, expect, it } from "vitest";
import {
  buildSchedule, classTiming, compareClasses, DEFAULT_CONFIG, finishSpread, homeGenders, matchCountOf, partitionDays, REASON_ALONE, REASON_EMPTY, sanitizeClasses, validateSchedule,
  type DaySchedule, type EventScheduleConfig, type RawClassInput, type ScheduledClass,
} from "$lib/roster_scheduler";
import { classFromName } from "$lib/roster_adapter";
import { demoCategories } from "./demo_event";

const LUNCH = { label: "ISHOMA", startMin: 720, endMin: 780, overflowToleranceMin: 15 };
const MAGHRIB = { label: "JEDA MAGHRIB", startMin: 1080, endMin: 1110, overflowToleranceMin: 15, onlyIfExceedsStart: true };
const config = (days = 1, tatamiCount = 4, over: Partial<EventScheduleConfig> = {}): EventScheduleConfig => ({
  ...DEFAULT_CONFIG,
  timezoneLabel: "WITA",
  days: Array.from({ length: days }, (_, i) => ({ dayIndex: i + 1, dateIso: null, startMin: 480, targetEndMin: 1020, tatamiCount, breaks: [LUNCH, MAGHRIB] })),
  ...over,
});
const demo = () => demoCategories().map((c) => c.roster_class!);
const cls = (id: number, name: string, n: number, over: Partial<RawClassInput> = {}): RawClassInput => ({ ...classFromName(id, name, n), ...over });
const problems = (days: DaySchedule[], id: number, markup?: string) => validateSchedule(days, DEFAULT_CONFIG, markup).checks[id - 1].problems;

describe("QA invariants on the Ambrilindo demo event (4 tatamis, one day)", () => {
  const input = demo();
  const result = buildSchedule(input, config());
  const [day] = result.days;
  const rows = day.tatamis.flatMap((t) => t.items);

  it("has the size of the demo event", () => {
    expect(input.reduce((n, c) => n + c.entryCount, 0)).toBe(608);
    expect(input).toHaveLength(70);
  });

  it("1. no class with a single entry; those are listed with their reason", () => {
    expect(rows.filter((c) => c.entryCount < 2)).toEqual([]);
    expect(rows).toHaveLength(61);
    expect(result.unscheduledClasses).toHaveLength(9);
    expect(result.unscheduledClasses.filter((c) => c.category === "FESTIVAL" && c.reason === REASON_ALONE)).toHaveLength(7);
    expect(result.unscheduledClasses.filter((c) => c.reason === REASON_EMPTY).map((c) => c.name)).toEqual(["TOURNAMENT KADET - KATA PERORANGAN PUTRI"]);
  });

  it("2. no row that mixes kata and kumite: every festival class is a row of its own", () => {
    expect(problems([day], 2)).toEqual([]);
    expect(rows.filter((c) => c.category === "FESTIVAL")).toHaveLength(11);
    expect(new Set(rows.map((c) => c.id)).size).toBe(rows.length);
  });

  it("3. the tatamis finish within 30 minutes of each other (was 6 h 38)", () => {
    expect(finishSpread(day)).toBeLessThanOrEqual(30);
  });

  it("4. no class is cut by a break", () => {
    for (const c of rows) for (const b of day.breaks) expect(c.endMin <= b.startMin + b.overflowToleranceMin || c.startMin >= b.endMin).toBe(true);
  });

  it("5. phases of one age group and gender follow each other with rest", () => {
    expect(problems([day], 5)).toEqual([]);
  });

  it("6. every row is complete, numbered from 1 per tatami", () => {
    expect(problems([day], 6)).toEqual([]);
    for (const t of day.tatamis) expect(t.items.map((c) => c.sequenceNo)).toEqual(t.items.map((_, i) => i + 1));
  });

  it("7. the header totals are the sum of the rows", () => {
    for (const t of day.tatamis) {
      expect(t.totalMatches).toBe(t.items.reduce((n, c) => n + c.matchCount, 0));
      expect(t.totalEntries).toBe(t.items.filter((c) => !c.isTeam).reduce((n, c) => n + c.entryCount, 0));
      expect(t.totalTeams).toBe(t.items.filter((c) => c.isTeam).reduce((n, c) => n + c.entryCount, 0));
    }
  });

  // 8 (no rowspan) is about the sheet: roster_print.test.ts

  it("passes as a whole, and is the same whatever the order of the classes", () => {
    expect(result.qaReport.checks.filter((c) => !c.ok)).toEqual([]);
    expect(buildSchedule([...demo()].reverse(), config()).days).toEqual(result.days);
  });
});

describe("the order of the classes", () => {
  it("is the way organisers write it: young first, putra before putri, heavy to light, beregu last", () => {
    const names = ["KATA PERORANGAN PUTRA", "KATA BEREGU PUTRA", "KUMITE +84 KG PUTRA", "KUMITE -84 KG PUTRA", "KUMITE -75 KG PUTRA", "KUMITE +68 KG PUTRI", "KUMITE -68 KG PUTRI", "KUMITE BEREGU PUTRA"];
    const senior = names.map((n, i) => cls(10 + i, `SENIOR - ${n}`, 8));
    const all = [cls(1, "FESTIVAL PEMULA - KATA PUTRI", 8), cls(2, "KADET - KATA PERORANGAN PUTRI", 8), ...senior.slice(0, 2), cls(3, "KADET - KUMITE -47 KG PUTRI", 8), ...senior.slice(2)];
    expect([...all].reverse().sort(compareClasses).map((c) => c.name)).toEqual(all.map((c) => c.name));
  });

  it("holds on every tatami, however many days and tatamis", () => {
    for (const [d, k] of [[1, 4], [2, 4], [3, 2], [2, 3]])
      for (const day of buildSchedule(demo(), config(d, k)).days)
        for (const t of day.tatamis) expect([...t.items].sort(compareClasses).map((c) => c.name)).toEqual(t.items.map((c) => c.name));
  });
});

describe("the checks see a broken roster", () => {
  const fresh = () => structuredClone(buildSchedule(demo(), config()).days);
  const first = (d: DaySchedule[]): ScheduledClass => d[0].tatamis[0].items[0];

  it.each<[number, (d: DaySchedule[]) => void]>([
    [1, (d) => (first(d).entryCount = 1)],
    [2, (d) => Object.assign(first(d), { isText: true, category: "FESTIVAL", name: "FESTIVAL" })],
    [2, (d) => (first(d).name = "PEMULA KATA DAN KUMITE")],
    [3, (d) => (d[0].tatamis[1].endMin += 60)],
    [4, (d) => Object.assign(first(d), { startMin: 700, endMin: 736 })],
    [4, (d) => Object.assign(first(d), { startMin: 725, endMin: 730 })],
    [5, (d) => d[0].tatamis.forEach((t) => t.items.forEach((c) => c.category === "OPEN" && c.discipline === "KATA" && (c.startMin = 480)))],
    [6, (d) => (first(d).matchCount = 0)],
    [7, (d) => d[0].tatamis[0].totalMatches++],
  ])("invariant %i", (id, spoil) => {
    const days = fresh();
    spoil(days);
    expect(problems(days, id).length).toBeGreaterThan(0);
  });

  it("invariant 8", () => {
    expect(problems([], 8, '<td rowspan="2">')).toHaveLength(1);
    expect(problems([], 8, "<td>")).toEqual([]);
  });
});

describe("stages", () => {
  it("bouts per bracket system", () => {
    const n = (entryCount: number, bracketSystem: RawClassInput["bracketSystem"], actualMatchCount?: number) =>
      matchCountOf({ category: "OPEN", entryCount, bracketSystem, actualMatchCount }, "SINGLE_ELIM_SHARED_BRONZE");
    expect([2, 3, 10].map((x) => n(x, "FESTIVAL_PAIRING"))).toEqual([1, 2, 5]);
    expect([2, 8].map((x) => n(x, undefined))).toEqual([1, 7]);
    expect([3, 4, 8].map((x) => n(x, "SINGLE_ELIM_BRONZE_MATCH"))).toEqual([2, 4, 8]);
    expect([4, 5, 8, 9, 16].map((x) => n(x, "WKF_REPECHAGE"))).toEqual([3, 6, 9, 12, 19]);
    expect(n(8, "WKF_REPECHAGE", 11)).toBe(11);
    expect(n(1, undefined, 5)).toBe(0);
  });

  it("minutes of a class, changeover included", () => {
    const min = (name: string, n: number) => classTiming(cls(1, name, n), DEFAULT_CONFIG).durationMinutes;
    expect(min("FESTIVAL PRA USIA DINI - KATA PERORANGAN PUTRA", 10)).toBe(17);
    expect(min("JUNIOR - KUMITE -55 KG PUTRA", 36)).toBe(127);
    expect(min("SENIOR - KATA BEREGU PUTRI", 3)).toBe(15);
    expect(min("SENIOR - KUMITE BEREGU PUTRA", 4)).toBe(40);
  });

  it("single entries go out, festival too", () => {
    const { playable, unscheduled } = sanitizeClasses([cls(1, "FESTIVAL A - KATA PUTRA", 1), cls(2, "KUMITE BEREGU PUTRA", 0), cls(3, "KATA PUTRA", 2)]);
    expect(playable.map((c) => c.id)).toEqual([3]);
    expect(unscheduled.map((c) => [c.entryUnit, c.reason])).toEqual([["PSRT", REASON_ALONE], ["TIM", REASON_EMPTY]]);
  });

  it("tatamis per gender follow the load, both get at least one", () => {
    const load = (putra: number, putri: number, k: number) =>
      homeGenders([{ gender: "PUTRA", durationMinutes: putra }, { gender: "PUTRI", durationMinutes: putri }], k).map((g) => (g === "PUTRA" ? "a" : "i")).join("");
    expect(load(68, 32, 4)).toBe("aaai");
    expect(load(99, 1, 4)).toBe("aaai");
    expect(load(50, 50, 4)).toBe("aaii");
  });

  it("more days: an age group stays on one day, a pinned class goes to its day", () => {
    const input = demo().map((c) => (c.category === "FESTIVAL" ? { ...c, pinnedDayIndex: 2 } : c));
    const { days } = buildSchedule(input, config(2));
    const dayOf = (pick: (c: ScheduledClass) => boolean) => days.filter((d) => d.tatamis.some((t) => t.items.some(pick))).map((d) => d.dayIndex);
    expect(dayOf((c) => c.category === "FESTIVAL")).toEqual([2]);
    for (const age of new Set(input.map((c) => c.ageGroup))) expect(dayOf((c) => c.category === "OPEN" && c.ageGroup === age)).toHaveLength(1);
    expect(validateSchedule(days, DEFAULT_CONFIG).ok).toBe(true);
  });

  it("an age group too large for a day is split into kata and kumite, with a warning", () => {
    const big = [1, 2, 3, 4].flatMap((i) => [cls(i, `PEMULA KATA ${i} PUTRA`, 120), cls(i + 4, `PEMULA KUMITE -${30 + i} KG PUTRA`, 120)]);
    const timed = big.map((c) => ({ ...c, ...classTiming(c, DEFAULT_CONFIG) }));
    const { byDay, warnings } = partitionDays(timed, config(2, 2));
    expect(byDay.map((d) => new Set(d.map((c) => c.discipline)))).toEqual([new Set(["KATA"]), new Set(["KUMITE"])]);
    expect(warnings[0]).toContain("Pemula");
  });

  it("warns when a day runs more than an hour late, and then stops for maghrib", () => {
    const { days, warnings } = buildSchedule(demo(), config(1, 3));
    expect(warnings).toHaveLength(1);
    expect(warnings[0]).toContain("Hari 1 melebihi target 17:00");
    expect(days[0].breaks.map((b) => b.label)).toEqual(["ISHOMA", "JEDA MAGHRIB"]);
    expect(validateSchedule(days, DEFAULT_CONFIG).ok).toBe(true);
  });

  it("nothing to schedule is an empty day", () => {
    expect(buildSchedule([], config()).days[0].tatamis.map((t) => t.items)).toEqual([[], [], [], []]);
  });
});
