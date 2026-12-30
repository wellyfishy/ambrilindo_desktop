import { t } from "$lib/i18n.svelte";

/**
 * Roster engine: classes and a day configuration in, a structured schedule and its QA report out.
 *
 * Pure: it knows nothing about the database, the Jadwal grid or the printed sheets. The adapter
 * (roster_adapter.ts) turns Jadwal data into its input and its output into Jadwal rows.
 *
 * Stage 0 sanitizeClasses, Stage 1 classTiming, Stage 2 partitionDays, Stage 3 phaseRank and
 * precedence, Stage 4 scheduleDay (construction, then polish), Stage 5 validateSchedule.
 */

export type Category = "FESTIVAL" | "OPEN";
export type Discipline = "KATA" | "KUMITE";
export type Gender = "PUTRA" | "PUTRI";
export type EntryUnit = "TIM" | "PSRT";
/** From young to old; the last two are not in every event. */
export const AGE_GROUPS = ["PRA_USIA_DINI", "USIA_DINI", "PRA_PEMULA", "PEMULA", "KADET", "JUNIOR", "UNDER_21", "SENIOR", "VETERAN", "LAINNYA"] as const;
export type AgeGroup = (typeof AGE_GROUPS)[number];
export const AGE_LABEL: Record<AgeGroup, string> = {
  get PRA_USIA_DINI() { return t("Pra Usia Dini"); },
  get USIA_DINI() { return t("Usia Dini"); },
  get PRA_PEMULA() { return t("Pra Pemula"); },
  get PEMULA() { return t("Pemula"); },
  get KADET() { return t("Kadet"); },
  get JUNIOR() { return t("Junior"); },
  get UNDER_21() { return t("Under 21"); },
  get SENIOR() { return t("Senior"); },
  get VETERAN() { return t("Veteran"); },
  get LAINNYA() { return t("Lainnya", { ctx: "usia" }); },
};
/** A group as the database names it ("Usia Dini", "Under-21"), in the language of the app. */
export const groupLabel = (group: string): string => AGE_LABEL[AGE_GROUPS.find((g) => g === group.toUpperCase().replace(/[\s-]+/g, "_")) ?? "LAINNYA"];

export type BracketSystem = "FESTIVAL_PAIRING" | "SINGLE_ELIM_SHARED_BRONZE" | "SINGLE_ELIM_BRONZE_MATCH" | "WKF_REPECHAGE";
export type DayGroupingMode = "AGE_COHORT" | "DISCIPLINE_FIRST";

export interface RawClassInput {
  id: number;
  name: string;
  category: Category;
  discipline: Discipline;
  isTeam: boolean;
  ageGroup: AgeGroup;
  /** null: the name does not say, or both. Such a class counts as both for the rest rules. */
  gender: Gender | null;
  /** The heavier the higher: 55 for -55 kg, 1084 for +84 kg. */
  weightOrder?: number;
  /** Athletes, or teams of a team event. */
  entryCount: number;
  /** Bouts of the bracket that was drawn. */
  actualMatchCount?: number;
  bracketSystem?: BracketSystem;
  /** 1-based. */
  pinnedDayIndex?: number;
  /** Other classes with one of the same athletes: not at the same time. */
  apartFrom?: number[];
}

export type DurationKey =
  | "FESTIVAL_KATA"
  | "FESTIVAL_KUMITE"
  | "KATA_MUDA"
  | "KATA_KADET_KE_ATAS"
  | "KATA_BEREGU"
  | "KUMITE_MUDA"
  | "KUMITE_KADET_JUNIOR"
  | "KUMITE_U21_SENIOR"
  | "KUMITE_BEREGU";

export const DURATION_PRESETS: { key: DurationKey; label: string; minutes: number }[] = [
  { key: "FESTIVAL_KATA", get label() { return t("Festival Kata"); }, minutes: 2.5 },
  { key: "FESTIVAL_KUMITE", get label() { return t("Festival Kumite"); }, minutes: 2 },
  { key: "KATA_MUDA", get label() { return t("Kata, Pra Usia Dini – Pemula"); }, minutes: 3 },
  { key: "KATA_KADET_KE_ATAS", get label() { return t("Kata, Kadet – Senior"); }, minutes: 4 },
  { key: "KATA_BEREGU", get label() { return t("Kata beregu"); }, minutes: 5.5 },
  { key: "KUMITE_MUDA", get label() { return t("Kumite, Pra Usia Dini – Pemula"); }, minutes: 3 },
  { key: "KUMITE_KADET_JUNIOR", get label() { return t("Kumite, Kadet – Junior"); }, minutes: 3.5 },
  { key: "KUMITE_U21_SENIOR", get label() { return t("Kumite, Under 21 – Senior"); }, minutes: 4.5 },
  { key: "KUMITE_BEREGU", get label() { return t("Kumite beregu"); }, minutes: 12 },
];

