/**
 * Between the Jadwal data (categories, rows and cells of the database) and the roster engine.
 *
 * The database keeps only the order of the cells, no times. So the length of every class is worked
 * out here with `classTiming`, for the engine, the Jadwal grid and the print alike, and the schedule
 * that is checked and printed is always read back from the rows (`readSchedule`), also after they
 * were changed by hand. A wait for the athletes' rest is kept as a JEDA cell.
 */
import { t } from "$lib/i18n.svelte";
import {
  computeColumnTimes,
  customTextAthletes,
  customTextMatches,
  findTimeClashes,
  formatMinutesToTime,
  getAgeGroupRank,
  isFestivalText,
  isJedaText,
  isLunchText,
  labelRowWindow,
  parseTimeToMinutes,
  textCell,
  type TimeClash,
} from "$lib/auto_schedule";
import { canon } from "$lib/category_name";
import { dayName } from "$lib/timetable_helpers";
import {
  AGE_GROUPS,
  BREAK_TOLERANCE_MIN,
  buildSchedule,
  classTiming,
  clockText,
  DEFAULT_CONFIG,
  overloadWarnings,
  sanitizeClasses,
  tatamiTotals,
  type BreakWindow,
  type DaySchedule,
  type DayStart,
  type EventScheduleConfig,
  type RawClassInput,
  type ScheduledClass,
  type UnscheduledClass,
} from "$lib/roster_scheduler";
import { pinnedDayOf, type RosterSettings } from "$lib/roster_settings";
import { cellDisplayName, splitPartShare } from "$lib/timetable_split";
import type {
  BaganItem,
  EnrichedTimetableCell,
  EnrichedTimetableDay,
  EnrichedTimetableRow,
  FestivalCategory,
  FestivalRosterData,
  TatamiItem,
  TimetableCategoryOption,
  TimetableEditorData,
} from "$lib/types";

type Tatami = Pick<TatamiItem, "id" | "tatami_number">;

// ---------------------------------------------------------------------------
// Database -> engine
// ---------------------------------------------------------------------------

/** Everything the database does not have a column for is in the name of the category. */
export function classFromName(id: number, name: string, entryCount: number): RawClassInput {
  const upper = canon(name);
  const lower = upper.toLowerCase();
  const kg = upper.match(/([+-]?)\s*(\d+)\s*KG/);
  return {
    id,
    name,
    category: lower.includes("festival") ? "FESTIVAL" : "OPEN",
    discipline: lower.includes("kata") ? "KATA" : "KUMITE",
    isTeam: lower.includes("beregu"),
    ageGroup: AGE_GROUPS[getAgeGroupRank("", name)],
    gender: /putra|pria|\bpa\b/.test(lower) ? "PUTRA" : /putri|wanita|\bpi\b/.test(lower) ? "PUTRI" : null,
    weightOrder: kg ? (kg[1] === "+" ? 1000 : 0) + parseInt(kg[2], 10) : 0,
    entryCount,
  };
}

const timingConfig = (s: RosterSettings) => ({
  defaultOpenBracket: s.openBracket,
  classChangeoverBufferMin: s.changeoverMin,
  durationPresetMinPerMatch: s.minutesPerMatch,
});

/** Writes bouts and minutes of the roster settings into the categories and into every placed cell. */
export function applyTiming(days: EnrichedTimetableDay[], categories: TimetableCategoryOption[], settings: RosterSettings) {
  const config = timingConfig(settings);
  const byId = new Map<number, TimetableCategoryOption>();
  for (const c of categories) {
    c.roster_class ??= classFromName(c.id, c.nama, c.atlet_count);
    const t = classTiming(c.roster_class, config);
    c.matches = t.matchCount;
    c.est_duration_minutes = t.durationMinutes;
    byId.set(c.id, c);
  }
  for (const d of days)
    for (const r of d.rows)
      for (const cell of r.cells) {
        const c = byId.get(cell.nomor_tanding_id ?? -1);
        if (!c) continue;
        const share = splitPartShare(c.atlet_count, c.matches, c.est_duration_minutes, cell.part);
        cell.atlet_count = share.entries;
        cell.matches = share.matches;
        cell.est_duration_minutes = share.minutes;
      }
}

