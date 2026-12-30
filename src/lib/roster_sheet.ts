/**
 * What the printed roster sheets show: names, dates, colours, rows, and
 * what the organiser should still settle. The schedule itself is read by roster_adapter.ts.
 */
import { locale, t } from "$lib/i18n.svelte";
import { computeColumnTimes, formatMinutesToTime, isBreakText } from "$lib/auto_schedule";
import type { BreakWindow, DaySchedule, ScheduledClass } from "$lib/roster_scheduler";
import { dayName } from "$lib/timetable_helpers";
import type { EnrichedTimetableCell, EnrichedTimetableDay, TatamiItem } from "$lib/types";

/** Group and title on one line, e.g. "PRA PEMULA KATA PERORANGAN PUTRI". */
export function rosterFullName(name: string): string {
  const { group, title } = rosterName(name);
  return group ? `${group} ${title}` : title;
}

/** "TOURNAMENT SENIOR - KUMITE -60 KG PUTRA" is SENIOR, KUMITE -60 KG PUTRA. */
export function rosterName(name: string): { group: string; title: string } {
  const clean = name.replace(/^\s*TOURNAMENT\s+/i, "").replace(/(\d)\s+KG\b/gi, "$1\u00a0KG").trim();
  const m = clean.match(/^(.+?)\s+-\s+((?:(?:TEAM|INDIVIDUAL)\s+)?(?:KATA|KUMITE)\b.*)$/i);
  return m ? { group: m[1], title: m[2] } : { group: "", title: clean };
}

/** Title and date of a day: "Hari 1" and "Minggu, 20 Desember 2026" (no date when Jadwal has none). */
export function rosterDay(day: { label: string; tanggal: string | null }): { title: string; date: string } {
  const [title, ...rest] = dayName(day.label).split(",");
  const m = (day.tanggal || "").match(/^(\d{4})-(\d{2})-(\d{2})/);
  const date = m
    ? new Date(+m[1], +m[2] - 1, +m[3]).toLocaleDateString(locale(), { weekday: "long", day: "numeric", month: "long", year: "numeric" })
    : day.tanggal || rest.join(",").trim();
  return { title: title.trim(), date };
}

/** A whole category with a single entry; half of a split category has its opponents elsewhere. */
export const isAlone = (c: Pick<EnrichedTimetableCell, "nomor_tanding_id" | "atlet_count" | "part">) => !!c.nomor_tanding_id && c.atlet_count === 1 && !c.part;

/** "FESTIVAL PRA USIA DINI - KUMITE -20 KG PUTRA" on paper: "Pra Usia Dini Kumite -20 Kg Putra". */
export function classLabel(name: string): string {
  return rosterFullName(name.replace(/^\s*FESTIVAL\s+(?=\S+.*(KATA|KUMITE))/i, ""))
    .split(/(\s+)/)
    .map((w) => w.charAt(0).toUpperCase() + w.slice(1).toLowerCase())
    .join("");
}

/** Merged festival classes keep all their names: that is what parents and coaches look for. */
export function rosterTitle(c: Pick<ScheduledClass, "id" | "name">, merged?: Map<number, string[]>): string {
  const names = merged?.get(c.id);
  return names && names.length > 1 ? names.map(classLabel).join(" + ") : classLabel(c.name);
}

export type RowTone = "fes" | "kata" | "kum" | "text";

export function rowTone(c: Pick<ScheduledClass, "category" | "discipline" | "isText">): RowTone {
  if (c.category === "FESTIVAL") return "fes";
  return c.isText ? "text" : c.discipline === "KATA" ? "kata" : "kum";
}

export const phaseLabels = () => ["", t("FESTIVAL KATA"), t("FESTIVAL KUMITE"), t("KATA PERORANGAN"), t("KATA BEREGU"), t("KUMITE PERORANGAN"), t("KUMITE BEREGU")];

/** One place on the one-page roster. */
export interface PaperItem {
  /** Its turn on the tatami, as counted on this sheet. */
  no: number;
  name: string;
  /** Athletes or teams, 0 when unknown. */
  count: number;
  festival: boolean;
  /** Typed by the operator, so it may be of any length. */
  free: boolean;
}

/** Part of a day between two breaks: its rows, each with one place per tatami. */
export interface RosterPart {
  /** The break before it. */
  pause: BreakWindow | null;
  rows: (PaperItem | null)[][];
}

/** Something else than festival is played: then the festival is one row and has its own roster. */
export const hasOpenClasses = (days: DaySchedule[]) => days.some((d) => d.tatamis.some((t) => t.items.some((c) => c.category === "OPEN" && !c.isText)));

/**
 * Rows only count the turns of a tatami. What stands next to each other need not start together.
 * With `oneFestival` the festival classes that follow each other are one row.
 */