export interface BreakWindow {
  label: string;
  startMin: number;
  endMin: number;
  /** A class may still run this long into the break. */
  overflowToleranceMin: number;
  /** Only when the day really runs past its start (Maghrib). */
  onlyIfExceedsStart?: boolean;
}

export interface DayConfig {
  /** 1-based. */
  dayIndex: number;
  dateIso: string | null;
  startMin: number;
  targetEndMin: number;
  tatamiCount: number;
  breaks: BreakWindow[];
}

export interface EventScheduleConfig {
  timezoneLabel: string;
  dayGroupingMode: DayGroupingMode;
  defaultOpenBracket: BracketSystem;
  classChangeoverBufferMin: number;
  sameCohortRestBufferMin: number;
  maxMakespanSpreadMin: number;
  durationPresetMinPerMatch: Record<DurationKey, number>;
  days: DayConfig[];
}

/** How long a class may run into a break. The Jadwal time model uses the same number. */
export const BREAK_TOLERANCE_MIN = 15;
/** Festival kumite may follow festival kata of the same athletes sooner than the other phases. */
export const FESTIVAL_REST_MIN = 10;
/** Invariant 3: largest difference between the first and the last tatami to finish. */
export const MAX_SPREAD_MIN = 30;
const CAPACITY_FACTOR = 0.9;
const AGE_SPLIT_FACTOR = 1.3;
const OVERLOAD_MIN = 60;

export const DEFAULT_CONFIG: Omit<EventScheduleConfig, "days" | "timezoneLabel"> = {
  dayGroupingMode: "AGE_COHORT",
  defaultOpenBracket: "SINGLE_ELIM_SHARED_BRONZE",
  classChangeoverBufferMin: 4,
  sameCohortRestBufferMin: 20,
  maxMakespanSpreadMin: 20,
  durationPresetMinPerMatch: Object.fromEntries(DURATION_PRESETS.map((p) => [p.key, p.minutes])) as Record<DurationKey, number>,
};

export function clockText(min: number): string {
  const m = Math.round(min);
  return `${String(Math.floor(m / 60) % 24).padStart(2, "0")}:${String(m % 60).padStart(2, "0")}`;
}

// ---------------------------------------------------------------------------
// Stage 0: what can be played at all
// ---------------------------------------------------------------------------

export interface UnscheduledClass {
  id: number;
  name: string;
  category: Category;
  entryCount: number;
  entryUnit: EntryUnit;
  reason: string;
}

export const REASON_EMPTY = "Tidak ada pendaftar";
export const REASON_ALONE = "Hanya 1 peserta/tim (Tidak ditandingkan / Perlu merge)";

export const entryUnitOf = (c: Pick<RawClassInput, "isTeam">): EntryUnit => (c.isTeam ? "TIM" : "PSRT");

export function sanitizeClasses(classes: RawClassInput[]): { playable: RawClassInput[]; unscheduled: UnscheduledClass[] } {
  const playable: RawClassInput[] = [];
  const unscheduled: UnscheduledClass[] = [];
  for (const c of classes) {
    if (c.entryCount >= 2) playable.push(c);
    else
      unscheduled.push({
        id: c.id,
        name: c.name,
        category: c.category,
        entryCount: c.entryCount,
        entryUnit: entryUnitOf(c),
        reason: c.entryCount === 1 ? REASON_ALONE : REASON_EMPTY,
      });
  }
  return { playable, unscheduled };
}

// ---------------------------------------------------------------------------
// Stage 1: bouts and minutes
// ---------------------------------------------------------------------------

export function matchCountOf(c: Pick<RawClassInput, "category" | "entryCount" | "actualMatchCount" | "bracketSystem">, openBracket: BracketSystem): number {
  const n = c.entryCount;
  if (n < 2) return 0;
  if (c.actualMatchCount && c.actualMatchCount > 0) return c.actualMatchCount;
  switch (c.bracketSystem ?? (c.category === "FESTIVAL" ? "FESTIVAL_PAIRING" : openBracket)) {
    case "FESTIVAL_PAIRING":
      return Math.ceil(n / 2);
    case "SINGLE_ELIM_BRONZE_MATCH":
      return n >= 4 ? n : n - 1;
    case "WKF_REPECHAGE":
      return n <= 4 ? n - 1 : n - 1 + 2 * Math.max(0, Math.ceil(Math.log2(n)) - 2);
    default:
      return n - 1;
  }
}

export function durationKeyOf(c: Pick<RawClassInput, "category" | "discipline" | "isTeam" | "ageGroup">): DurationKey {
  if (c.category === "FESTIVAL") return c.discipline === "KATA" ? "FESTIVAL_KATA" : "FESTIVAL_KUMITE";
  const age = AGE_GROUPS.indexOf(c.ageGroup);
  if (c.discipline === "KATA") return c.isTeam ? "KATA_BEREGU" : age <= 3 ? "KATA_MUDA" : "KATA_KADET_KE_ATAS";
  if (c.isTeam) return "KUMITE_BEREGU";
  return age <= 3 ? "KUMITE_MUDA" : age <= 5 ? "KUMITE_KADET_JUNIOR" : "KUMITE_U21_SENIOR";
}