/**
 * Jadwal data as the roster sees it: festival classes one by one, those that were merged in the
 * festival roster as one class, bouts of brackets that are drawn, and the minutes of the settings.
 */
export function prepareTimetable(
  data: TimetableEditorData,
  bagans: BaganItem[],
  festival: FestivalRosterData | null,
  settings: RosterSettings,
): TimetableEditorData {
  const drawn = new Map<number, number>();
  for (const b of bagans) if (b.nomor_tanding_id) drawn.set(b.nomor_tanding_id, (drawn.get(b.nomor_tanding_id) ?? 0) + (b.total_matches ?? 0));

  const merged = new Map((festival?.sections ?? []).flatMap((s) => s.categories).flatMap((c) => (c.mixed_from.length > 1 ? [[c.id, c] as const] : [])));
  const inside = new Set([...merged.values()].flatMap((c) => c.mixed_from.map((m) => m.id).filter((id) => id !== c.id)));

  followMerges(data.days, merged);
  const categories = data.categories
    .filter((c) => !inside.has(c.id))
    .map((c) => {
      const mix = merged.get(c.id);
      const entries = mix ? mix.atlet_count : c.atlet_count;
      const cls = classFromName(c.id, c.nama, entries);
      // Festival without 1-on-1 pairs is played in small brackets; the backend knows their bouts.
      const bracketBouts = c.is_festival && !data.festival_session ? c.matches : 0;
      cls.actualMatchCount = drawn.get(c.id) || bracketBouts || undefined;
      const names = mix?.mixed_from.map((m) => m.nama);
      return { ...c, atlet_count: entries, roster_class: cls, merged_names: names, merged_title: mix?.display_name };
    });
  applyTiming(data.days, categories, settings);
  return { ...data, categories };
}

// ---------------------------------------------------------------------------
// Jadwal rows -> schedule
// ---------------------------------------------------------------------------

const isLunchCell = (c: EnrichedTimetableCell) => !c.nomor_tanding_id && !isFestivalText(c.custom_text) && isLunchText(c.custom_text);
const isJedaCell = (c: EnrichedTimetableCell) => !c.nomor_tanding_id && !isFestivalText(c.custom_text) && isJedaText(c.custom_text);

