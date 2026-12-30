import { areEnglish, canon, writtenAge } from "$lib/category_name";
import { t } from "$lib/i18n.svelte";

/**
 * Merging small festival classes, so that everybody has an opponent.
 *
 * What the app suggests by itself keeps kata with kata, kumite with kumite, putra with putra, putri
 * with putri, at most one age group apart and at most 10 kg apart. Somebody who chooses by hand may
 * merge anything; `mixNotes` then says what differs.
 */

export interface ParsedFestivalCategory {
  discipline: "kata" | "kumite" | "unknown";
  gender: "putra" | "putri" | "unknown";
  ageGroup: string | null;
  /** 1 (youngest) to 7; 0 = not in the name. */
  ageTier: number;
  weightSign: "+" | "-" | null;
  weightVal: number | null;
}

/** As stored: the classes play together under `bagan_name`, in the place of the primary one. */
export interface FestivalMixGroupData {
  primary_category_id: number;
  secondary_category_ids: number[];
  bagan_name: string;
}

export interface MixClass {
  id: number;
  nama: string;
  athletes: number;
  /** Bouts have been fought already: its merge can not change any more. */
  played?: boolean;
}

/** What can be chosen when merging: a class on its own, or classes that are merged already. */
export interface MixUnit {
  /** Id of the class, or of the primary class of the merge. */
  id: number;
  nama: string;
  classes: MixClass[];
  athletes: number;
  merged: boolean;
  played: boolean;
}

export const AGE_TIER_DEFINITIONS: { name: string; tier: number; label: string }[] = [
  { name: "PRA USIA DINI", tier: 1, label: "Pra Usia Dini" },
  { name: "PRA-USIA DINI", tier: 1, label: "Pra Usia Dini" },
  { name: "USIA DINI", tier: 2, label: "Usia Dini" },
  { name: "PRA PEMULA", tier: 3, label: "Pra Pemula" },
  { name: "PRA-PEMULA", tier: 3, label: "Pra Pemula" },
  { name: "PEMULA", tier: 4, label: "Pemula" },
  { name: "KADET", tier: 5, label: "Kadet" },
  { name: "JUNIOR", tier: 6, label: "Junior" },
  { name: "UNDER 21", tier: 7, label: "Under 21" },
  { name: "UNDER-21", tier: 7, label: "Under 21" },
  { name: "U-21", tier: 7, label: "Under 21" },
  { name: "U21", tier: 7, label: "Under 21" },
  { name: "SENIOR", tier: 7, label: "Senior" },
];

/**
 * Parses raw category name into structured karate competition attributes.
 */
export function parseFestivalCategory(name: string): ParsedFestivalCategory {
  const u = canon(name);

  // 1. Discipline
  const discipline: "kata" | "kumite" | "unknown" = u.includes("KUMITE")
    ? "kumite"
    : u.includes("KATA")
    ? "kata"
    : "unknown";

  // 2. Gender (PUTRA/PUTRI and the words PA/PI; `canon` knows the English ones)
  const gender: "putri" | "putra" | "unknown" =
    /\bPUTRI\b|\bPI\b/.test(u)
      ? "putri"
      : /\bPUTRA\b|\bPA\b/.test(u)
      ? "putra"
      : "unknown";

  // 3. Age Tier (more-specific hyphenated/prefixed definitions checked first)
  let ageGroup: string | null = null;
  let ageTier = 0;
  for (const def of AGE_TIER_DEFINITIONS) {
    if (u.includes(def.name)) {
      ageGroup = def.label;
      ageTier = def.tier;
      break;
    }
  }

  // 4. Weight (for Kumite): strip age tokens like "UNDER-21" / "U-21" before matching weight so "-21" is never parsed as -21 KG!
  const cleanedForWeight = u.replace(/\bUNDER[-\s]?21\b|\bU[-\s]?21\b/g, " ");
  const weightMatch =
    cleanedForWeight.match(/([+-])\s*(\d+)\s*KG\b/) ||
    cleanedForWeight.match(/(?:^|\s)([+-])\s*(\d+)(?:\s|$)/);
  const weightSign = weightMatch ? (weightMatch[1] as "+" | "-") : null;
  const weightVal = weightMatch ? parseInt(weightMatch[2], 10) : null;

  return {
    discipline,
    gender,
    ageGroup,
    ageTier,
    weightSign,
    weightVal,
  };
}

/**
 * Helper to join list of strings into natural Indonesian format:
 * ["A"] => "A"
 * ["A", "B"] => "A & B"
 * ["A", "B", "C"] => "A, B & C"
 */