type TimingConfig = Pick<EventScheduleConfig, "defaultOpenBracket" | "classChangeoverBufferMin" | "durationPresetMinPerMatch">;

/** The only place where the length of a class is worked out: engine, Jadwal grid and print all use it. */
export function classTiming(c: RawClassInput, config: TimingConfig): { matchCount: number; durationMinutes: number } {
  const matchCount = matchCountOf(c, config.defaultOpenBracket);
  if (matchCount === 0) return { matchCount, durationMinutes: 0 };
  const perMatch = config.durationPresetMinPerMatch[durationKeyOf(c)];
  return { matchCount, durationMinutes: Math.ceil(matchCount * perMatch) + config.classChangeoverBufferMin };
}

// ---------------------------------------------------------------------------
// Stage 3: phases and rest
// ---------------------------------------------------------------------------

export const PHASES = ["FESTIVAL_KATA", "FESTIVAL_KUMITE", "OPEN_KATA_INDIVIDUAL", "OPEN_KATA_TEAM", "OPEN_KUMITE_INDIVIDUAL", "OPEN_KUMITE_TEAM"] as const;

/** 1 (festival kata) to 6 (open kumite team). */
export function phaseRank(c: Pick<RawClassInput, "category" | "discipline" | "isTeam">): number {
  if (c.category === "FESTIVAL") return c.discipline === "KATA" ? 1 : 2;
  return (c.discipline === "KATA" ? 3 : 5) + (c.isTeam ? 1 : 0);
}

export const ageRank = (c: Pick<RawClassInput, "ageGroup">) => AGE_GROUPS.indexOf(c.ageGroup) + 1;

/**
 * The order in which a tatami plays its classes, the way organisers write a roster: festival, kata,
 * beregu, kumite, beregu; in each the young ones first, putra before putri, and heavy to light
 * (+84, -84, -75, ...). This is a rule, not a wish: the planner only chooses the tatami.
 */
export function compareClasses(a: RawClassInput, b: RawClassInput): number {
  const gender = (c: RawClassInput) => (c.gender === "PUTRA" ? 0 : c.gender === "PUTRI" ? 1 : 2);
  return phaseRank(a) - phaseRank(b) || ageRank(a) - ageRank(b) || gender(a) - gender(b) || (b.weightOrder ?? 0) - (a.weightOrder ?? 0) || a.id - b.id;
}

type Cohort = Pick<RawClassInput, "category" | "discipline" | "isTeam" | "ageGroup" | "gender">;

/** Minutes `later` has to wait after `earlier` ends; null when they cannot share athletes that way. */
export function restBetween(earlier: Cohort, later: Cohort, restBuffer: number): number | null {
  if (earlier.ageGroup !== later.ageGroup) return null;
  if (earlier.gender && later.gender && earlier.gender !== later.gender) return null;
  const from = phaseRank(earlier);
  const to = phaseRank(later);
  if (from >= to) return null;
  return from === 1 && to === 2 ? Math.min(FESTIVAL_REST_MIN, restBuffer) : restBuffer;
}

// ---------------------------------------------------------------------------
// Output
// ---------------------------------------------------------------------------

export interface ScheduledClass extends RawClassInput {
  /** Order on this tatami, from 1, going on after a break. */
  sequenceNo: number;
  startMin: number;
  endMin: number;
  startTime: string;
  endTime: string;
  durationMinutes: number;
  entryUnit: EntryUnit;
  matchCount: number;
  /** Breaks of the day before this class: 0 in the morning, 1 after ISHOMA, ... */
  blockIndex: number;
  /** On a tatami that mainly has the other gender. */
  isSpillover: boolean;
  /** Free text of the operator or an old combined FESTIVAL session, not a class. */
  isText?: boolean;
}

export interface TatamiSchedule {
  tatamiIndex: number;
  tatamiNumber: number;
  homeGender: Gender | null;
  items: ScheduledClass[];
  totalMatches: number;
  /** Athletes; teams are counted apart. */
  totalEntries: number;
  totalTeams: number;
  endMin: number;
}

export interface DaySchedule {
  dayIndex: number;
  dateIso: string | null;
  startMin: number;
  targetEndMin: number;
  /** The breaks that were really taken, in order. */
  breaks: BreakWindow[];
  tatamis: TatamiSchedule[];
}

export interface QaCheck {
  id: number;
  name: string;
  ok: boolean;
  /** What is wrong, one line each. */
  problems: string[];
}

export interface QaReport {
  ok: boolean;
  checks: QaCheck[];
}

export interface RosterSchedule {
  days: DaySchedule[];
  unscheduledClasses: UnscheduledClass[];
  warnings: string[];
  qaReport: QaReport;
}