/** What the rows of a day come down to: every tatami with its classes, times, numbers and totals. */
export function readSchedule(
  day: Pick<EnrichedTimetableDay, "order" | "tanggal" | "rows">,
  tatamis: Tatami[],
  categories: TimetableCategoryOption[],
  startMin: number,
  targetEndMin = parseTimeToMinutes("17:00"),
): DaySchedule {
  const byId = new Map(categories.map((c) => [c.id, c]));
  const hasFestival = categories.some((c) => c.is_festival);
  const breaks: BreakWindow[] = [];
  const columns: ScheduledClass[][] = tatamis.map(() => []);
  const ownLunch: { start: number; end: number }[] = [];
  const lunchOf: (number | null)[] = tatamis.map(() => null);

  const times = tatamis.map((t) => computeColumnTimes(day.rows, t.id, startMin));
  day.rows.forEach((row, r) => {
    if (row.row_type === "label") {
      const w = labelRowWindow(row);
      breaks.push({ label: row.label_text || "ISHOMA", startMin: w.start, endMin: w.end, overflowToleranceMin: BREAK_TOLERANCE_MIN });
      return;
    }
    tatamis.forEach((it, k) => {
      const cell = row.cells.find((c) => c.tatami_id === it.id);
      const slot = times[k].slots[r];
      if (!cell || !slot || isJedaCell(cell)) return;
      if (isLunchCell(cell)) {
        ownLunch.push(slot);
        lunchOf[k] = columns[k].length;
        return;
      }
      const base = {
        startMin: slot.start,
        endMin: slot.end,
        startTime: clockText(slot.start),
        endTime: clockText(slot.end),
        durationMinutes: slot.end - slot.start,
      };
      const shared = { ...base, sequenceNo: columns[k].length + 1, blockIndex: breaks.length, isSpillover: false };
      if (cell.nomor_tanding_id) {
        const name = cell.nomor_tanding_nama || t("Nomor tanding #{id}", { id: cell.nomor_tanding_id });
        const cls = byId.get(cell.nomor_tanding_id)?.roster_class ?? classFromName(cell.nomor_tanding_id, name, cell.atlet_count);
        columns[k].push({
          ...cls,
          ...shared,
          name: cell.part ? cellDisplayName(cell) : name,
          entryCount: cell.atlet_count,
          entryUnit: cls.isTeam ? "TIM" : "PSRT",
          matchCount: cell.matches,
        });
        return;
      }
      const athletes = customTextAthletes(cell.custom_text);
      columns[k].push({
        ...classFromName(0, cell.custom_text, athletes),
        ...shared,
        category: isFestivalText(cell.custom_text) && hasFestival ? "FESTIVAL" : "OPEN",
        entryUnit: "PSRT",
        matchCount: customTextMatches(cell.custom_text),
        isText: true,
      });
    });
  });

  // Older schedules can have an ISHOMA cell per tatami instead of one row for all.
  if (ownLunch.length > 0) {
    const from = Math.min(...ownLunch.map((l) => l.start));
    columns.forEach((items, k) => {
      const at = lunchOf[k] ?? items.findIndex((c) => c.startMin >= from);
      if (at >= 0) items.slice(at).forEach((c) => c.blockIndex++);
    });
    const before = breaks.filter((b) => b.startMin < from).length;
    breaks.splice(before, 0, { label: "ISHOMA", startMin: from, endMin: Math.max(...ownLunch.map((l) => l.end)), overflowToleranceMin: BREAK_TOLERANCE_MIN });
  }

  return {
    dayIndex: day.order + 1,
    dateIso: day.tanggal,
    startMin,
    targetEndMin,
    breaks,
    tatamis: tatamis.map((t, k) => {
      const items = columns[k];
      const minutes = (g: string) => items.reduce((n, c) => n + (c.gender === g ? c.durationMinutes : 0), 0);
      const [putra, putri] = [minutes("PUTRA"), minutes("PUTRI")];
      const homeGender = putra === putri ? null : putra > putri ? "PUTRA" : "PUTRI";
      items.forEach((c) => (c.isSpillover = !!homeGender && !!c.gender && c.gender !== homeGender));
      return {
        tatamiIndex: k,
        tatamiNumber: t.tatami_number ?? k + 1,
        homeGender,
        items,
        ...tatamiTotals(items),
        endMin: items.length ? items[items.length - 1].endMin : startMin,
      };
    }),
  };
}

// ---------------------------------------------------------------------------
// Schedule -> Jadwal rows
// ---------------------------------------------------------------------------

const emptyCell = (t: Tatami): EnrichedTimetableCell => ({
  ...textCell(t.id, t.tatami_number ?? 1, ""),
  custom_text: "",
  est_duration_minutes: 0,
  progress_status: "belum_disentuh",
});

function classCell(t: Tatami, c: TimetableCategoryOption): EnrichedTimetableCell {
  return {
    ...emptyCell(t),
    nomor_tanding_id: c.id,
    nomor_tanding_nama: c.nama,
    atlet_count: c.atlet_count,
    matches: c.matches,
    discipline: c.discipline,
    est_duration_minutes: c.est_duration_minutes,
    progress_status: c.progress_status,
    progress_pct: c.progress_pct,
    remaining_matches: c.matches,
    is_festival: c.is_festival,
  };
}

