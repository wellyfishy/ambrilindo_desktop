// Kumite judge sticks (mouse) scoring, computed entirely on the operator's laptop.
//
// Each of the 4 judges holds a controller whose buttons are mapped (by the
// mouse-to-keyboard tool) to the letters a–x. The control panel window receives
// those keystrokes; nothing goes to the server except the resulting banner.
// Ported from Ambrilindo Local `backend/static/mouse.js`.

import { t } from "$lib/i18n.svelte";
import type { StickLogEntry, StickLogMode } from "$lib/types";

export type Side = "aka" | "ao";
export type Level = 1 | 2 | 3;
export type { StickLogMode };

export interface StickKey {
  judge: 1 | 2 | 3 | 4;
  side: Side;
  level: Level;
}

/** Letter → judge / corner / point value (same layout as Ambrilindo Local) */
export const KEY_MAP: Record<string, StickKey> = {
  a: { judge: 1, side: "aka", level: 1 }, b: { judge: 1, side: "aka", level: 2 }, c: { judge: 1, side: "aka", level: 3 },
  d: { judge: 1, side: "ao", level: 1 }, e: { judge: 1, side: "ao", level: 2 }, f: { judge: 1, side: "ao", level: 3 },
  g: { judge: 2, side: "aka", level: 1 }, h: { judge: 2, side: "aka", level: 2 }, i: { judge: 2, side: "aka", level: 3 },
  j: { judge: 2, side: "ao", level: 1 }, k: { judge: 2, side: "ao", level: 2 }, l: { judge: 2, side: "ao", level: 3 },
  n: { judge: 3, side: "aka", level: 1 }, m: { judge: 3, side: "aka", level: 2 }, o: { judge: 3, side: "aka", level: 3 },
  p: { judge: 3, side: "ao", level: 1 }, q: { judge: 3, side: "ao", level: 2 }, r: { judge: 3, side: "ao", level: 3 },
  s: { judge: 4, side: "aka", level: 1 }, t: { judge: 4, side: "aka", level: 2 }, u: { judge: 4, side: "aka", level: 3 },
  v: { judge: 4, side: "ao", level: 1 }, w: { judge: 4, side: "ao", level: 2 }, x: { judge: 4, side: "ao", level: 3 },
};

/** Letters per judge in display order: AKA 1,2,3 then AO 1,2,3 */
export const JUDGE_KEYS: string[][] = [
  ["a", "b", "c", "d", "e", "f"],
  ["g", "h", "i", "j", "k", "l"],
  ["n", "m", "o", "p", "q", "r"],
  ["s", "t", "u", "v", "w", "x"],
];

export const LEVEL_LABEL: Record<Level, [string, string]> = {
  1: ["1 - POINT", "YUKO"],
  2: ["2 - POINT", "WAZA-ARI"],
  3: ["3 - POINT", "IPPON"],
};

export const LEVEL_SHORT: Record<Level, string> = { 1: "YUKO", 2: "WAZA", 3: "IPPON" };

/** How long one press counts (ms) */
export const VOTE_TTL_MS = 3000;
/** Gap after which the next press starts a new exchange (ms) */
export const INCIDENT_GAP_MS = 4000;

/**
 * Point awarded to one corner from the levels its judges pressed (WKF Kumite Art. 6).
 * - At least 2 judges must signal for this corner.
 * - The highest level supported by at least 2 judges (pressing that level or higher) wins:
 *   (3, 3) → 3 (Ippon), (2, 3) → 2 (Waza-ari), (1, 2, 3) → 2 (Waza-ari),
 *   (1, 3) → 1 (Yuko), (1, 2) → 1 (Yuko), (1, 1, 3) → 1 (Yuko).
 * - A single judge gives nothing.
 */
export function evaluateSide(levels: number[]): 0 | Level {
  if (levels.length < 2) return 0;
  for (const lv of [3, 2, 1] as Level[]) {
    if (levels.filter((l) => l >= lv).length >= 2) return lv;
  }
  return 0;
}

export interface SideResult {
  level: 0 | Level;
  /** number of judges who pressed for this corner */
  judges: number;
}

export interface StickState {
  /** Active vote per judge (index 0 = J1), null when none */
  votes: ({ side: Side; level: Level; key: string } | null)[];
  aka: SideResult;
  ao: SideResult;
  /** Hantei tally: judges currently voting for each corner */
  hantei: { aka: number; ao: number };
  /** true when this update comes from a vote expiring, not from a press */
  isDecay: boolean;
  /** Increments when a press arrives after INCIDENT_GAP_MS of silence */
  incidentId: number;
  /** Letter of the press that caused this update (null on decay) */
  lastKey: string | null;
}