export function tatamiTotals(items: ScheduledClass[]): Pick<TatamiSchedule, "totalMatches" | "totalEntries" | "totalTeams"> {
  const sum = (pick: (c: ScheduledClass) => number) => items.reduce((n, c) => n + pick(c), 0);
  return {
    totalMatches: sum((c) => c.matchCount),
    totalEntries: sum((c) => (c.entryUnit === "PSRT" ? c.entryCount : 0)),
    totalTeams: sum((c) => (c.entryUnit === "TIM" ? c.entryCount : 0)),
  };
}

// ---------------------------------------------------------------------------
// Stage 2: classes over the days
// ---------------------------------------------------------------------------

type Timed = RawClassInput & { matchCount: number; durationMinutes: number };

const loadOf = (list: Timed[]) => list.reduce((n, c) => n + c.durationMinutes, 0);

export function dayCapacity(d: DayConfig): number {
  const breaks = d.breaks.reduce((n, b) => {
    if (b.onlyIfExceedsStart) return n;
    return n + Math.max(0, Math.min(b.endMin, d.targetEndMin) - Math.max(b.startMin, d.startMin));
  }, 0);
  return d.tatamiCount * Math.max(0, d.targetEndMin - d.startMin - breaks) * CAPACITY_FACTOR;
}

export function partitionDays(classes: Timed[], config: EventScheduleConfig): { byDay: Timed[][]; warnings: string[] } {
  const { days } = config;
  const byDay: Timed[][] = days.map(() => []);
  const warnings: string[] = [];
  if (days.length <= 1) return { byDay: days.length ? [[...classes]] : [], warnings };

  const free: Timed[] = [];
  for (const c of classes) {
    const at = days.findIndex((d) => d.dayIndex === c.pinnedDayIndex);
    if (at >= 0) byDay[at].push(c);
    else free.push(c);
  }

  // Groups that stay together, in the order in which they are played.
  let units: { name: string; list: Timed[] }[];
  if (config.dayGroupingMode === "DISCIPLINE_FIRST") {
    units = [
      { name: t("Festival"), list: free.filter((c) => c.category === "FESTIVAL") },
      { name: t("Kata"), list: free.filter((c) => c.category === "OPEN" && c.discipline === "KATA") },
      { name: t("Kumite"), list: free.filter((c) => c.category === "OPEN" && c.discipline === "KUMITE") },
    ];
  } else {
    const capacity = Math.max(...days.map(dayCapacity));
    units = AGE_GROUPS.flatMap((age) => {
      const list = free.filter((c) => c.ageGroup === age);
      if (loadOf(list) <= capacity * AGE_SPLIT_FACTOR) return [{ name: AGE_LABEL[age], list }];
      return [
        { name: `${AGE_LABEL[age]} Kata`, list: list.filter((c) => c.discipline === "KATA") },
        { name: `${AGE_LABEL[age]} Kumite`, list: list.filter((c) => c.discipline === "KUMITE") },
      ];
    });
  }
  units = units.filter((u) => u.list.length > 0);

  // Cut the row of groups so that the busiest day is as light as possible.
  const pinned = byDay.map(loadOf);
  const loads = units.map((u) => loadOf(u.list));
  let best: { cuts: number[]; peak: number; squares: number } | null = null;
  const go = (day: number, from: number, cuts: number[], peak: number, squares: number) => {
    if (best && peak > best.peak) return;
    const last = day === days.length - 1;
    let load = pinned[day];
    for (let to = from; to <= units.length; to++) {
      if (to > from) load += loads[to - 1];
      if (last && to < units.length) continue;
      const per = load / Math.max(1, days[day].tatamiCount);
      const nextPeak = Math.max(peak, per);
      const nextSquares = squares + per * per;
      if (last) {
        if (!best || nextPeak < best.peak || (nextPeak === best.peak && nextSquares < best.squares))
          best = { cuts: [...cuts, to], peak: nextPeak, squares: nextSquares };
      } else go(day + 1, to, [...cuts, to], nextPeak, nextSquares);
    }
  };
  go(0, 0, [], 0, 0);
  let from = 0;
  const dayOf = new Map<string, number>();
  best!.cuts.forEach((to, d) => {
    units.slice(from, to).forEach((u) => {
      byDay[d].push(...u.list);
      dayOf.set(u.name, d);
    });
    from = to;
  });
  for (const age of AGE_GROUPS) {
    const kata = dayOf.get(`${AGE_LABEL[age]} Kata`);
    const kumite = dayOf.get(`${AGE_LABEL[age]} Kumite`);
    if (kata !== undefined && kumite !== undefined && kata !== kumite)
      warnings.push(t("{group} terlalu banyak untuk 1 hari: kata di Hari {kata}, kumite di Hari {kumite}.", { group: AGE_LABEL[age], kata: days[kata].dayIndex, kumite: days[kumite].dayIndex }));
  }
  return { byDay, warnings };
}