/** Rows of a planned day, after the rows that stay. Every tatami is a queue of its own. */
function writeRows(
  plan: DaySchedule,
  dayId: number,
  tatamis: Tatami[],
  byId: Map<number, TimetableCategoryOption>,
  kept: EnrichedTimetableRow[],
  begin: DayStart,
): EnrichedTimetableRow[] {
  const rows = [...kept];
  const add = (part: Partial<EnrichedTimetableRow>) =>
    rows.push({ id: 0, day_id: dayId, order: rows.length, row_type: "slot", time_label: "", label_text: "", cells: [], conflicts: [], ...part });
  const clock = [...begin.clock];
  const first = Math.min(...begin.breaksTaken);
  for (let block = first; block <= plan.breaks.length; block++) {
    if (block > first) {
      const b = plan.breaks[block - 1];
      add({ row_type: "label", time_label: `${clockText(b.startMin)} - ${clockText(b.endMin)}`, label_text: b.label });
      clock.forEach((at, k) => (clock[k] = Math.max(at, b.endMin)));
    }
    const columns = plan.tatamis.map((t, k) =>
      t.items
        .filter((c) => c.blockIndex === block)
        .flatMap((c) => {
          const wait = c.startMin - clock[k];
          clock[k] = c.endMin;
          const cell = classCell(tatamis[k], byId.get(c.id)!);
          return wait > 0 ? [textCell(tatamis[k].id, tatamis[k].tatami_number ?? 1, `JEDA ${wait} MENIT`), cell] : [cell];
        }),
    );
    const height = Math.max(0, ...columns.map((c) => c.length));
    for (let r = 0; r < height; r++) add({ cells: tatamis.map((t, k) => columns[k][r] ?? emptyCell(t)) });
  }
  return rows;
}

// ---------------------------------------------------------------------------
// Susun otomatis
// ---------------------------------------------------------------------------

export interface RosterRequest {
  days: EnrichedTimetableDay[];
  /** Days to fill, as positions in `days`. */
  dayIndexes: number[];
  /** false: what is on the day stays, the rest is added after it. */
  rebuild: boolean;
  categories: TimetableCategoryOption[];
  tatamis: Tatami[];
  startMin: number;
  settings: RosterSettings;
  includeLunch: boolean;
  include: (c: TimetableCategoryOption) => boolean;
  ntAthletes: Record<number, string[]>;
}

export interface RosterResult {
  /** New rows by position in `days`. */
  rows: Map<number, EnrichedTimetableRow[]>;
  schedules: DaySchedule[];
  scheduled: number;
  unscheduled: UnscheduledClass[];
  warnings: string[];
  /** Same name in two classes at the same time; the rest rules do not look at names. */
  clashes: TimeClash[];
}

export function breaksOf(settings: RosterSettings, startMin: number, includeLunch: boolean): BreakWindow[] {
  const lunch = {
    label: "ISHOMA",
    startMin: parseTimeToMinutes(settings.lunchStart),
    endMin: parseTimeToMinutes(settings.lunchEnd),
    overflowToleranceMin: BREAK_TOLERANCE_MIN,
  };
  const maghrib = { label: "JEDA MAGHRIB", startMin: 18 * 60, endMin: 18 * 60 + 30, overflowToleranceMin: BREAK_TOLERANCE_MIN, onlyIfExceedsStart: true };
  return [...(includeLunch && lunch.endMin > lunch.startMin ? [lunch] : []), maghrib].filter((b) => b.startMin > startMin);
}

