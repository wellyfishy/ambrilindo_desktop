export type AdminLogSide = "aka" | "ao" | "neutral";

export interface AdminScoreLogEntry {
  id: string;
  matchClock: string;
  wallTime: string;
  side: AdminLogSide;
  action: string;
  snapshot: string;
}

const MAX_ADMIN_HISTORY = 200;
const STORAGE_PREFIX = "ambrilindo.adminScoreHistory.v1.";

function storageKey(matchId: number): string {
  return `${STORAGE_PREFIX}${matchId > 0 ? matchId : "adhoc"}`;
}

export function formatWallClock(d: Date = new Date()): string {
  return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}:${String(d.getSeconds()).padStart(2, "0")}`;
}

export function createAdminScoreEntry(params: {
  matchClock: string;
  side: AdminLogSide;
  action: string;
  snapshot: string;
  wallTime?: string;
  id?: string;
}): AdminScoreLogEntry {
  const id =
    params.id ??
    `adm-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`;
  return {
    id,
    matchClock: params.matchClock,
    wallTime: params.wallTime ?? formatWallClock(),
    side: params.side,
    action: params.action,
    snapshot: params.snapshot,
  };
}

export function appendAdminScoreEntry(
  list: AdminScoreLogEntry[],
  entry: AdminScoreLogEntry,
  max: number = MAX_ADMIN_HISTORY
): AdminScoreLogEntry[] {
  return [entry, ...list].slice(0, Math.max(1, max));
}

export function loadAdminScoreHistory(matchId: number): AdminScoreLogEntry[] {
  if (typeof window === "undefined" || !window.localStorage) return [];
  try {
    const raw = window.localStorage.getItem(storageKey(matchId));
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed
      .filter(
        (item): item is AdminScoreLogEntry =>
          !!item &&
          typeof item.id === "string" &&
          typeof item.matchClock === "string" &&
          typeof item.wallTime === "string" &&
          (item.side === "aka" || item.side === "ao" || item.side === "neutral") &&
          typeof item.action === "string" &&
          typeof item.snapshot === "string"
      )
      .slice(0, MAX_ADMIN_HISTORY);
  } catch {
    return [];
  }
}

export function saveAdminScoreHistory(matchId: number, entries: AdminScoreLogEntry[]): void {
  if (typeof window === "undefined" || !window.localStorage) return;
  try {
    window.localStorage.setItem(
      storageKey(matchId),
      JSON.stringify(entries.slice(0, MAX_ADMIN_HISTORY))
    );
  } catch {}
}

export function clearAdminScoreHistory(matchId: number): void {
  if (typeof window === "undefined" || !window.localStorage) return;
  try {
    window.localStorage.removeItem(storageKey(matchId));
  } catch {}
}
