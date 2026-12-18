import { describe, expect, it } from "vitest";
import { emptyView, mergeLiveState } from "../vrLink";

describe("vrLink mergeLiveState (Coach VR & Wasit VR sync)", () => {
  it("preserves vrEnabled and resets cardUsed/requests cleanly when Kumite Beregu moves from Partai 1 to Partai 2", () => {
    let view = emptyView(1);

    // Partai 1: VR enabled, AKA card got rejected (hangus)
    view = mergeLiveState(view, {
      matchId: 101,
      category: "KUMITE BEREGU PUTRA",
      round: "BABAK 1",
      matchNumber: 1,
      vrEnabled: true,
      isKata: false,
      isTeamMatch: true,
      activeBoutRound: 1,
      totalBouts: 3,
      aka: { name: "ATLET A1", contingent: "TIM A", score: 2, vr: true },
      ao: { name: "ATLET B1", contingent: "TIM B", score: 4, vr: false },
      vrChallenges: { aka: { side: "aka", status: "rejected", points: 2, timestamp: 1000 }, ao: null },
    });

    expect(view.vrEnabled).toBe(true);
    expect(view.aka.cardUsed).toBe(true);
    expect(view.ao.cardUsed).toBe(false);
    expect(view.activeBoutRound).toBe(1);
    expect(view.requests.aka?.status).toBe("rejected");

    // Partial close stub (if ever sent): MUST NOT corrupt vrEnabled or athlete names
    view = mergeLiveState(view, {
      tatami: 1,
      matchId: 101,
      isFinished: true,
      isClosed: true,
      isTimerRunning: false,
    });
    expect(view.vrEnabled).toBe(true);
    expect(view.aka.name).toBe("ATLET A1");

    // Partai 2 arrives: fresh VR cards on both corners, no open requests
    view = mergeLiveState(view, {
      matchId: 102,
      category: "KUMITE BEREGU PUTRA",
      round: "BABAK 1",
      matchNumber: 2,
      vrEnabled: true,
      isKata: false,
      isTeamMatch: true,
      activeBoutRound: 2,
      totalBouts: 3,
      aka: { name: "ATLET A2", contingent: "TIM A", score: 0, vr: false },
      ao: { name: "ATLET B2", contingent: "TIM B", score: 0, vr: false },
      vrChallenges: { aka: null, ao: null },
    });

    expect(view.matchId).toBe(102);
    expect(view.vrEnabled).toBe(true);
    expect(view.aka.cardUsed).toBe(false);
    expect(view.ao.cardUsed).toBe(false);
    expect(view.activeBoutRound).toBe(2);
    expect(view.totalBouts).toBe(3);
    expect(view.requests.aka).toBeNull();
    expect(view.requests.ao).toBeNull();
  });

  it("clears stale VR requests when matchId changes even if vrChallenges is omitted", () => {
    let view = emptyView(1);
    view = mergeLiveState(view, {
      matchId: 201,
      vrEnabled: true,
      aka: { name: "A", vr: false },
      ao: { name: "B", vr: false },
      vrChallenges: { aka: { side: "aka", status: "in_progress", points: 3, timestamp: 2000 }, ao: null },
    });
    expect(view.requests.aka?.status).toBe("in_progress");

    view = mergeLiveState(view, {
      matchId: 202,
      vrEnabled: true,
      aka: { name: "C", vr: false },
      ao: { name: "D", vr: false },
    });
    expect(view.matchId).toBe(202);
    expect(view.vrEnabled).toBe(true);
    expect(view.requests.aka).toBeNull();
    expect(view.requests.ao).toBeNull();
  });
});