function dayStart(
  rows: EnrichedTimetableRow[],
  tatamis: Tatami[],
  byId: Map<number, TimetableCategoryOption>,
  startMin: number,
  breaks: BreakWindow[],
): DayStart {
  const times = tatamis.map((t) => computeColumnTimes(rows, t.id, startMin));
  const clock = times.map((t) => t.finish);
  const latest = Math.max(...clock);
  const stops = rows.flatMap((r) => (r.row_type === "label" ? [labelRowWindow(r).start] : r.cells.some(isLunchCell) ? [breaks[0]?.startMin ?? 0] : []));
  // A break is one row for all tatamis: it is over once a tatami is past it, or when it is there already.
  const taken = breaks.filter((b) => stops.some((s) => s >= b.startMin) || latest > b.startMin + b.overflowToleranceMin).length;
  return {
    clock,
    breaksTaken: tatamis.map(() => taken),
    placed: tatamis.flatMap((t, k) =>
      Object.entries(times[k].slots).flatMap(([r, slot]) => {
        const cls = byId.get(rows[+r].cells.find((c) => c.tatami_id === t.id)?.nomor_tanding_id ?? -1)?.roster_class;
        return cls ? [{ cls, endMin: slot.end }] : [];
      }),
    ),
  };
}

/** Per class the other classes of its athletes. */
function sharedAthletes(ntAthletes: Record<number, string[]>): Map<number, number[]> {
  const classesOf = new Map<string, number[]>();
  for (const [id, names] of Object.entries(ntAthletes)) for (const name of new Set(names)) classesOf.set(name, [...(classesOf.get(name) ?? []), +id]);
  const out = new Map<number, Set<number>>();
  for (const ids of classesOf.values()) for (const a of ids) for (const b of ids) if (a !== b) out.set(a, (out.get(a) ?? new Set()).add(b));
  return new Map([...out].map(([id, others]) => [id, [...others]]));
}

export function makeRoster(req: RosterRequest): RosterResult {
  const { days, dayIndexes, tatamis, settings, startMin } = req;
  const byId = new Map(req.categories.map((c) => [c.id, c]));
  // Classes on a day that is not made anew stay where they are.
  const fixed = new Set<number>();
  days.forEach((d, i) => {
    if (dayIndexes.includes(i) && req.rebuild) return;
    d.rows.forEach((r) => r.cells.forEach((c) => c.nomor_tanding_id && fixed.add(c.nomor_tanding_id)));
  });
  const sharing = sharedAthletes(req.ntAthletes);
  const classes = req.categories
    .filter((c) => !fixed.has(c.id) && req.include(c))
    .map((c) => ({ ...c.roster_class!, pinnedDayIndex: pinnedDayOf(c.roster_class!, settings.pins), apartFrom: sharing.get(c.id) }));

  const breaks = breaksOf(settings, startMin, req.includeLunch);
  const config: EventScheduleConfig = {
    ...DEFAULT_CONFIG,
    ...timingConfig(settings),
    timezoneLabel: settings.timezoneLabel,
    dayGroupingMode: settings.dayGroupingMode,
    sameCohortRestBufferMin: settings.restMin,
    days: dayIndexes.map((i) => ({
      dayIndex: days[i].order + 1,
      dateIso: days[i].tanggal,
      startMin,
      targetEndMin: parseTimeToMinutes(settings.targetEnd),
      tatamiCount: tatamis.length,
      breaks,
    })),
  };
  const kept = (i: number) => (req.rebuild ? [] : days[i].rows);
  const begin = dayStart(kept(dayIndexes[0]), tatamis, byId, startMin, breaks);
  const plan = buildSchedule(classes, config, begin);

  const rows = new Map<number, EnrichedTimetableRow[]>();
  dayIndexes.forEach((i, d) => {
    const from = d === 0 ? begin : { clock: tatamis.map(() => startMin), breaksTaken: tatamis.map(() => 0), placed: [] };
    rows.set(i, writeRows(plan.days[d], days[i].id, tatamis, byId, kept(i), from));
  });
  const ids = tatamis.map((t) => t.id);
  // What is on paper, not what was planned.
  const schedules = dayIndexes.map((i) =>
    readSchedule({ ...days[i], rows: rows.get(i)! }, tatamis, req.categories, startMin, parseTimeToMinutes(settings.targetEnd)),
  );
  /** Said again below, about what is really on paper. */
  const planned = new Set(overloadWarnings(plan.days));
  return {
    rows,
    schedules,
    scheduled: plan.days.reduce((n, d) => n + d.tatamis.reduce((m, t) => m + t.items.length, 0), 0),
    unscheduled: plan.unscheduledClasses,
    warnings: [...plan.warnings.filter((w) => !planned.has(w)), ...overloadWarnings(schedules)],
    clashes: dayIndexes.flatMap((i) => findTimeClashes(rows.get(i)!, ids, startMin, req.ntAthletes)),
  };
}

