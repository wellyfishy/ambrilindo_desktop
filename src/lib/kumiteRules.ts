/** Who won a kumite bout by the rules, as far as the score, penalties and clock can tell. */

export const KUMITE_MAX_LEAD = 8;

export type KumiteWinReason = "hansoku" | "8_point" | "score" | "senshu";

export interface KumiteDecision {
  /** "1" AKA, "2" AO (same values as `pemenang` in the database) */
  winner: "1" | "2";
  reason: KumiteWinReason;
}

export interface KumiteBoutState {
  akaScore: number;
  aoScore: number;
  akaHansoku: boolean;
  aoHansoku: boolean;
  akaSenshu: boolean;
  aoSenshu: boolean;
  /** The clock ran out: the higher score wins, senshu decides a tie */
  timeUp: boolean;
}

/**
 * Hansoku beats the score: the disqualified corner loses even with an 8-point lead.
 * Null = the rules do not decide it (bout still going, a tie without senshu, or both
 * corners disqualified): hantei, hikiwake or the referee does.
 */
export function decideKumite(s: KumiteBoutState): KumiteDecision | null {
  if (s.akaHansoku && s.aoHansoku) return null;
  if (s.akaHansoku) return { winner: "2", reason: "hansoku" };
  if (s.aoHansoku) return { winner: "1", reason: "hansoku" };

  const lead = s.akaScore - s.aoScore;
  if (Math.abs(lead) >= KUMITE_MAX_LEAD) return { winner: lead > 0 ? "1" : "2", reason: "8_point" };

  if (!s.timeUp) return null;
  if (lead !== 0) return { winner: lead > 0 ? "1" : "2", reason: "score" };
  if (s.akaSenshu !== s.aoSenshu) return { winner: s.akaSenshu ? "1" : "2", reason: "senshu" };
  return null;
}

export const HANTEI_JUDGES = 4;

/** Every way the 4 judges' flags can fall, from all AO to all AKA */
export const HANTEI_SPLITS = Array.from({ length: HANTEI_JUDGES + 1 }, (_, aka) => ({
  aka,
  ao: HANTEI_JUDGES - aka,
}));

/** Null = a tie: the referee chooses */
export function hanteiWinnerOf(aka: number, ao: number): "1" | "2" | null {
  return aka === ao ? null : aka > ao ? "1" : "2";
}

/** "KIKEN" / "SHIKKAKU" when this corner ("1" AKA, "2" AO) lost the finished bout that way, else "" */
export function forfeitLabel(
  m: { selesai?: boolean; pemenang?: string | null; win_reason?: string | null },
  corner: "1" | "2"
): "KIKEN" | "SHIKKAKU" | "" {
  if (!m.selesai || m.pemenang !== (corner === "1" ? "2" : "1")) return "";
  return m.win_reason === "kiken" ? "KIKEN" : m.win_reason === "shikkaku" ? "SHIKKAKU" : "";
}
