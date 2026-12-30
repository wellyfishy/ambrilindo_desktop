import { t } from "$lib/i18n.svelte";
import type { BaganItem, BracketGroup } from "./types";

export type DayFilterValue = "all" | number;
export type TatamiFilterValue = "all" | number;

export interface DayFilterOption {
  dayId: number;
  order: number;
  label: string;
  date: string | null;
  normalizedDate: string | null;
  isToday: boolean;
}

export interface TatamiFilterOption {
  tatamiNumber: number;
  label: string;
  shortLabel: string;
}

export interface BaganFilterDefaults {
  dayId: DayFilterValue;
  tatami: TatamiFilterValue;
}

/** Local calendar date in YYYY-MM-DD (avoids UTC drift around midnight in WIB/WITA/WIT). */
export function localTodayIso(now: Date = new Date()): string {
  const y = now.getFullYear();
  const m = String(now.getMonth() + 1).padStart(2, "0");
  const d = String(now.getDate()).padStart(2, "0");
  return `${y}-${m}-${d}`;
}

/** Normalizes common timetable date strings ("YYYY-MM-DD", "YYYY-MM-DDTHH:...", "DD-MM-YYYY", "DD/MM/YYYY") to "YYYY-MM-DD". */
export function normalizeDayDate(raw: string | null | undefined): string | null {
  const s = (raw || "").trim();
  if (!s) return null;

  const isoMatch = /^(\d{4})-(\d{2})-(\d{2})/.exec(s);
  if (isoMatch) {
    return `${isoMatch[1]}-${isoMatch[2]}-${isoMatch[3]}`;
  }

  const dmyMatch = /^(\d{1,2})[-/](\d{1,2})[-/](\d{4})$/.exec(s);
  if (dmyMatch) {
    const day = dmyMatch[1].padStart(2, "0");
    const month = dmyMatch[2].padStart(2, "0");
    return `${dmyMatch[3]}-${month}-${day}`;
  }

  return null;
}

/** Parses tatami number from role string ("admin_tatami_2" -> 2, "admin_utama" -> null). */
export function tatamiFromRole(activeRole: string | null | undefined): number | null {
  if (!activeRole || !activeRole.startsWith("admin_tatami_")) return null;
  const parsed = parseInt(activeRole.replace("admin_tatami_", ""), 10);
  return Number.isFinite(parsed) && parsed > 0 ? parsed : null;
}

/** Extracts sorted unique Day options from scheduled BracketGroups. */
export function extractDayOptions(
  groups: BracketGroup[],
  todayIso: string = localTodayIso()
): DayFilterOption[] {
  const byDay = new Map<number, DayFilterOption>();
  for (const g of groups) {
    if (byDay.has(g.day_id)) continue;
    const normalized = normalizeDayDate(g.day_date);
    byDay.set(g.day_id, {
      dayId: g.day_id,
      order: g.day_order,
      label: t("Hari {n}", { n: g.day_order + 1 }),
      date: g.day_date ?? null,
      normalizedDate: normalized,
      isToday: normalized !== null && normalized === todayIso,
    });
  }
  return Array.from(byDay.values()).sort((a, b) => a.order - b.order || a.dayId - b.dayId);
}

/** Extracts sorted unique Tatami options from scheduled BracketGroups. */
export function extractTatamiOptions(groups: BracketGroup[]): TatamiFilterOption[] {
  const seen = new Set<number>();
  for (const g of groups) {
    const num = Number(g.tatami_number);
    if (Number.isFinite(num) && num > 0) seen.add(num);
  }
  return Array.from(seen)
    .sort((a, b) => a - b)
    .map((n) => ({
      tatamiNumber: n,
      label: t("Tatami {number}", { number: n }),
      shortLabel: `T${n}`,
    }));
}

/**
 * Resolves smart default Day & Tatami filters:
 * - Day defaults to the timetable day whose date matches today's local date, else "all".
 * - Tatami defaults to the operator's tatami (from role or explicit tatamiNumber) if present in schedule, else "all".
 * - If no schedule exists or neither matches, both resolve to "all".
 */
export function resolveDefaultBaganFilter(
  groups: BracketGroup[],
  opts: {
    activeRole?: string | null;
    explicitTatami?: number | null;
    todayIso?: string;
  } = {}
): BaganFilterDefaults {
  if (!groups || groups.length === 0) {
    return { dayId: "all", tatami: "all" };
  }

  const today = opts.todayIso ?? localTodayIso();
  const days = extractDayOptions(groups, today);
  const tatamis = extractTatamiOptions(groups);

  const matchedDay = days.find((d) => d.isToday);
  const dayId: DayFilterValue = matchedDay ? matchedDay.dayId : "all";

  const requestedTatami =
    opts.explicitTatami && opts.explicitTatami > 0
      ? opts.explicitTatami
      : tatamiFromRole(opts.activeRole);

  const tatami: TatamiFilterValue =
    requestedTatami !== null && tatamis.some((t) => t.tatamiNumber === requestedTatami)
      ? requestedTatami
      : "all";

  return { dayId, tatami };
}

/**
 * Filters a list of bagans by selected Day and Tatami using scheduled BracketGroups.
 * When a schedule filter is active, matching bagans are ordered by their timetable run order;
 * when both are "all", bagans retain their original order (including unscheduled bagans).
 */
/** The tatami the jadwal gives a bagan (today's, when it is played on several days). */
export function scheduledTatami(groups: BracketGroup[], baganId: number, todayIso = localTodayIso()): number | null {
  const own = groups.filter((g) => g.bagan_ids?.includes(baganId));
  return (own.find((g) => normalizeDayDate(g.day_date) === todayIso) ?? own[0])?.tatami_number ?? null;
}

export function filterBagansBySchedule(
  bagans: BaganItem[],
  groups: BracketGroup[],
  dayId: DayFilterValue,
  tatami: TatamiFilterValue
): BaganItem[] {
  if (dayId === "all" && tatami === "all") {
    return bagans;
  }

  const orderMap = new Map<number, number>();
  let idx = 0;
  for (const g of groups) {
    if (dayId !== "all" && g.day_id !== dayId) continue;
    if (tatami !== "all" && Number(g.tatami_number) !== tatami) continue;
    for (const bid of g.bagan_ids || []) {
      if (!orderMap.has(bid)) {
        orderMap.set(bid, idx++);
      }
    }
  }

  if (orderMap.size === 0) return [];

  return bagans
    .filter((b) => orderMap.has(b.id))
    .sort((a, b) => (orderMap.get(a.id) ?? 0) - (orderMap.get(b.id) ?? 0));
}