// ---------------------------------------------------------------------------
// Stage 4: one day
// ---------------------------------------------------------------------------

/** What is on the tatamis already when classes are added to a day. */
export interface DayStart {
  clock: number[];
  /** Per tatami, how many of the day's breaks are over. */
  breaksTaken: number[];
  placed: { cls: Cohort; endMin: number }[];
}

interface Play {
  start: number[];
  end: number[];
  block: number[];
  ends: number[];
  idle: number;
  /** Minutes between the last class of a block and its break, summed over the tatamis. */
  beforeBreak: number;
}

/** Share of the tatamis of each gender by its minutes: putra on the first ones, putri on the last. */
export function homeGenders(classes: Pick<Timed, "gender" | "durationMinutes">[], tatamiCount: number): (Gender | null)[] {
  const load = (g: Gender) => classes.reduce((n, c) => n + (c.gender === g ? c.durationMinutes : 0), 0);
  const putra = load("PUTRA");
  const putri = load("PUTRI");
  if (putra === 0 && putri === 0) return Array(tatamiCount).fill(null);
  if (putra === 0 || putri === 0) return Array(tatamiCount).fill(putra > 0 ? "PUTRA" : "PUTRI");
  if (tatamiCount < 2) return Array(tatamiCount).fill(null);
  const n = Math.max(1, Math.min(tatamiCount - 1, Math.round((tatamiCount * putra) / (putra + putri))));
  return Array.from({ length: tatamiCount }, (_, t) => (t < n ? "PUTRA" : "PUTRI"));
}

const POLISH_ROUNDS = 50;
const SHAKES = 6;
/** While the tatamis finish too far apart. */
const MAX_SHAKES = 40;
/**
 * Points per minute that a tatami would stand idle. The first is the one of the specification; it is
 * so low that a tatami rather waits for the next kata than starts kumite, which made the demo event
 * finish two hours later. Every value gives a plan and the best one after polishing is used.
 */
const WAIT_WEIGHTS = [40, 150, 500];
/** Points per idle minute while polishing: a low one finds an even finish, a high one short waits. */
const IDLE_WEIGHTS = [2, 1, 2];
/** Points per run of one age group and gender on a tatami: its weights rather follow each other. */
const GROUP_WEIGHT = 8;

