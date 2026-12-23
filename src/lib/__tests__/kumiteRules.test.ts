import { describe, expect, it } from "vitest";
import { decideKumite, hanteiWinnerOf, HANTEI_SPLITS, forfeitLabel, type KumiteBoutState } from "../kumiteRules";

const bout = (s: Partial<KumiteBoutState> = {}): KumiteBoutState => ({
  akaScore: 0,
  aoScore: 0,
  akaHansoku: false,
  aoHansoku: false,
  akaSenshu: false,
  aoSenshu: false,
  timeUp: false,
  ...s,
});

describe("decideKumite", () => {
  it("gives the bout to the corner that is 8 points ahead", () => {
    expect(decideKumite(bout({ akaScore: 8 }))).toEqual({ winner: "1", reason: "8_point" });
    expect(decideKumite(bout({ akaScore: 1, aoScore: 10 }))).toEqual({ winner: "2", reason: "8_point" });
    expect(decideKumite(bout({ akaScore: 7 }))).toBeNull();
  });

  it("lets hansoku beat an 8-point lead", () => {
    expect(decideKumite(bout({ akaScore: 8, akaHansoku: true }))).toEqual({ winner: "2", reason: "hansoku" });
    expect(decideKumite(bout({ aoScore: 9, aoHansoku: true, timeUp: true }))).toEqual({ winner: "1", reason: "hansoku" });
  });

  it("decides nothing when both corners are disqualified", () => {
    expect(decideKumite(bout({ akaScore: 9, akaHansoku: true, aoHansoku: true, timeUp: true }))).toBeNull();
  });

  it("uses score, then senshu, only once the time is up", () => {
    expect(decideKumite(bout({ akaScore: 3, aoScore: 2 }))).toBeNull();
    expect(decideKumite(bout({ akaScore: 3, aoScore: 2, timeUp: true }))).toEqual({ winner: "1", reason: "score" });
    // A higher score beats the other corner's senshu
    expect(decideKumite(bout({ akaScore: 2, aoScore: 3, akaSenshu: true, timeUp: true }))).toEqual({ winner: "2", reason: "score" });
    expect(decideKumite(bout({ akaScore: 2, aoScore: 2, aoSenshu: true, timeUp: true }))).toEqual({ winner: "2", reason: "senshu" });
    expect(decideKumite(bout({ akaScore: 2, aoScore: 2, timeUp: true }))).toBeNull();
  });
});

describe("hantei flags", () => {
  it("offers every split of the 4 flags, from all AO to all AKA", () => {
    expect(HANTEI_SPLITS.map((s) => `${s.ao}-${s.aka}`)).toEqual(["4-0", "3-1", "2-2", "1-3", "0-4"]);
  });

  it("gives the majority the win and leaves 2-2 to the referee", () => {
    expect(HANTEI_SPLITS.map((s) => hanteiWinnerOf(s.aka, s.ao))).toEqual(["2", "2", null, "1", "1"]);
  });
});

describe("forfeitLabel", () => {
  it("marks only the corner that forfeited a finished bout", () => {
    const m = { selesai: true, pemenang: "2", win_reason: "kiken" };
    expect([forfeitLabel(m, "1"), forfeitLabel(m, "2")]).toEqual(["KIKEN", ""]);
    expect(forfeitLabel({ ...m, pemenang: "1", win_reason: "shikkaku" }, "2")).toBe("SHIKKAKU");
    expect(forfeitLabel({ ...m, selesai: false }, "1")).toBe("");
    expect(forfeitLabel({ ...m, win_reason: "hansoku" }, "1")).toBe("");
  });
});