/** One exchange (or test press) in the monitor's history */
export interface StickHistoryRow {
  /** Unique row key across sessions, Uji Stick presses, and DB reloads */
  uid: string;
  incidentId: number;
  time: string;
  wallTime?: string;
  mode: StickLogMode;
  votes: StickState["votes"];
  result: string;
  tone: "aka" | "ao" | "seri" | "none";
  /** True when recorded during Hantei mode (so toggling Hantei later doesn't alter past labels) */
  isHantei?: boolean;
  /** The specific judge press that triggered this record */
  lastPress?: StickKey & { key: string } | null;
}

export interface ClassifiedStickEvent {
  mode: StickLogMode;
  votes: StickState["votes"];
  result: string;
  tone: StickHistoryRow["tone"];
  isHantei: boolean;
  lastPress: (StickKey & { key: string }) | null;
}

/**
 * Classifies any non-decay stick state into a history entry.
 * Always captures:
 * - Uji Stick presses (`checkMode === true`)
 * - Hantei votes (`isHantei === true`)
 * - Live match (`timerRunning === true`) & YAME (`timerRunning === false`) presses,
 *   including single-judge non-scoring presses (`1 JURI`).
 */
export function classifyStickEvent(
  state: StickState,
  opts: { checkMode?: boolean; isHantei?: boolean; timerRunning?: boolean } = {}
): ClassifiedStickEvent | null {
  if (state.isDecay) return null;

  const key = state.lastKey ? state.lastKey.toLowerCase() : null;
  const info = key ? KEY_MAP[key] ?? null : null;
  const lastPress = info && key ? { ...info, key } : null;

  if (opts.checkMode) {
    if (!lastPress) return null;
    const singleVotes: StickState["votes"] = [null, null, null, null];
    singleVotes[lastPress.judge - 1] = {
      side: lastPress.side,
      level: lastPress.level,
      key: lastPress.key,
    };
    const sideLabel = lastPress.side === "aka" ? "AKA" : "AO";
    return {
      mode: "check",
      votes: singleVotes,
      result: t("UJI · J{judge} {corner} {level}", { judge: lastPress.judge, corner: sideLabel, level: LEVEL_SHORT[lastPress.level] }),
      tone: lastPress.side,
      isHantei: false,
      lastPress,
    };
  }

  if (opts.isHantei) {
    const { aka, ao } = state.hantei;
    if (aka + ao === 0) return null;
    const tone: StickHistoryRow["tone"] = aka > ao ? "aka" : ao > aka ? "ao" : "seri";
    const result =
      aka > ao
        ? `HANTEI AKA ${aka}–${ao}`
        : ao > aka
          ? `HANTEI AO ${ao}–${aka}`
          : t("HANTEI SERI {aka}–{ao}", { aka, ao });
    return {
      mode: "hantei",
      votes: state.votes,
      result,
      tone,
      isHantei: true,
      lastPress,
    };
  }

  const voted = state.votes.filter(Boolean).length;
  if (voted === 0) return null;

  const mode: StickLogMode = opts.timerRunning ? "match" : "yame";
  const akaLv = state.aka.level;
  const aoLv = state.ao.level;
  if (akaLv || aoLv) {
    const parts = [
      akaLv ? `AKA ${LEVEL_SHORT[akaLv]}` : "",
      aoLv ? `AO ${LEVEL_SHORT[aoLv]}` : "",
    ].filter(Boolean);
    return {
      mode,
      votes: state.votes,
      result: parts.join(" / "),
      tone: akaLv && aoLv ? "seri" : akaLv ? "aka" : "ao",
      isHantei: false,
      lastPress,
    };
  }

  if (voted === 1) {
    return {
      mode,
      votes: state.votes,
      result: t("1 JURI"),
      tone: "none",
      isHantei: false,
      lastPress,
    };
  }

  return {
    mode,
    votes: state.votes,
    result: t("BERBEDA"),
    tone: "none",
    isHantei: false,
    lastPress,
  };
}

/**
 * Reconstructs Monitor Juri history rows (newest first) from persisted SQLite `ambrilindo_stick_log` rows.
 * - Uji Stick (`check`) entries stay one row per keypress.
 * - Match / YAME / Hantei entries collapse by `(session_id, incident_id, mode)` keeping the newest snapshot
 *   of each exchange, while every raw keypress remains preserved in SQLite.
 */
