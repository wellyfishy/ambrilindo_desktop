import type { EventOverview } from "./types";

const number = new Intl.NumberFormat("id-ID");

/** How far an event is, in plain words. */
export function eventStatus(o: EventOverview): string {
  if (o.finished_matches === 0) return "Belum mulai";
  if (o.finished_matches >= o.total_matches) return "Sudah selesai";
  return `${number.format(o.finished_matches)} dari ${number.format(o.total_matches)} partai`;
}