function planDay(classes: Timed[], day: DayConfig, config: EventScheduleConfig, begin?: DayStart) {
  const K = day.tatamiCount;
  const N = classes.length;
  const clock0 = begin?.clock ?? Array(K).fill(day.startMin);
  const breaks0 = begin?.breaksTaken ?? Array(K).fill(0);
  const home = homeGenders(classes, K);
  const phase = classes.map(phaseRank);
  const age = classes.map(ageRank);
  const weight = classes.map((c) => c.weightOrder ?? 0);
  const dur = classes.map((c) => c.durationMinutes);

  // Stage 3: who has to be finished first
  const before: { j: number; gap: number }[][] = classes.map((c) =>
    classes.flatMap((p, j) => {
      const gap = restBetween(p, c, config.sameCohortRestBufferMin);
      return gap === null ? [] : [{ j, gap }];
    }),
  );
  const notBefore = classes.map((c) =>
    (begin?.placed ?? []).reduce((at, p) => {
      const gap = restBetween(p.cls, c, config.sameCohortRestBufferMin);
      return gap === null ? at : Math.max(at, p.endMin + gap);
    }, 0),
  );

  // Athletes who also entered another age group: the order is free, only not at the same time.
  const indexOf = new Map(classes.map((c, i) => [c.id, i]));
  const apart = classes.flatMap((c, i) => (c.apartFrom ?? []).flatMap((id) => (indexOf.get(id)! > i ? [[i, indexOf.get(id)!]] : [])));
  const together = (p: Play) => apart.reduce((n, [i, j]) => n + Math.max(0, Math.min(p.end[i], p.end[j]) - Math.max(p.start[i], p.start[j])), 0);

  const fits = (start: number, minutes: number, b: BreakWindow) => start < b.startMin && start + minutes <= b.startMin + b.overflowToleranceMin;

  const place = classes.map((c) => classes.reduce((n, other) => n + (compareClasses(other, c) < 0 ? 1 : 0), 0));
  const inOrder = (seq: number[]) => [...seq].sort((a, b) => place[a] - place[b]);

  /** Times of fixed sequences; null when they wait for each other. */
  const play = (seqs: number[][]): Play | null => {
    const start = Array<number>(N).fill(-1);
    const end = Array<number>(N).fill(-1);
    const block = Array<number>(N).fill(0);
    const clock = [...clock0];
    const taken = [...breaks0];
    const at = Array<number>(K).fill(0);
    let left = N;
    let idle = 0;
    let beforeBreak = 0;
    for (let moved = true; moved && left > 0;) {
      moved = false;
      for (let t = 0; t < K; t++) {
        while (at[t] < seqs[t].length) {
          const i = seqs[t][at[t]];
          let from = notBefore[i];
          let ready = true;
          for (const p of before[i]) {
            if (end[p.j] < 0) {
              ready = false;
              break;
            }
            if (end[p.j] + p.gap > from) from = end[p.j] + p.gap;
          }
          if (!ready) break;
          let s = Math.max(clock[t], from);
          while (taken[t] < day.breaks.length && !fits(s, dur[i], day.breaks[taken[t]])) {
            const b = day.breaks[taken[t]++];
            beforeBreak += Math.max(0, b.startMin - clock[t]);
            clock[t] = Math.max(clock[t], b.endMin);
            s = Math.max(clock[t], from);
          }
          idle += s - clock[t];
          start[i] = s;
          end[i] = clock[t] = s + dur[i];
          block[i] = taken[t];
          at[t]++;
          left--;
          moved = true;
        }
      }
    }
    if (left > 0) return null;
    const ends = seqs.map((seq, t) => (seq.length ? end[seq[seq.length - 1]] : clock0[t]));
    return { start, end, block, ends, idle, beforeBreak };
  };

  // 4.2 Construction
  const construct = (waitWeight: number): number[][] => {
    const seqs: number[][] = Array.from({ length: K }, () => []);
    const clock = [...clock0];
    const taken = [...breaks0];
    const lastAge = Array<number>(K).fill(0);
    const end = Array<number>(N).fill(-1);
    const todo = new Set(classes.map((_, i) => i));
    const homes = (g: Gender | null) => Math.max(1, home.filter((h) => h === g).length);
    while (todo.size > 0) {
      const eligible = [...todo].filter((i) => before[i].every((p) => !todo.has(p.j)));
      const earliest = new Map(eligible.map((i) => [i, before[i].reduce((at, p) => Math.max(at, end[p.j] + p.gap), notBefore[i])]));
      for (let t = 0; t < K; t++)
        while (taken[t] < day.breaks.length && clock[t] >= day.breaks[taken[t]].startMin) clock[t] = Math.max(clock[t], day.breaks[taken[t]++].endMin);
      let t = 0;
      let soonest = Infinity;
      for (let k = 0; k < K; k++) {
        const at = Math.min(...eligible.map((i) => Math.max(clock[k], earliest.get(i)!)));
        if (at < soonest || (at === soonest && clock[k] < clock[t])) {
          soonest = at;
          t = k;
        }
      }
      const next = day.breaks[taken[t]];
      const candidates = next ? eligible.filter((i) => fits(Math.max(clock[t], earliest.get(i)!), dur[i], next)) : eligible;
      if (candidates.length === 0) {
        clock[t] = Math.max(clock[t], next.endMin);
        taken[t]++;
        continue;
      }
      const other: Gender = home[t] === "PUTRA" ? "PUTRI" : "PUTRA";
      const remaining = (g: Gender) => [...todo].reduce((n, i) => n + (classes[i].gender === g ? dur[i] : 0), 0);
      const same = home[t] ? remaining(home[t]!) : 0;
      const spill = same === 0 || remaining(other) / homes(other) - same / homes(home[t]) > 30;
      const affinity = (g: Gender | null) => (!g || !home[t] ? 0 : g === home[t] ? 300 : spill ? 50 : -300);
      const score = (i: number) =>
        -phase[i] * 10000 -
        age[i] * 500 -
        Math.max(0, earliest.get(i)! - clock[t]) * waitWeight +
        affinity(classes[i].gender) +
        (age[i] === lastAge[t] ? 120 : 0) +
        dur[i] * 2 +
        weight[i] * 0.01;
      const best = candidates.reduce((a, b) => (score(b) > score(a) ? b : a));
      clock[t] = end[best] = Math.max(clock[t], earliest.get(best)!) + dur[best];
      lastAge[t] = age[best];
      seqs[t].push(best);
      todo.delete(best);
    }
    return seqs.map(inOrder);
  };

  // 4.3 Polish: only which tatami plays what. Sorted sequences never wait for each other in a circle.
  const cost = (seqs: number[][], p: Play, idleWeight = 2) => {
    const last = Math.max(...p.ends);
    const spread = last - Math.min(...p.ends);
    let away = 0;
    let groups = 0;
    seqs.forEach((seq, t) =>
      seq.forEach((i, k) => {
        if (home[t] && classes[i].gender && classes[i].gender !== home[t]) away += dur[i];
        const p = seq[k - 1];
        if (k === 0 || phase[p] !== phase[i] || age[p] !== age[i] || classes[p].gender !== classes[i].gender) groups++;
      }),
    );
    return 100 * together(p) + 50 * Math.max(0, spread - config.maxMakespanSpreadMin) + 4 * last + idleWeight * (p.idle + p.beforeBreak) + 0.15 * away + GROUP_WEIGHT * groups;
  };
  const polish = (from: number[][], idleWeight: number) => {
    let seqs = from;
    let now = play(seqs)!;
    let value = cost(seqs, now, idleWeight);
    for (let round = 0; round < POLISH_ROUNDS; round++) {
      let best: { seqs: number[][]; play: Play; value: number } | null = null;
      const consider = (next: number[][]) => {
        const p = play(next);
        if (!p) return;
        const v = cost(next, p, idleWeight);
        if (v < (best?.value ?? value) - 1e-6) best = { seqs: next, play: p, value: v };
      };
      for (let a = 0; a < K; a++)
        for (let k = 0; k < seqs[a].length; k++) {
          const i = seqs[a][k];
          const without = [...seqs[a].slice(0, k), ...seqs[a].slice(k + 1)];
          for (let b = 0; b < K; b++) {
            if (b === a) continue;
            // to another tatami
            const next = [...seqs];
            next[a] = without;
            next[b] = inOrder([...seqs[b], i]);
            consider(next);
            // or change places with a class there
            if (b > a)
              for (let j = 0; j < seqs[b].length; j++) {
                const next = [...seqs];
                next[a] = inOrder([...without, seqs[b][j]]);
                next[b] = inOrder(seqs[b].with(j, i));
                consider(next);
              }
          }
        }
      if (!best) break;
      ({ seqs, play: now, value } = best as { seqs: number[][]; play: Play; value: number });
    }
    return { seqs, now, value: cost(seqs, now) };
  };
  const plans = WAIT_WEIGHTS.map((w, i) => polish(construct(w), IDLE_WEIGHTS[i]));
  let best = plans.reduce((a, b) => (b.value < a.value ? b : a));
  // One change at a time can get stuck: shake a few classes loose and polish again. Always the same shakes.
  let seed = 7;
  const random = (n: number) => (seed = (seed * 48271) % 2147483647) % n;
  const uneven = () => Math.max(...best.now.ends) - Math.min(...best.now.ends) > MAX_SPREAD_MIN;
  for (let shake = 0; shake < (uneven() ? MAX_SHAKES : SHAKES) && K > 1 && N > K; shake++) {
    let seqs = best.seqs;
    for (let n = 0; n < 2 + (shake % 5); n++) {
      const i = random(N);
      const to = random(K);
      seqs = seqs.map((seq, t) => (t === to ? inOrder([...seq.filter((x) => x !== i), i]) : seq.filter((x) => x !== i)));
    }
    const next = polish(seqs, 2);
    if (next.value < best.value - 1e-6) best = next;
  }
  const { seqs, now } = best;
  return { seqs, play: now, home };
}