export function rowsFromStickLogs(entries: StickLogEntry[]): StickHistoryRow[] {
  const rows: StickHistoryRow[] = [];
  const seenExchange = new Set<string>();

  for (const e of entries) {
    const mode: StickLogMode =
      e.mode === "check" || e.mode === "hantei" || e.mode === "yame" ? e.mode : "match";
    const key = mode === "check" ? `check:${e.id}` : `${e.session_id}:${e.incident_id}:${mode}`;
    if (seenExchange.has(key)) continue;
    seenExchange.add(key);

    let votes: StickState["votes"] = [null, null, null, null];
    try {
      const parsed = JSON.parse(e.votes_json);
      if (Array.isArray(parsed) && parsed.length === 4) {
        votes = parsed.map((v) =>
          v && (v.side === "aka" || v.side === "ao") && [1, 2, 3].includes(Number(v.level))
            ? { side: v.side, level: Number(v.level) as Level, key: String(v.key || "") }
            : null
        );
      }
    } catch {}

    const tone: StickHistoryRow["tone"] =
      e.tone === "aka" || e.tone === "ao" || e.tone === "seri" ? e.tone : "none";
    const judge = [1, 2, 3, 4].includes(e.judge) ? (e.judge as 1 | 2 | 3 | 4) : 1;
    const level = [1, 2, 3].includes(e.level) ? (e.level as Level) : 1;
    const side: Side = e.side === "ao" ? "ao" : "aka";

    rows.push({
      uid: `db-${e.id}`,
      incidentId: e.incident_id,
      time: e.match_clock || "00:00.00",
      wallTime: e.wall_time || undefined,
      mode,
      votes,
      result: e.result || "-",
      tone,
      isHantei: mode === "hantei",
      lastPress: { judge, side, level, key: e.key_char || "" },
    });
  }

  return rows;
}

export class StickTracker {
  private votes: ({ side: Side; level: Level; key: string; expiresAt: number } | null)[] = [null, null, null, null];
  private timer: ReturnType<typeof setTimeout> | null = null;
  private lastPressAt = 0;
  private incidentId = 0;
  /** Hantei: votes stay until reset instead of expiring after VOTE_TTL_MS */
  private hold = false;

  constructor(private onChange: (state: StickState) => void) {}

  /** Feed one keystroke. Returns false when the letter is not a judge button. */
  press(rawKey: string): boolean {
    const key = rawKey.toLowerCase();
    const info = KEY_MAP[key];
    if (!info) return false;
    const now = Date.now();
    if (now - this.lastPressAt > INCIDENT_GAP_MS) this.incidentId += 1;
    this.lastPressAt = now;
    // One active vote per judge: a new press replaces the judge's previous one
    this.votes[info.judge - 1] = {
      side: info.side,
      level: info.level,
      key,
      expiresAt: this.hold ? Number.POSITIVE_INFINITY : now + VOTE_TTL_MS,
    };
    this.emit(false, key);
    this.schedule();
    return true;
  }

  /** Hantei mode: each judge's last vote is kept (no expiry) until reset() */
  setHold(on: boolean) {
    if (this.hold === on) return;
    this.hold = on;
    this.reset();
  }

  reset(silent = false) {
    this.votes = [null, null, null, null];
    if (this.timer) clearTimeout(this.timer);
    this.timer = null;
    this.lastPressAt = 0;
    if (!silent) {
      this.emit(true, null);
    }
  }

  dispose() {
    this.reset(true);
  }

  private schedule() {
    if (this.timer) clearTimeout(this.timer);
    this.timer = null;
    const pending = this.votes.filter((v) => v !== null && Number.isFinite(v.expiresAt)).map((v) => v!.expiresAt);
    if (pending.length === 0) return;
    const wait = Math.max(10, Math.min(...pending) - Date.now());
    this.timer = setTimeout(() => {
      this.timer = null;
      const now = Date.now();
      this.votes = this.votes.map((v) => (v && v.expiresAt <= now ? null : v));
      this.emit(true, null);
      this.schedule();
    }, wait);
  }

  private emit(isDecay: boolean, lastKey: string | null) {
    const akaLevels: number[] = [];
    const aoLevels: number[] = [];
    for (const v of this.votes) {
      if (!v) continue;
      (v.side === "aka" ? akaLevels : aoLevels).push(v.level);
    }
    this.onChange({
      votes: this.votes.map((v) => (v ? { side: v.side, level: v.level, key: v.key } : null)),
      aka: { level: evaluateSide(akaLevels), judges: akaLevels.length },
      ao: { level: evaluateSide(aoLevels), judges: aoLevels.length },
      hantei: { aka: akaLevels.length, ao: aoLevels.length },
      isDecay,
      incidentId: this.incidentId,
      lastKey,
    });
  }
}
