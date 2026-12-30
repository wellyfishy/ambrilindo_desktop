import { locale, t } from "./i18n.svelte";
import type { EventOverview } from "./types";

/** How far an event is, in plain words. */
export function eventStatus(o: EventOverview): string {
  if (o.finished_matches === 0) return t("Belum mulai", "Not started");
  if (o.finished_matches >= o.total_matches) return t("Sudah selesai", "Finished");
  const number = new Intl.NumberFormat(locale());
  const [done, all] = [number.format(o.finished_matches), number.format(o.total_matches)];
  return t(`${done} dari ${all} partai`, `${done} of ${all} bouts`);
}