function scheduleDay(classes: Timed[], day: DayConfig, config: EventScheduleConfig, begin?: DayStart): DaySchedule {
  const { seqs, play, home } = planDay(classes, day, config, begin);
  const used = Math.max(0, ...play.block);
  return {
    dayIndex: day.dayIndex,
    dateIso: day.dateIso,
    startMin: day.startMin,
    targetEndMin: day.targetEndMin,
    breaks: day.breaks.slice(0, used),
    tatamis: seqs.map((seq, t) => {
      const items = seq.map((i, k): ScheduledClass => {
        const c = classes[i];
        return {
          ...c,
          sequenceNo: k + 1,
          startMin: play.start[i],
          endMin: play.end[i],
          startTime: clockText(play.start[i]),
          endTime: clockText(play.end[i]),
          entryUnit: entryUnitOf(c),
          blockIndex: play.block[i],
          isSpillover: !!home[t] && !!c.gender && c.gender !== home[t],
        };
      });
      return { tatamiIndex: t, tatamiNumber: t + 1, homeGender: home[t], items, ...tatamiTotals(items), endMin: play.ends[t] };
    }),
  };
}

// ---------------------------------------------------------------------------
// The whole pipeline
// ---------------------------------------------------------------------------

export function overloadWarnings(days: DaySchedule[]): string[] {
  const end = (d: DaySchedule) => Math.max(...d.tatamis.map((t) => t.endMin));
  return days.flatMap((d) => {
    if (d.tatamis.every((t) => t.items.length === 0) || end(d) <= d.targetEndMin + OVERLOAD_MIN) return [];
    const roomy = days.find((o) => o !== d && end(o) < o.targetEndMin - OVERLOAD_MIN);
    const oldest = AGE_GROUPS.filter((a) => d.tatamis.some((t) => t.items.some((c) => c.ageGroup === a))).pop();
    const advice = roomy && oldest ? t("memindahkan {group} ke Hari {day}", { group: AGE_LABEL[oldest], day: roomy.dayIndex }) : t("menambah tatami atau menambah hari");
    return [t("Hari {day} melebihi target {target} (perkiraan selesai {end}). Saran: {advice}.", { day: d.dayIndex, target: clockText(d.targetEndMin), end: clockText(end(d)), advice })];
  });
}

