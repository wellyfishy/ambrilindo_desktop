// Kumite Beregu (Team Kumite) tiebreaking and scoreboard result banner evaluation.
//
// Resolution order when bouts are exhausted (or empty):
// 1. No bouts at all (totalBouts === 0) → SERI ("no_bouts")
// 2. Bout wins (team_aka_score vs team_ao_score) → higher wins ("wins")
// 3. Tied bout wins (e.g. after Hikiwake) → accumulated small scores / total points
//    (team_aka_points vs team_ao_points) → higher small score ("small_score")
// 4. Tied bout wins AND tied small scores → SERI ("draw")

import type { TeamMatchInfo } from "$lib/types";

export type TeamOutcomeReason = "wins" | "small_score" | "draw" | "no_bouts";

export interface TeamOutcome {
  totalBouts: number;
  finishedBouts: number;
  unplayedBouts: number[];
  /** True when there are no bouts at all or every bout has been completed */
  isExhausted: boolean;
  akaWins: number;
  aoWins: number;
  draws: number;
  akaSmallScore: number;
  aoSmallScore: number;
  /** "1" = AKA wins, "2" = AO wins, "3" = Seri (draw or 0 bouts) */
  winner: "1" | "2" | "3";
  reason: TeamOutcomeReason;
}

export interface TeamResultBannerPayload {
  winner: "1" | "2" | "3";
  reason: TeamOutcomeReason;
  akaName: string;
  aoName: string;
  akaUtusan: string;
  aoUtusan: string;
  akaLogo: string | null;
  aoLogo: string | null;
  akaWins: number;
  aoWins: number;
  draws: number;
  akaPoints: number;
  aoPoints: number;
  finishedBouts: number;
  totalBouts: number;
}

export type TeamMatchScoreSource = Pick<
  TeamMatchInfo,
  "bouts" | "team_aka_score" | "team_ao_score" | "team_draw_count" | "team_aka_points" | "team_ao_points"
>;

export function evaluateTeamOutcome(info: TeamMatchScoreSource): TeamOutcome {
  const bouts = info.bouts ?? [];
  const totalBouts = bouts.length;
  const unplayedBouts = bouts.filter((b) => !b.selesai).map((b) => b.round);
  const finishedBouts = totalBouts - unplayedBouts.length;
  const isExhausted = totalBouts === 0 || unplayedBouts.length === 0;

  const akaWins = Number(info.team_aka_score) || 0;
  const aoWins = Number(info.team_ao_score) || 0;
  const draws = Number(info.team_draw_count) || 0;
  const akaSmallScore = Number(info.team_aka_points) || 0;
  const aoSmallScore = Number(info.team_ao_points) || 0;

  if (totalBouts === 0) {
    return {
      totalBouts: 0,
      finishedBouts: 0,
      unplayedBouts: [],
      isExhausted: true,
      akaWins: 0,
      aoWins: 0,
      draws: 0,
      akaSmallScore: 0,
      aoSmallScore: 0,
      winner: "3",
      reason: "no_bouts",
    };
  }

  let winner: "1" | "2" | "3";
  let reason: TeamOutcomeReason;

  if (akaWins > aoWins) {
    winner = "1";
    reason = "wins";
  } else if (aoWins > akaWins) {
    winner = "2";
    reason = "wins";
  } else if (akaSmallScore > aoSmallScore) {
    winner = "1";
    reason = "small_score";
  } else if (aoSmallScore > akaSmallScore) {
    winner = "2";
    reason = "small_score";
  } else {
    winner = "3";
    reason = "draw";
  }

  return {
    totalBouts,
    finishedBouts,
    unplayedBouts,
    isExhausted,
    akaWins,
    aoWins,
    draws,
    akaSmallScore,
    aoSmallScore,
    winner,
    reason,
  };
}
