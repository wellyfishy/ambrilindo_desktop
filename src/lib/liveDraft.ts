/**
 * Draft of a running bout's live score (points, penalties, senshu, VR, timer, kata, judges),
 * kept in this computer's localStorage on every change. A bout's result only reaches the DB on
 * "Simpan", so a control panel closed by accident or an app crash used to lose the running score:
 * reopening the bout restores the draft instead. Cleared once the bout is saved.
 */

export interface LiveDraft {
  savedAt: number;
  akaScore: number;
  aoScore: number;
  /** Missing in drafts written by an older version */
  akaTechniques?: number[];
  aoTechniques?: number[];
  akaSenshu: boolean;
  aoSenshu: boolean;
  akaPenalties: Record<string, boolean>;
  aoPenalties: Record<string, boolean>;
  hasVr1: boolean;
  hasVr2: boolean;
  isHantei: boolean;
  matchWinner: string;
  timerMs: number;
  kataAkaName: string;
  kataAoName: string;
  akaJudgeScores: string[];
  aoJudgeScores: string[];
  boardAkaScore: number;
  boardAoScore: number;
  isScorePublished: boolean;
  manualFlags: { aka: number; ao: number } | null;
  winReason?: string;
}

const PREFIX = "ambrilindo.liveDraft.";
/** A draft older than this is from another day: not restored. */
const MAX_AGE_MS = 12 * 60 * 60 * 1000;
/** Timer-only changes are written at most this often (a point or penalty is written at once). */
const TIMER_WRITE_MS = 1000;

let lastKey = "";
let lastBody = "";
let lastWrite = 0;
let dbScope = "default";

/** Scope localStorage drafts to the currently mounted database so switching DBs never restores another tournament's scores. */
export function setDraftDbScope(dbPathOrId: string | null | undefined): void {
  const clean = (dbPathOrId || "default").trim();
  // Stable short hash (djb2) so paths stay compact inside storage keys
  let h = 5381;
  for (let i = 0; i < clean.length; i++) {
    h = ((h << 5) + h + clean.charCodeAt(i)) >>> 0;
  }
  dbScope = clean === "default" ? "default" : h.toString(36);
  try {
    sessionStorage.setItem("ambrilindo_db_scope", dbScope);
  } catch {}
  lastKey = "";
  lastBody = "";
  lastWrite = 0;
}

function activeScope(): string {
  if (dbScope !== "default") return dbScope;
  try {
    return sessionStorage.getItem("ambrilindo_db_scope") || "default";
  } catch {
    return "default";
  }
}

function key(matchId: number | string): string {
  return `${PREFIX}${activeScope()}.${matchId}`;
}

export function saveLiveDraft(
  matchId: number | string,
  draft: Omit<LiveDraft, "savedAt">,
  force = false
): void {
  if (typeof matchId === "number" && (!matchId || matchId <= 0)) return;
  if (typeof matchId === "string" && !matchId.trim()) return;
  const { timerMs, ...rest } = draft;
  const body = JSON.stringify(rest);
  const now = Date.now();
  const k = key(matchId);
  if (!force && k === lastKey && body === lastBody && now - lastWrite < TIMER_WRITE_MS) return;
  try {
    localStorage.setItem(k, JSON.stringify({ ...draft, timerMs, savedAt: now }));
    lastKey = k;
    lastBody = body;
    lastWrite = now;
  } catch {
    // storage full or blocked: scoring goes on without a draft
  }
}

export function loadLiveDraft(matchId: number | string): LiveDraft | null {
  if (typeof matchId === "number" && (!matchId || matchId <= 0)) return null;
  if (typeof matchId === "string" && !matchId.trim()) return null;
  try {
    const raw = localStorage.getItem(key(matchId));
    if (!raw) return null;
    const d = JSON.parse(raw) as LiveDraft;
    if (!d || typeof d.savedAt !== "number" || Date.now() - d.savedAt > MAX_AGE_MS) {
      localStorage.removeItem(key(matchId));
      return null;
    }
    return d;
  } catch {
    return null;
  }
}

export function clearLiveDraft(matchId: number | string): void {
  if (typeof matchId === "number" && (!matchId || matchId <= 0)) return;
  if (typeof matchId === "string" && !matchId.trim()) return;
  try {
    localStorage.removeItem(key(matchId));
  } catch {
    // ignore
  }
  if (lastKey === key(matchId)) {
    lastKey = "";
    lastBody = "";
  }
}

/** True when the draft holds anything beyond a fresh, untouched bout. */
export function draftHasProgress(
  d: LiveDraft,
  fullTimerMs: number,
  initialVr?: { vr1: boolean; vr2: boolean }
): boolean {
  const pen = (p: Record<string, boolean>) => Object.values(p || {}).some(Boolean);
  const vrChanged = initialVr ? d.hasVr1 !== initialVr.vr1 || d.hasVr2 !== initialVr.vr2 : false;
  return (
    d.akaScore !== 0 ||
    d.aoScore !== 0 ||
    d.akaSenshu ||
    d.aoSenshu ||
    pen(d.akaPenalties) ||
    pen(d.aoPenalties) ||
    d.isHantei ||
    !!d.matchWinner ||
    !!(d.kataAkaName || "").trim() ||
    !!(d.kataAoName || "").trim() ||
    d.boardAkaScore !== 0 ||
    d.boardAoScore !== 0 ||
    d.isScorePublished ||
    d.manualFlags !== null ||
    vrChanged ||
    d.timerMs !== fullTimerMs ||
    [...(d.akaJudgeScores || []), ...(d.aoJudgeScores || [])].some((s) => (s || "").trim() !== "")
  );
}
