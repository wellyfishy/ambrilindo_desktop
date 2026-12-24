/**
 * How the roster of an event is made. Kept on this laptop, like the start time of the day: the
 * database has no place for it, and it is shared with the web app.
 */
import { AGE_GROUPS, DEFAULT_CONFIG, type BracketSystem, type DayGroupingMode, type DurationKey, type RawClassInput } from "$lib/roster_scheduler";

export interface RosterSettings {
  targetEnd: string;
  timezoneLabel: string;
  lunchStart: string;
  lunchEnd: string;
  dayGroupingMode: DayGroupingMode;
  openBracket: BracketSystem;
  changeoverMin: number;
  restMin: number;
  minutesPerMatch: Record<DurationKey, number>;
  /** Day (from 1) by "FESTIVAL", an age group, or the id of one class. The most precise one counts. */
  pins: Record<string, number>;
}

/** Indonesia has three time zones; the clock of this laptop tells which one. */
function timezoneOfLaptop(): string {
  const hours = -new Date().getTimezoneOffset() / 60;
  return hours === 7 ? "WIB" : hours === 9 ? "WIT" : "WITA";
}

export function defaultRosterSettings(): RosterSettings {
  return {
    targetEnd: "17:00",
    timezoneLabel: timezoneOfLaptop(),
    lunchStart: "12:00",
    lunchEnd: "13:00",
    dayGroupingMode: DEFAULT_CONFIG.dayGroupingMode,
    openBracket: DEFAULT_CONFIG.defaultOpenBracket,
    changeoverMin: DEFAULT_CONFIG.classChangeoverBufferMin,
    restMin: DEFAULT_CONFIG.sameCohortRestBufferMin,
    minutesPerMatch: { ...DEFAULT_CONFIG.durationPresetMinPerMatch },
    pins: {},
  };
}

const KEY = (eventId: number) => `ambrilindo_roster_${eventId}`;

/** Stored settings over the defaults; anything unreadable or out of range is the default. */
export function mergeRosterSettings(saved: unknown): RosterSettings {
  const out = defaultRosterSettings();
  if (!saved || typeof saved !== "object") return out;
  const s = saved as Partial<RosterSettings>;
  const time = (v: unknown, or: string) => (typeof v === "string" && /^\d{2}:\d{2}$/.test(v) ? v : or);
  const num = (v: unknown, or: number, min: number, max: number) => (typeof v === "number" && v >= min && v <= max ? v : or);
  out.targetEnd = time(s.targetEnd, out.targetEnd);
  out.lunchStart = time(s.lunchStart, out.lunchStart);
  out.lunchEnd = time(s.lunchEnd, out.lunchEnd);
  if (typeof s.timezoneLabel === "string") out.timezoneLabel = s.timezoneLabel.slice(0, 6);
  if (s.dayGroupingMode === "DISCIPLINE_FIRST") out.dayGroupingMode = s.dayGroupingMode;
  if (s.openBracket === "SINGLE_ELIM_BRONZE_MATCH" || s.openBracket === "WKF_REPECHAGE") out.openBracket = s.openBracket;
  out.changeoverMin = num(s.changeoverMin, out.changeoverMin, 0, 60);
  out.restMin = num(s.restMin, out.restMin, 0, 180);
  for (const key of Object.keys(out.minutesPerMatch) as DurationKey[])
    out.minutesPerMatch[key] = num(s.minutesPerMatch?.[key], out.minutesPerMatch[key], 0.5, 60);
  for (const [key, day] of Object.entries(s.pins ?? {})) if (Number.isInteger(day) && day >= 1) out.pins[key] = day;
  return out;
}

export function readRosterSettings(eventId: number): RosterSettings {
  try {
    return mergeRosterSettings(JSON.parse(localStorage.getItem(KEY(eventId)) || "null"));
  } catch {
    return defaultRosterSettings();
  }
}

export function saveRosterSettings(eventId: number, settings: RosterSettings) {
  try {
    localStorage.setItem(KEY(eventId), JSON.stringify(settings));
  } catch {
    // private mode: the settings last until the app closes
  }
}

export function pinnedDayOf(c: Pick<RawClassInput, "id" | "category" | "ageGroup">, pins: RosterSettings["pins"]): number | undefined {
  return pins[String(c.id)] ?? (c.category === "FESTIVAL" ? pins.FESTIVAL : undefined) ?? pins[c.ageGroup];
}

/** What can be pinned as a whole. */
export const PIN_GROUPS: string[] = ["FESTIVAL", ...AGE_GROUPS.slice(0, 8)];
