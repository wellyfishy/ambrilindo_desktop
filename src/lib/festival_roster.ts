import { canon } from "./category_name";
import { shortName } from "./festival_mix_helper";
import type { FestivalAthlete, FestivalCategory, FestivalRosterData, FestivalRosterState, FestivalTatamiSection } from "./types";

/** Changes on the festival roster before it is saved. They change `data` in place. */

export type Corner = "aka" | "ao";
/** A place on the roster: this corner of this bout of this class. */
export interface Place {
  category: number;
  match: number;
  corner: Corner;
}

const AGES = ["pra usia dini", "usia dini", "pra pemula", "pemula"];
/** Same order as `helper_festival_category_sort_key` of the host: kata first, youngest first, putra before putri. */
function rank(name: string): [number, number, number] {
  const n = canon(name).toLowerCase();
  let age = AGES.findIndex((a) => n.includes(a));
  if (age < 0) {
    const older = [/kadet/, /junior/, /under|u-21|u21/, /senior/, /veteran/].findIndex((a) => a.test(n));
    age = older < 0 ? 9 : 4 + older;
  }
  return [n.includes("kata") ? 0 : 1, age, n.includes("putra") ? 0 : n.includes("putri") ? 1 : 2];
}
export function classBefore(a: string, b: string): boolean {
  const [x, y] = [rank(a), rank(b)];
  const i = x.findIndex((v, k) => v !== y[k]);
  return i < 0 ? a < b : x[i] < y[i];
}

const contingent = (a: FestivalAthlete | null | undefined) => {
  const u = (a?.utusan ?? "").trim().toUpperCase();
  return u === "-" ? "" : u;
};

/** Marks the bouts between two athletes of one contingent. */
export function markClashes(data: FestivalRosterData): void {
  let n = 0;
  for (const c of data.sections.flatMap((s) => s.categories)) {
    for (const m of c.matches) {
      m.is_clash = !!m.ao && contingent(m.aka) !== "" && contingent(m.aka) === contingent(m.ao);
      if (m.is_clash) n++;
    }
  }
  data.total_clashes = n;
}

/**
 * The biggest contingent of a class and how many bouts inside one contingent cannot be avoided,
 * whoever is paired with whom: that contingent has more athletes than all the others together.
 */
export function forcedClashes(c: FestivalCategory): { bouts: number; contingent: string; athletes: number } {
  const sizes = new Map<string, number>();
  for (const a of c.matches.flatMap((m) => [m.aka, m.ao])) if (contingent(a)) sizes.set(contingent(a), (sizes.get(contingent(a)) ?? 0) + 1);
  const [name, athletes] = [...sizes].sort((a, b) => b[1] - a[1])[0] ?? ["", 0];
  // With an odd number one of them has no opponent at all.
  return { bouts: Math.max(0, Math.floor((2 * athletes - c.atlet_count) / 2)), contingent: name, athletes };
}

const athleteAt = (c: FestivalCategory | undefined, p: Place) => c?.matches.find((m) => m.match_num === p.match)?.[p.corner] ?? null;

/** Two athletes of one class change places. False when that is not possible. */
export function swapAthletes(data: FestivalRosterData, a: Place, b: Place): boolean {
  const c = data.sections.flatMap((s) => s.categories).find((x) => x.id === a.category);
  const [x, y] = [athleteAt(c, a), athleteAt(c, b)];
  if (!c || a.category !== b.category || !x || !y || x.id === y.id) return false;
  c.matches.find((m) => m.match_num === a.match)![a.corner] = y;
  c.matches.find((m) => m.match_num === b.match)![b.corner] = x;
  markClashes(data);
  return true;
}

function recount(s: FestivalTatamiSection) {
  s.total_athletes = s.categories.reduce((n, c) => n + c.atlet_count, 0);
  s.total_matches = s.categories.reduce((n, c) => n + c.match_count, 0);
}

/** The class goes to another tatami: to its place in the usual order, or to the end when the order is hand-made. */
export function moveToTatami(data: FestivalRosterData, category: number, tatami: number, manual: boolean): boolean {
  const from = data.sections.find((s) => s.categories.some((c) => c.id === category));
  const to = data.sections.find((s) => s.tatami_id === tatami);
  if (!from || !to || from === to) return false;
  const [c] = from.categories.splice(from.categories.findIndex((x) => x.id === category), 1);
  c.tatami_id = tatami;
  const at = manual ? -1 : to.categories.findIndex((x) => classBefore(c.nama, x.nama));
  to.categories.splice(at < 0 ? to.categories.length : at, 0, c);
  recount(from);
  recount(to);
  return true;
}

/** One place up or down among the classes that are shown now (a filter may hide some). */
export function moveInTatami(section: FestivalTatamiSection, category: number, step: -1 | 1, shown: number[]): boolean {
  const next = shown[shown.indexOf(category) + step];
  if (!shown.includes(category) || next === undefined) return false;
  const at = section.categories.findIndex((c) => c.id === category);
  const [c] = section.categories.splice(at, 1);
  const beside = section.categories.findIndex((x) => x.id === next);
  section.categories.splice(step < 0 ? beside : beside + 1, 0, c);
  return true;
}

/**
 * What is saved: the classes of every tatami and the pairs in their order. The classes of a merge
 * stand beside it: the host skips them as long as they are merged, and after a split they are on
 * the same tatami instead of anywhere.
 */
export function rosterState(data: FestivalRosterData, manual: boolean): FestivalRosterState {
  return {
    tatami_assignments: Object.fromEntries(data.sections.map((s) => [String(s.tatami_id), s.categories.flatMap((c) => [c.id, ...c.mixed_from.map((m) => m.id).filter((id) => id !== c.id)])])),
    athlete_pairings: Object.fromEntries(
      data.sections.flatMap((s) => s.categories).map((c) => [String(c.id), c.matches.flatMap((m) => (m.ao ? [m.aka.id, m.ao.id] : [m.aka.id]))]),
    ),
    manual_order: manual,
  };
}

export interface RosterFilter {
  tatami: number | "all";
  discipline: "all" | "kata" | "kumite";
  search: string;
  /** Only the classes with one athlete. */
  alone?: boolean;
}

/** The classes to show, per tatami; a tatami without any is left out unless it was asked for. */
export function shownSections(data: FestivalRosterData, f: RosterFilter): { section: FestivalTatamiSection; categories: FestivalCategory[] }[] {
  const q = f.search.trim().toLowerCase();
  const has = (a: FestivalAthlete | null) => !!a && `${a.nama}\n${a.utusan}\n${a.perguruan}`.toLowerCase().includes(q);
  const fits = (c: FestivalCategory) =>
    (!f.alone || c.atlet_count === 1) &&
    (f.discipline === "all" || c.discipline === f.discipline) &&
    (!q || shortName(c.nama).toLowerCase().includes(q) || c.display_name.toLowerCase().includes(q) || c.mixed_from.some((m) => m.nama.toLowerCase().includes(q)) || c.matches.some((m) => has(m.aka) || has(m.ao)));
  return data.sections
    .filter((s) => f.tatami === "all" || s.tatami_id === f.tatami)
    .map((section) => ({ section, categories: section.categories.filter(fits) }))
    .filter((s) => s.categories.length > 0);
}
