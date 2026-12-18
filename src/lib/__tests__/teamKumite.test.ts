import { describe, expect, it } from "vitest";
import { evaluateTeamOutcome, type TeamMatchScoreSource } from "../teamKumite";
import type { TeamBoutItem } from "../types";

function makeBout(round: number, selesai: boolean, pemenang: string | null = null, score1 = "0", score2 = "0"): TeamBoutItem {
  return {
    matchup_id: round,
    round,
    bout_id: 100 + round,
    atlet1_id: 1,
    atlet1_nama: `AKA ${round}`,
    atlet1_kontingen: "DOJO A",
    atlet2_id: 2,
    atlet2_nama: `AO ${round}`,
    atlet2_kontingen: "DOJO B",
    score1,
    score2,
    scorekecil1: null,
    scorekecil2: null,
    pemenang,
    selesai,
  };
}

describe("evaluateTeamOutcome (Kumite Beregu)", () => {
  it("decides clear winner by bout wins when all bouts are exhausted", () => {
    const info: TeamMatchScoreSource = {
      bouts: [
        makeBout(1, true, "1", "4", "1"),
        makeBout(2, true, "2", "1", "3"),
        makeBout(3, true, "1", "2", "0"),
      ],
      team_aka_score: 2,
      team_ao_score: 1,
      team_draw_count: 0,
      team_aka_points: 7,
      team_ao_points: 4,
    };
    const res = evaluateTeamOutcome(info);
    expect(res.isExhausted).toBe(true);
    expect(res.winner).toBe("1");
    expect(res.reason).toBe("wins");
    expect(res.finishedBouts).toBe(3);
    expect(res.totalBouts).toBe(3);
  });

  it("breaks a tie after Hikiwake using accumulated small scores (skor kecil)", () => {
    // P1: AKA wins 5-2, P2: Hikiwake 2-2, P3: AO wins 3-1 -> wins 1-1, small scores AKA 8 vs AO 7
    const info: TeamMatchScoreSource = {
      bouts: [
        makeBout(1, true, "1", "5", "2"),
        makeBout(2, true, "3", "2", "2"),
        makeBout(3, true, "2", "1", "3"),
      ],
      team_aka_score: 1,
      team_ao_score: 1,
      team_draw_count: 1,
      team_aka_points: 8,
      team_ao_points: 7,
    };
    const res = evaluateTeamOutcome(info);
    expect(res.isExhausted).toBe(true);
    expect(res.winner).toBe("1");
    expect(res.reason).toBe("small_score");
    expect(res.akaSmallScore).toBe(8);
    expect(res.aoSmallScore).toBe(7);
  });

  it("breaks a tie after Hikiwake in AO favor when AO has higher small score", () => {
    const info: TeamMatchScoreSource = {
      bouts: [
        makeBout(1, true, "1", "2", "1"),
        makeBout(2, true, "3", "1", "1"),
        makeBout(3, true, "2", "0", "5"),
      ],
      team_aka_score: 1,
      team_ao_score: 1,
      team_draw_count: 1,
      team_aka_points: 3,
      team_ao_points: 7,
    };
    const res = evaluateTeamOutcome(info);
    expect(res.isExhausted).toBe(true);
    expect(res.winner).toBe("2");
    expect(res.reason).toBe("small_score");
  });

  it("returns SERI (draw) when both wins and accumulated small scores are equal", () => {
    const info: TeamMatchScoreSource = {
      bouts: [
        makeBout(1, true, "1", "3", "1"),
        makeBout(2, true, "3", "2", "2"),
        makeBout(3, true, "2", "1", "3"),
      ],
      team_aka_score: 1,
      team_ao_score: 1,
      team_draw_count: 1,
      team_aka_points: 6,
      team_ao_points: 6,
    };
    const res = evaluateTeamOutcome(info);
    expect(res.isExhausted).toBe(true);
    expect(res.winner).toBe("3");
    expect(res.reason).toBe("draw");
  });

  it("returns SERI (no_bouts) when there are no bouts at all", () => {
    const info: TeamMatchScoreSource = {
      bouts: [],
      team_aka_score: 0,
      team_ao_score: 0,
      team_draw_count: 0,
      team_aka_points: 0,
      team_ao_points: 0,
    };
    const res = evaluateTeamOutcome(info);
    expect(res.isExhausted).toBe(true);
    expect(res.totalBouts).toBe(0);
    expect(res.winner).toBe("3");
    expect(res.reason).toBe("no_bouts");
  });

  it("marks isExhausted false while unplayed bouts remain", () => {
    const info: TeamMatchScoreSource = {
      bouts: [
        makeBout(1, true, "1", "3", "0"),
        makeBout(2, true, "1", "4", "1"),
        makeBout(3, false, null, "0", "0"),
      ],
      team_aka_score: 2,
      team_ao_score: 0,
      team_draw_count: 0,
      team_aka_points: 7,
      team_ao_points: 1,
    };
    const res = evaluateTeamOutcome(info);
    expect(res.isExhausted).toBe(false);
    expect(res.unplayedBouts).toEqual([3]);
    expect(res.winner).toBe("1");
  });
});
