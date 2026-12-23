import type { DatabaseSummary, EventItem } from "./types";

/** What this laptop was last used for, so the landing page can offer it again in one click. */
export interface LastSession {
  mode: "host" | "client";
  /** Missing in sessions saved before the event was remembered. */
  eventId?: number;
  eventName?: string;
  /** Host: the database the event belongs to (ids repeat across databases). */
  dbPath?: string;
  /** Client: the main laptop that was joined. */
  hostUrl?: string;
  at: number;
}

const LAST_SESSION_KEY = "ambrilindo_last_session";
const HOST_IP_KEY = "ambrilindo_host_ip";

export function readLastSession(): LastSession | null {
  try {
    const val = JSON.parse(localStorage.getItem(LAST_SESSION_KEY) || "null") as LastSession | null;
    return val && (val.mode === "host" || val.mode === "client") ? val : null;
  } catch {
    return null;
  }
}

export function saveLastSession(session: Omit<LastSession, "at">) {
  try {
    localStorage.setItem(LAST_SESSION_KEY, JSON.stringify({ ...session, at: Date.now() }));
  } catch {
    // Storage unavailable: the shortcut is just skipped.
  }
}

/** Windows gives the same file as `\\?\D:\x\db.sqlite3` or `D:\x\db.sqlite3`. */
function samePath(a?: string, b?: string): boolean {
  const clean = (p?: string) => (p || "").replace(/^\\\\\?\\/, "").replace(/\\/g, "/").toLowerCase();
  return !!a && !!b && clean(a) === clean(b);
}

/** The event last open on this laptop, if it still exists in the database now open. */
export function lastHostEvent(session: LastSession | null, db: DatabaseSummary | null): EventItem | null {
  if (session?.mode !== "host" || !session.eventId || !db || !samePath(session.dbPath, db.db_path)) return null;
  return db.events.find((e) => e.id === session.eventId) ?? null;
}

/** Address chosen for the QR code in Pengaturan; null = pick it automatically. */
export function readHostIp(): string | null {
  try {
    return localStorage.getItem(HOST_IP_KEY) || null;
  } catch {
    return null;
  }
}

export function saveHostIp(ip: string | null) {
  try {
    if (ip) localStorage.setItem(HOST_IP_KEY, ip);
    else localStorage.removeItem(HOST_IP_KEY);
  } catch {}
}

/** "192.168.1.5", "192.168.1.5:8000" or a full URL, as typed by a person, to a host URL. */
export function hostUrlFrom(typed: string): string {
  let url = typed.trim().replace(/\/+$/, "");
  if (!url) return "";
  if (!/^https?:\/\//i.test(url)) url = `http://${url}`;
  return /:\d+$/.test(url) ? url : `${url}:8000`;
}

export function hostIpOf(url?: string): string {
  return (url || "").replace(/^https?:\/\//i, "").replace(/[:/].*$/, "");
}