function formatListWithAnd(items: string[]): string {
  if (!items || items.length === 0) return "";
  if (items.length === 1) return items[0];
  if (items.length === 2) return `${items[0]} & ${items[1]}`;
  return `${items.slice(0, -1).join(", ")} & ${items[items.length - 1]}`;
}

/**
 * Name for classes that play together, as short as it can be:
 * - "FESTIVAL PRA USIA DINI + USIA DINI - KATA PERORANGAN PUTRI"
 * - "FESTIVAL PEMULA - KUMITE -55 KG & +55 KG PUTRA"
 * - in English when the classes are: "FESTIVAL UNDER 14 - KUMITE -47 KG & +47 KG FEMALE"
 */
export function suggestMultiCategoryBaganName(names: string[]): string {
  const english = areEnglish(names);
  const all = names.map((n) => ({ ...parseFestivalCategory(n), written: english ? writtenAge(n) : undefined }));
  const has = <K extends "discipline" | "gender">(key: K, value: ParsedFestivalCategory[K]) => all.some((p) => p[key] === value);
  const ages = [...new Set([...all].sort((a, b) => a.ageTier - b.ageTier).flatMap((p) => (p.ageGroup ? [p.written ?? (english && p.ageGroup === "Kadet" ? "CADET" : p.ageGroup.toUpperCase())] : [])))];
  const weights = all
    .filter((p) => p.discipline === "kumite" && p.weightVal !== null)
    .sort((a, b) => a.weightVal! - b.weightVal! || (a.weightSign === "-" ? -1 : 1))
    .map((p) => `${p.weightSign ?? ""}${p.weightVal} KG`);
  const kumite = ["KUMITE", formatListWithAnd([...new Set(weights)])].filter(Boolean).join(" ");
  const discipline = has("discipline", "kumite") ? (has("discipline", "kata") ? "KATA & KUMITE" : kumite) : english ? "KATA" : "KATA PERORANGAN";
  const gender = english
    ? formatListWithAnd([...(has("gender", "putra") ? ["MALE"] : []), ...(has("gender", "putri") ? ["FEMALE"] : [])])
    : formatListWithAnd([...(has("gender", "putra") || !has("gender", "putri") ? ["PUTRA"] : []), ...(has("gender", "putri") ? ["PUTRI"] : [])]);
  return `FESTIVAL ${ages.length > 0 ? `${ages.join(" + ")} - ` : ""}${discipline} ${gender}`.trim();
}

/** Made by the app (now, or in the longer way of before), not typed by somebody. */
const automaticName = (name: string, classes: string[]) => fullName(name) === suggestMultiCategoryBaganName(classes) || /\(MIX |\/ OPEN\)/i.test(name);

/** The name without the word every festival class starts with. */
export const shortName = (nama: string) => nama.trim().replace(/^FESTIVAL\s+/i, "");

/** The classes as they can be chosen. Reads the merges the way the host does. */
export function mixUnits(classes: MixClass[], groups: FestivalMixGroupData[]): MixUnit[] {
  const byId = new Map(classes.map((c) => [c.id, c]));
  const primaries = new Set(groups.map((g) => g.primary_category_id));
  const groupOf = new Map<number, FestivalMixGroupData>();
  const members = new Map<FestivalMixGroupData, MixClass[]>();
  for (const g of groups) {
    const primary = byId.get(g.primary_category_id);
    if (!primary || groupOf.has(primary.id)) continue;
    const others = g.secondary_category_ids.filter((id) => byId.has(id) && !primaries.has(id) && !groupOf.has(id));
    if (others.length === 0) continue;
    const all = [primary, ...new Set(others.map((id) => byId.get(id)!))];
    members.set(g, all);
    for (const c of all) groupOf.set(c.id, g);
  }
  const units: MixUnit[] = [];
  for (const c of classes) {
    const g = groupOf.get(c.id);
    if (g && g.primary_category_id !== c.id) continue;
    const own = g ? members.get(g)! : [c];
    units.push({
      id: c.id,
      nama: g ? g.bagan_name : c.nama,
      classes: own,
      athletes: own.reduce((n, x) => n + x.athletes, 0),
      merged: !!g,
      played: own.some((x) => x.played),
    });
  }
  return units;
}

/**
 * The merges after these units play together: the small ones go to the biggest, which keeps its
 * place on the roster. The list stays flat: the host ignores a merge inside a merge.
 */
