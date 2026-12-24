/**
 * What the printed roster shows, worked out from the Jadwal rows of one day.
 *
 * Jadwal's rows are sessions; on paper a row says nothing about the time, so every tatami simply
 * lists its categories from top to bottom with their number and start time, without gaps. A break
 * for lunch is one coloured line across all tatamis, also when each tatami has its own ISHOMA cell.
 */
import {
  computeColumnTimes,
  customTextAthletes,
  formatMinutesToTime,
  isFestivalText,
  isLunchText,
  labelRowWindow,
} from "$lib/auto_schedule";
import { dayName } from "$lib/timetable_helpers";
import { cellDisplayName } from "$lib/timetable_split";
import type { EnrichedTimetableCell, EnrichedTimetableRow } from "$lib/types";

export interface RosterItem {
  kind: "category" | "festival" | "text" | "break";
  /** Order on this tatami; 0 for a break, which is not something to compete in. */
  seq: number;
  time: string;
  /** Age group, e.g. "PRA USIA DINI"; empty when the name has none. */
  group: string;
  title: string;
  /** "8 atlet", or "4 tim" for a team event. */
  entries: string;
}

export type RosterBlock =
  | { type: "band"; lunch: boolean; text: string; time: string }
  | { type: "rows"; rows: (RosterItem | null)[][] };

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

export function rosterEntries(name: string, count: number): string {
  if (count <= 0) return "";
  return `${count} ${/\b(BEREGU|TEAM)\b/i.test(name) ? "tim" : "atlet"}`;
}

interface Placed {
  cell: EnrichedTimetableCell;
  start: number;
  end: number;
}

const isLunch = (c: EnrichedTimetableCell) =>
  !c.nomor_tanding_id && !isFestivalText(c.custom_text) && isLunchText(c.custom_text);

function toItem({ cell, start }: Placed, seq: number): RosterItem {
  const time = formatMinutesToTime(start);
  if (cell.nomor_tanding_id) {
    const name = cellDisplayName(cell);
    return { kind: cell.is_festival ? "festival" : "category", seq, time, ...rosterName(name), entries: rosterEntries(name, cell.atlet_count) };
  }
  const text = cell.custom_text;
  if (isFestivalText(text)) {
    const inText = customTextAthletes(text);
    return { kind: "festival", seq, time, group: "", title: inText > 0 ? "FESTIVAL" : text, entries: rosterEntries("", cell.atlet_count || inText) };
  }
  return { kind: seq > 0 ? "text" : "break", seq, time, group: "", title: text, entries: rosterEntries("", cell.atlet_count) };
}

export function buildRoster(rows: EnrichedTimetableRow[], tatamiIds: number[], startMin: number): RosterBlock[] {
  const slots = tatamiIds.map((tid) => computeColumnTimes(rows, tid, startMin).slots);
  const seq = tatamiIds.map(() => 0);
  const blocks: RosterBlock[] = [];

  const addColumns = (columns: Placed[][]) => {
    const lunches = columns.map((col) => col.findIndex((p) => isLunch(p.cell)));
    if (lunches.some((i) => i >= 0)) {
      const times = columns.flatMap((col, k) => (lunches[k] >= 0 ? [col[lunches[k]]] : []));
      const from = Math.min(...times.map((t) => t.start));
      const cut = columns.map((col, k) => {
        if (lunches[k] >= 0) return lunches[k];
        const later = col.findIndex((p) => p.start >= from);
        return later >= 0 ? later : col.length;
      });
      addColumns(columns.map((col, k) => col.slice(0, cut[k])));
      const same = times.every((t) => t.start === times[0].start && t.end === times[0].end);
      blocks.push({
        type: "band",
        lunch: true,
        text: "ISHOMA",
        time: same ? `${formatMinutesToTime(times[0].start)} - ${formatMinutesToTime(times[0].end)}` : "",
      });
      addColumns(columns.map((col, k) => col.slice(cut[k] + (lunches[k] >= 0 ? 1 : 0))));
      return;
    }
    const items = columns.map((col, k) => col.map((p) => toItem(p, p.cell.nomor_tanding_id || !p.cell.is_break ? ++seq[k] : 0)));
    const height = Math.max(0, ...items.map((c) => c.length));
    if (height > 0) blocks.push({ type: "rows", rows: Array.from({ length: height }, (_, r) => items.map((c) => c[r] ?? null)) });
  };

  let columns: Placed[][] = tatamiIds.map(() => []);
  rows.forEach((row, rIdx) => {
    if (row.row_type === "label") {
      addColumns(columns);
      columns = tatamiIds.map(() => []);
      const w = labelRowWindow(row);
      const text = row.label_text || "ISHOMA";
      blocks.push({ type: "band", lunch: isLunchText(text), text, time: `${formatMinutesToTime(w.start)} - ${formatMinutesToTime(w.end)}` });
      return;
    }
    tatamiIds.forEach((tid, k) => {
      const cell = row.cells.find((c) => c.tatami_id === tid);
      if (cell && slots[k][rIdx]) columns[k].push({ cell, ...slots[k][rIdx] });
    });
  });
  addColumns(columns);
  return blocks;
}