/** Classes that nobody can win, for the sheet; what still has to be scheduled is not among them. */
export function notPlayed(categories: TimetableCategoryOption[]): UnscheduledClass[] {
  return sanitizeClasses(categories.map((c) => c.roster_class ?? classFromName(c.id, c.nama, c.atlet_count))).unscheduled;
}

/**
 * Classes that were merged after they had been scheduled: the merge keeps the place of its first
 * class (or takes that of another one when the first has none), the other places become empty.
 */
function followMerges(days: EnrichedTimetableDay[], merged: Map<number, FestivalCategory>) {
  if (merged.size === 0) return;
  const cells = days.flatMap((d) => d.rows).flatMap((r) => r.cells);
  const placed = new Set(cells.map((c) => c.nomor_tanding_id));
  const into = new Map([...merged.values()].flatMap((c) => c.mixed_from.filter((m) => m.id !== c.id).map((m) => [m.id, c] as const)));
  for (const cell of cells) {
    const mix = into.get(cell.nomor_tanding_id ?? -1);
    if (!mix) continue;
    if (placed.has(mix.id)) Object.assign(cell, { ...textCell(cell.tatami_id, cell.tatami_number, ""), id: cell.id, row_id: cell.row_id });
    else {
      Object.assign(cell, { nomor_tanding_id: mix.id, nomor_tanding_nama: mix.nama });
      placed.add(mix.id);
    }
  }
}

/** Festival roster with every class on the tatami where Jadwal has it and in that order; null when it already is. */
export function festivalAssignments(days: EnrichedTimetableDay[], festival: FestivalRosterData): Record<string, number[]> | null {
  const place = new Map<number, { tatami: number; at: number }>();
  for (const c of days.flatMap((d) => d.rows).flatMap((r) => r.cells)) if (c.nomor_tanding_id && !place.has(c.nomor_tanding_id)) place.set(c.nomor_tanding_id, { tatami: c.tatami_id, at: place.size });
  const out: Record<string, number[]> = Object.fromEntries(festival.sections.map((s) => [String(s.tatami_id), []]));
  for (const s of festival.sections)
    for (const c of s.categories) {
      const to = place.get(c.id)?.tatami;
      out[String(to !== undefined && out[String(to)] ? to : s.tatami_id)].push(c.id);
    }
  // What is not in Jadwal yet comes after the rest, as it stood.
  const at = (id: number) => place.get(id)?.at ?? Infinity;
  for (const ids of Object.values(out)) ids.sort((a, b) => (at(a) === at(b) ? 0 : at(a) - at(b)));
  return festival.sections.some((s) => s.categories.map((c) => c.id).join() !== out[String(s.tatami_id)].join()) ? out : null;
}

/** When a class plays, as Jadwal says. */
export interface FestivalSlot {
  tatami_id: number;
  day: string;
  time: string;
}
/** Day and time of every class in Jadwal. */
export function scheduleSlots(days: EnrichedTimetableDay[], tatamis: Tatami[], startMin: number): Map<number, FestivalSlot> {
  const out = new Map<number, FestivalSlot>();
  for (const d of days)
    for (const t of tatamis) {
      const { slots } = computeColumnTimes(d.rows, t.id, startMin);
      d.rows.forEach((r, i) => {
        const id = r.cells.find((c) => c.tatami_id === t.id)?.nomor_tanding_id;
        if (id && slots[i] && !out.has(id)) out.set(id, { tatami_id: t.id, day: dayName(d.label), time: formatMinutesToTime(slots[i].start) });
      });
    }
  return out;
}