export function joinUnits(groups: FestivalMixGroupData[], units: MixUnit[], name: string): FestivalMixGroupData[] {
  const ids = units.flatMap((u) => u.classes.map((c) => c.id));
  const primary = units.reduce((a, b) => (b.athletes > a.athletes || (b.athletes === a.athletes && b.merged && !a.merged) ? b : a)).id;
  return [...splitOff(groups, ids), { primary_category_id: primary, secondary_category_ids: ids.filter((id) => id !== primary), bagan_name: fullName(name) }];
}

/** The merges without these classes; a merge that loses its primary class or all others is gone. */
export function splitOff(groups: FestivalMixGroupData[], ids: number[]): FestivalMixGroupData[] {
  const gone = new Set(ids);
  return groups
    .filter((g) => !gone.has(g.primary_category_id))
    .map((g) => ({ ...g, secondary_category_ids: g.secondary_category_ids.filter((id) => !gone.has(id)) }))
    .filter((g) => g.secondary_category_ids.length > 0);
}

/** The merges after one class has left its merge; the others stay together when there are two or more. */
export function takeOut(groups: FestivalMixGroupData[], unit: MixUnit, id: number): FestivalMixGroupData[] {
  const stay = unit.classes.filter((c) => c.id !== id);
  return groups.flatMap((g) => {
    if (g.primary_category_id !== unit.id) return [g];
    if (stay.length < 2) return [];
    const primary = stay.find((c) => c.id === unit.id) ?? stay.reduce((a, b) => (b.athletes > a.athletes ? b : a));
    const name = automaticName(g.bagan_name, unit.classes.map((c) => c.nama)) ? suggestMultiCategoryBaganName(stay.map((c) => c.nama)) : g.bagan_name;
    return [{ primary_category_id: primary.id, secondary_category_ids: stay.filter((c) => c !== primary).map((c) => c.id), bagan_name: name }];
  });
}

/** As it is stored: in capitals and starting with FESTIVAL, by which the app knows the class. */
export const fullName = (name: string) => `FESTIVAL ${shortName(name).trim().toUpperCase()}`;

/** What differs between these classes, in plain words. Nothing = they fit. */
export function mixNotes(names: string[]): string[] {
  const all = names.map(parseFestivalCategory);
  const notes: string[] = [];
  if (all.some((p) => p.discipline === "kata") && all.some((p) => p.discipline === "kumite")) notes.push(t("kata campur kumite"));
  if (all.some((p) => p.gender === "putra") && all.some((p) => p.gender === "putri")) notes.push(t("putra campur putri"));
  const tiers = all.filter((p) => p.ageTier > 0).map((p) => p.ageTier);
  const years = tiers.length > 1 ? Math.max(...tiers) - Math.min(...tiers) : 0;
  if (years > 0) notes.push(years === 1 ? t("beda umur") : t("beda umur {n} tingkat", { n: years }));
  const kg = all.filter((p) => p.discipline === "kumite" && p.weightVal !== null).map((p) => p.weightVal!);
  const gap = kg.length > 1 ? Math.max(...kg) - Math.min(...kg) : 0;
  if (gap > 5) notes.push(t("beda berat {n} kg", { n: gap }));
  return notes;
}

/** How well two classes fit, higher is better; null = the app does not suggest it. */
export function mixFit(a: string, b: string): number | null {
  const [p, q] = [parseFestivalCategory(a), parseFestivalCategory(b)];
  if (p.discipline !== q.discipline || p.gender !== q.gender) return null;
  if (p.ageTier > 0 !== q.ageTier > 0) return null;
  const years = Math.abs(p.ageTier - q.ageTier);
  if (years > 1) return null;
  let score = years === 0 ? 110 : 70;
  if (p.discipline === "kumite" && p.weightVal !== null && q.weightVal !== null) {
    const kg = Math.abs(p.weightVal - q.weightVal);
    if (kg > 10) return null;
    score += kg === 0 && p.weightSign !== q.weightSign ? 20 : kg <= 5 ? 10 : -25;
  }
  return score;
}

/** The worst fit between two units, class by class; null as soon as one pair does not fit. */
export function unitFit(a: MixUnit, b: MixUnit): number | null {
  let worst = Infinity;
  for (const x of a.classes) {
    for (const y of b.classes) {
      const fit = mixFit(x.nama, y.nama);
      if (fit === null) return null;
      worst = Math.min(worst, fit);
    }
  }
  return worst;
}

/** A suggested merge has at most this many classes. */
const MOST_CLASSES = 3;