export function buildSchedule(input: RawClassInput[], config: EventScheduleConfig, begin?: DayStart): RosterSchedule {
  const { playable, unscheduled } = sanitizeClasses(input);
  // The result must not depend on the order in which the classes come in.
  const timed: Timed[] = playable.map((c) => ({ ...c, ...classTiming(c, config) })).sort((a, b) => a.id - b.id);
  const { byDay, warnings } = partitionDays(timed, config);
  const days = config.days.map((d, i) => scheduleDay(byDay[i], d, config, i === 0 ? begin : undefined));
  return {
    days,
    unscheduledClasses: unscheduled,
    warnings: [...warnings, ...overloadWarnings(days)],
    qaReport: validateSchedule(days, config),
  };
}

// ---------------------------------------------------------------------------
// Stage 5: QA
// ---------------------------------------------------------------------------

export const qaNames = () => [
  t("Tidak ada nomor tanding dengan 1 peserta"),
  t("Tidak ada baris yang mencampur kata dan kumite"),
  t("Selisih jam selesai antar tatami paling lama {n} menit", { n: MAX_SPREAD_MIN }),
  t("Tidak ada nomor tanding yang terpotong istirahat"),
  t("Urutan nomor tanding dan istirahat atlet terpenuhi"),
  t("Setiap baris punya nomor, jam, peserta, dan partai"),
  t("Jumlah di kepala tabel sama dengan isi barisnya"),
  t("Susunan tabel di lembar cetak benar"),
];

export function finishSpread(day: DaySchedule): number {
  const ends = day.tatamis.map((t) => t.endMin);
  return ends.length ? Math.max(...ends) - Math.min(...ends) : 0;
}

/** The eight invariants. The last one is about the sheet itself: `markup` is its HTML. */
export function validateSchedule(days: DaySchedule[], config: Pick<EventScheduleConfig, "sameCohortRestBufferMin">, markup?: string): QaReport {
  const names = qaNames();
  const problems: string[][] = names.map(() => []);
  for (const day of days) {
    const all = day.tatamis.flatMap((it) => it.items.map((c) => ({ c, where: t("Hari {day}, Tatami {tatami} #{no} {name}", { day: day.dayIndex, tatami: it.tatamiNumber, no: c.sequenceNo, name: c.name }) })));
    for (const { c, where } of all) {
      if (!c.isText && c.entryCount < 2) problems[0].push(`${where} (${c.entryCount})`);
      const upper = c.name.toUpperCase();
      if ((c.isText && c.category === "FESTIVAL") || (upper.includes("KATA") && upper.includes("KUMITE"))) problems[1].push(where);
      for (const b of day.breaks)
        if (c.startMin < b.endMin && c.endMin > b.startMin && (c.startMin >= b.startMin || c.endMin > b.startMin + b.overflowToleranceMin))
          problems[3].push(`${where} (${c.startTime}–${c.endTime}) kena ${b.label}`);
      if (!c.isText && !(c.sequenceNo > 0 && c.startTime && c.endTime && c.entryCount > 0 && c.entryUnit && c.matchCount > 0)) problems[5].push(where);
    }

    const classes = all.filter((x) => !x.c.isText);
    const spread = finishSpread(day);
    const total = classes.reduce((n, x) => n + x.c.durationMinutes, 0);
    const longest = Math.max(0, ...classes.map((x) => x.c.durationMinutes));
    const excused = classes.length < day.tatamis.length || longest > 2 * (total - longest);
    if (spread > MAX_SPREAD_MIN && !excused)
      problems[2].push(t("Hari {day}: {spread} menit ({ends})", { day: day.dayIndex, spread, ends: day.tatamis.map((t) => `T${t.tatamiNumber} ${clockText(t.endMin)}`).join(", ") }));

    for (const early of classes)
      for (const late of classes) {
        const gap = restBetween(early.c, late.c, config.sameCohortRestBufferMin);
        if (gap !== null && late.c.startMin < early.c.endMin + gap)
          problems[4].push(t("{where} mulai {startTime}, seharusnya {gap} menit setelah {name} ({endTime})", { where: late.where, startTime: late.c.startTime, gap, name: early.c.name, endTime: early.c.endTime }));
      }

    for (const it of day.tatamis) {
      const sum = tatamiTotals(it.items);
      if (sum.totalMatches !== it.totalMatches || sum.totalEntries !== it.totalEntries || sum.totalTeams !== it.totalTeams)
        problems[6].push(t("Hari {day}, Tatami {tatami}", { day: day.dayIndex, tatami: it.tatamiNumber }));
    }
  }
  if (markup !== undefined && /\browspan\s*=/i.test(markup)) problems[7].push(t("Ada sel tabel yang tergabung"));
  const checks = names.map((name, i) => ({ id: i + 1, name, ok: problems[i].length === 0, problems: problems[i] }));
  return { ok: checks.every((c) => c.ok), checks };
}
