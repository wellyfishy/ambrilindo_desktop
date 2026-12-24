/**
 * What the printed roster sheets show: names, dates, colours, how rows are divided over pages, and
 * what the organiser should still settle. The schedule itself is read by roster_adapter.ts.
 */
import { computeColumnTimes, formatMinutesToTime, isBreakText } from "$lib/auto_schedule";
import type { DaySchedule, ScheduledClass } from "$lib/roster_scheduler";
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
  const m = clean.match(/^(.+?)\s+-\s+((?:KATA|KUMITE)\b.*)$/i);
  return m ? { group: m[1], title: m[2] } : { group: "", title: clean };
}

/** Title and date of a day: "Hari 1" and "Minggu, 20 Desember 2026" (no date when Jadwal has none). */
export function rosterDay(day: { label: string; tanggal: string | null }): { title: string; date: string } {
  const [title, ...rest] = dayName(day.label).split(",");
  const m = (day.tanggal || "").match(/^(\d{4})-(\d{2})-(\d{2})/);
  const date = m
    ? new Date(+m[1], +m[2] - 1, +m[3]).toLocaleDateString("id-ID", { weekday: "long", day: "numeric", month: "long", year: "numeric" })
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

export const PHASE_LABEL = ["", "FESTIVAL KATA", "FESTIVAL KUMITE", "KATA PERORANGAN", "KATA BEREGU", "KUMITE PERORANGAN", "KUMITE BEREGU"];

/** Pagi, Siang, Malam: by when the block starts. */
export function blockName(startMin: number): string {
  return startMin < 11.5 * 60 ? "Pagi" : startMin < 18 * 60 ? "Siang" : "Malam";
}

// ---------------------------------------------------------------------------
// Pages of the master sheet
// ---------------------------------------------------------------------------

export const TATAMIS_PER_PAGE = 4;

/** Part of a block on one page: from/to row per tatami column. */
export interface BlockSlice {
  block: number;
  from: number[];
  to: number[];
}

export interface RosterPage {
  day: DaySchedule;
  /** Positions in day.tatamis. */
  columns: number[];
  blocks: BlockSlice[];
  /** 0 for the first page of these tatamis, then 1, 2, ... */
  part: number;
  last: boolean;
}

export const blockItems = (day: DaySchedule, column: number, block: number): ScheduledClass[] => day.tatamis[column].items.filter((c) => c.blockIndex === block);

/** One page per day and per four tatamis. */
export function wholePages(days: DaySchedule[]): RosterPage[] {
  return days.flatMap((day) => {
    const pages: RosterPage[] = [];
    for (let at = 0; at < day.tatamis.length; at += TATAMIS_PER_PAGE) {
      const columns = day.tatamis.map((_, k) => k).slice(at, at + TATAMIS_PER_PAGE);
      const blocks = Array.from({ length: day.breaks.length + 1 }, (_, block) => ({ block, from: columns.map(() => 0), to: columns.map((k) => blockItems(day, k, block).length) }));
      pages.push({ day, columns, blocks, part: 0, last: true });
    }
    return pages;
  });
}

/** Heights in px, measured on the page at the smallest text size. */
export interface PageSizes {
  /** Room for blocks between the header and the footer. */
  room: number;
  banner: number;
  /** Tatami card, column titles and the line below the rows. */
  blockFrame: number;
  /** Per block, column and row. */
  rows: number[][][];
}

const MIN_ROWS = 3;

/** Divides a page that is too long over more pages; a row is never cut. */
export function splitPage(page: RosterPage, size: PageSizes): RosterPage[] {
  const pages: BlockSlice[][] = [[]];
  let left = size.room;
  const nextPage = () => {
    pages.push([]);
    left = size.room;
  };
  page.blocks.forEach((slice, b) => {
    const from = [...slice.from];
    const banner = b > 0 ? size.banner : 0;
    for (;;) {
      const space = left - banner - size.blockFrame;
      const to = from.map((start, k) => {
        let end = start;
        for (let used = 0; end < slice.to[k] && used + size.rows[b][k][end] <= space; end++) used += size.rows[b][k][end];
        return end;
      });
      const done = to.every((end, k) => end >= slice.to[k]);
      const current = pages[pages.length - 1];
      const placed = Math.max(...to.map((end, k) => end - from[k]));
      if (!done && placed < MIN_ROWS && current.length > 0) {
        nextPage();
        continue;
      }
      if (!done && placed === 0) {
        // Not even one row fits on an empty page: put one there rather than going on for ever.
        to.forEach((_, k) => (to[k] = Math.min(slice.to[k], from[k] + 1)));
      }
      current.push({ block: slice.block, from: [...from], to });
      const height = Math.max(...to.map((end, k) => size.rows[b][k].slice(from[k], end).reduce((n, h) => n + h, 0)));
      left -= banner + size.blockFrame + height;
      if (to.every((end, k) => end >= slice.to[k])) break;
      to.forEach((end, k) => (from[k] = end));
      nextPage();
    }
  });
  return pages.map((blocks, i) => ({ ...page, blocks, part: i, last: i === pages.length - 1 }));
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
    const where = nonStop.length < working ? ` di Tatami ${nonStop.map((n) => n.tatami).join(", ")}` : "";
    out.push({
      kind: "lunch",
      short: `Belum ada istirahat siang${where}`,
      text: `${name} belum ada istirahat siang${where} (${from}–${to}).`,
    });
  }
  if (!day.tanggal) out.push({ kind: "date", short: "Tanggal belum diisi", text: `Tanggal ${name} belum diisi.` });
  if (alone.size > 0) {
    out.push({
      kind: "alone",
      short: `${alone.size} kategori tanpa lawan`,
      text: `Belum ada lawan: ${[...alone].join(", ")}.`,
    });
  }
  return out;
}