export function dayParts(day: DaySchedule, oneFestival: boolean, merged?: Map<number, string[]>): RosterPart[] {
  const columns = day.tatamis.map((t) => {
    const blocks: PaperItem[][] = [null, ...day.breaks].map(() => []);
    let no = 0;
    for (const c of t.items) {
      const block = blocks[c.blockIndex];
      const festival = c.category === "FESTIVAL";
      const last = block[block.length - 1];
      if (oneFestival && festival && last?.festival) last.count += c.entryCount;
      else if (oneFestival && festival) block.push({ no: ++no, name: "FESTIVAL", count: c.entryCount, festival, free: false });
      else block.push({ no: ++no, name: `${festival && !c.isText ? "FESTIVAL " : ""}${rosterTitle(c, merged)}`.toUpperCase(), count: c.entryCount, festival, free: !!c.isText });
    }
    return blocks;
  });
  return [null, ...day.breaks].map((pause, b) => {
    const length = Math.max(0, ...columns.map((blocks) => blocks[b].length));
    return { pause, rows: Array.from({ length }, (_, r) => columns.map((blocks) => blocks[b][r] ?? null)) };
  });
}

/** Name of all days together, for a sheet that holds them all: "HARI 1–3". */
export function daysTitle(days: Pick<DaySchedule, "dayIndex" | "dateIso">[]): string {
  if (days.length === 0) return "";
  const [first, last] = [days[0], days[days.length - 1]];
  const { title, date } = rosterDay({ label: t("Hari {n}", { n: first.dayIndex }), tanggal: first.dateIso });
  return days.length > 1 ? t("HARI {from}–{to}", { from: first.dayIndex, to: last.dayIndex }) : [title.toUpperCase(), date].filter(Boolean).join(" • ");
}

/** Shortest stop that counts as a lunch break, and the hours in which it has to fall. */
const LUNCH_STOP = 30;
const LUNCH_HOURS = [11 * 60, 15 * 60];

export interface DayWarning {
  kind: "lunch" | "date" | "alone";
  /** For a button. */
  short: string;
  text: string;
}

/** What the organiser should still settle before this day is handed out. Never printed. */
export function dayWarnings(
  day: Pick<EnrichedTimetableDay, "label" | "tanggal" | "rows">,
  tatamis: Pick<TatamiItem, "id" | "tatami_number">[],
  startMin: number
): DayWarning[] {
  const out: DayWarning[] = [];
  const name = rosterDay(day).title;
  const alone = new Set<string>();
  const nonStop: { tatami: number; from: number; to: number }[] = [];
  let working = 0;

  for (const t of tatamis) {
    const { slots } = computeColumnTimes(day.rows, t.id, startMin);
    const played: { start: number; end: number }[] = [];
    day.rows.forEach((row, r) => {
      const cell = row.cells.find((c) => c.tatami_id === t.id);
      if (!cell || !slots[r] || (!cell.nomor_tanding_id && isBreakText(cell.custom_text))) return;
      played.push(slots[r]);
      if (isAlone(cell)) alone.add(rosterFullName(cell.nomor_tanding_nama || ""));
    });
    if (played.length === 0) continue;
    working++;
    const from = played[0].start;
    const to = played[played.length - 1].end;
    // The clock tells it, not the word ISHOMA: a lunch row below the last category helps nobody.
    const stops = played.some((p, i) => {
      const next = played[i + 1];
      return !!next && Math.min(next.start, LUNCH_HOURS[1]) - Math.max(p.end, LUNCH_HOURS[0]) >= LUNCH_STOP;
    });
    if (from < 12 * 60 && to > 13 * 60 && !stops) nonStop.push({ tatami: t.tatami_number ?? 1, from, to });
  }
  if (working === 0) return out;

  if (nonStop.length > 0) {
    const from = formatMinutesToTime(Math.min(...nonStop.map((n) => n.from)));
    const to = formatMinutesToTime(Math.max(...nonStop.map((n) => n.to)));
    const where = nonStop.length < working ? ` ${t("di Tatami {list}", { list: nonStop.map((n) => n.tatami).join(", ") })}` : "";
    out.push({
      kind: "lunch",
      short: t("Belum ada istirahat siang{where}", { where }),
      text: t("{name} belum ada istirahat siang{where} ({from}–{to}).", { name, where, from, to }),
    });
  }
  if (!day.tanggal) out.push({ kind: "date", short: t("Tanggal belum diisi"), text: t("Tanggal {name} belum diisi.", { name }) });
  if (alone.size > 0) {
    out.push({
      kind: "alone",
      short: t("{n} nomor tanding tanpa lawan", { n: alone.size }),
      text: t("Belum ada lawan: {list}.", { list: [...alone].join(", ") }),
    });
  }
  return out;
}