/**
 * An opponent for every class with one athlete: the nearest class by age and weight, the smallest
 * when several are equally near. That can be a merge that was suggested just now. `alone` found nobody.
 */
export function suggestMixes(units: MixUnit[]): { mixes: MixUnit[][]; alone: MixUnit[] } {
  const free = units.filter((u) => u.athletes > 0 && !u.played);
  const solos = free.filter((u) => u.athletes === 1);
  const mixes: MixUnit[][] = [];
  const alone: MixUnit[] = [];
  const mixOf = (u: MixUnit) => mixes.find((m) => m.includes(u));
  const count = (mix: MixUnit[]) => mix.reduce((n, u) => n + u.athletes, 0);
  // The one with the fewest possible opponents chooses first, so that nobody is left over needlessly.
  const choices = (u: MixUnit) => free.filter((o) => o !== u && unitFit(u, o) !== null).length;
  for (const solo of [...solos].sort((a, b) => choices(a) - choices(b))) {
    if (mixOf(solo)) continue;
    let best: { mix: MixUnit[]; fit: number } | null = null;
    for (const mix of [...mixes, ...free.filter((u) => u !== solo && !mixOf(u)).map((u) => [u])]) {
      const fits = mix.map((u) => unitFit(solo, u));
      if (fits.includes(null) || [solo, ...mix].reduce((n, u) => n + u.classes.length, 0) > MOST_CLASSES) continue;
      const fit = Math.min(...(fits as number[]));
      if (!best || fit > best.fit || (fit === best.fit && count(mix) < count(best.mix))) best = { mix, fit };
    }
    if (!best) alone.push(solo);
    else if (mixes.includes(best.mix)) best.mix.push(solo);
    else mixes.push([solo, ...best.mix]);
  }
  // As on the roster, not in the order they were found.
  const at = new Map(units.map((u, i) => [u.id, i]));
  const byPlace = (a: MixUnit, b: MixUnit) => at.get(a.id)! - at.get(b.id)!;
  for (const mix of mixes) mix.sort(byPlace);
  return { mixes: mixes.sort((a, b) => byPlace(a[0], b[0])), alone: alone.sort(byPlace) };
}

/**
 * The best partner for a class: what `suggestMixes` chose for it (that can be two others together),
 * else the nearest one of the same discipline and gender, also when it differs more than the app
 * suggests by itself.
 */
export function nearestFor(unit: MixUnit, units: MixUnit[], suggested: MixUnit[][]): MixUnit[] | null {
  const mix = suggested.find((m) => m.some((u) => u.id === unit.id));
  if (mix) return mix.filter((u) => u.id !== unit.id);
  const same = (u: MixUnit) => new Set([...unit.classes, ...u.classes].map((c) => parseFestivalCategory(c.nama)).map((p) => `${p.discipline} ${p.gender}`)).size === 1;
  const nearest = byFit(unit, units).find((u) => !u.played && same(u));
  return nearest ? [nearest] : null;
}

/** All others: the ones that fit best on top, then the ones that differ least; played ones last. */
export function byFit(unit: MixUnit, units: MixUnit[]): MixUnit[] {
  const a = parseFestivalCategory(unit.classes[0].nama);
  const far = (u: MixUnit) => {
    const fit = unitFit(unit, u);
    if (fit !== null) return -fit;
    const b = parseFestivalCategory(u.classes[0].nama);
    return (a.discipline !== b.discipline ? 1000 : 0) + (a.gender !== b.gender ? 100 : 0) + Math.abs(a.ageTier - b.ageTier) * 60 + Math.abs((a.weightVal ?? 0) - (b.weightVal ?? 0));
  };
  return units
    .filter((u) => u.id !== unit.id && u.athletes > 0)
    .map((u, i) => ({ u, i, far: far(u) + (u.played ? 1e6 : 0) }))
    .sort((x, y) => x.far - y.far || x.i - y.i)
    .map((x) => x.u);
}

/** How the host draws a class: groups of at most 4, at most 6 groups on one bracket sheet. */
export const festivalGroups = (athletes: number) => Math.ceil(athletes / 4);
export const festivalBagans = (athletes: number) => Math.ceil(festivalGroups(athletes) / 6);
/** Bouts that are really fought: everyone but the winner of a group loses once. */
export const festivalBouts = (athletes: number) => athletes - festivalGroups(athletes);

/** Name for these units together. */
export const mixName = (units: MixUnit[]) => suggestMultiCategoryBaganName(units.flatMap((u) => u.classes.map((c) => c.nama)));
