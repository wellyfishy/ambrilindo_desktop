import { describe, expect, it } from "vitest";
import { computeWkfDropTotal, evaluateKataJudges } from "../kataScoring";

describe("kataScoring WKF drop-high/low & tiebreaker", () => {
  it("drops 1 high and 1 low for 5 judges", () => {
    const res = computeWkfDropTotal([7.0, 8.5, 8.0, 8.2, 7.8], 5);
    expect(res?.drop).toBe(1);
    expect(res?.total).toBe(24.0); // 7.8 + 8.0 + 8.2
  });

  it("drops 2 high and 2 low for 7 judges", () => {
    const res = computeWkfDropTotal([7.1, 7.5, 8.0, 8.1, 8.2, 8.9, 9.0], 7);
    expect(res?.drop).toBe(2);
    expect(res?.total).toBe(24.3); // 8.0 + 8.1 + 8.2
  });

  it("breaks a 2-2 flag tie using dropped total", () => {
    // J1: AKA 8.4 > AO 8.0 (AKA), J2: AKA 8.2 > AO 8.1 (AKA),
    // J3: AKA 7.8 < AO 8.3 (AO), J4: AKA 7.9 < AO 8.4 (AO), J5: 8.0 == 8.0 (SERI)
    // Flags: 2-2.
    // AKA sorted: [7.8, 7.9, 8.0, 8.2, 8.4] -> mid sum = 7.9 + 8.0 + 8.2 = 24.1
    // AO  sorted: [8.0, 8.1, 8.3, 8.4, 8.0] -> [8.0, 8.0, 8.1, 8.3, 8.4] -> mid sum = 8.0 + 8.1 + 8.3 = 24.4
    const res = evaluateKataJudges(
      ["8.4", "8.2", "7.8", "7.9", "8.0"],
      ["8.0", "8.1", "8.3", "8.4", "8.0"],
      5
    );
    expect(res.akaPoints).toBe(2);
    expect(res.aoPoints).toBe(2);
    expect(res.akaTotal).toBe(24.1);
    expect(res.aoTotal).toBe(24.4);
    expect(res.tiebreakerUsed).toBe(true);
    expect(res.tiebreakerReason).toBe("total");
    expect(res.winner).toBe("2");
  });

  it("breaks an identical dropped total by adding back lowest then highest dropped score", () => {
    // Same middle 3 [8.0, 8.0, 8.0] = 24.0, flags 2-2 (J5 tied), AKA has higher low dropped score (7.9 vs 7.5)
    const minTie = evaluateKataJudges(
      ["8.5", "8.0", "7.9", "8.0", "8.0"],
      ["8.0", "7.5", "8.0", "8.5", "8.0"],
      5
    );
    expect(minTie.akaPoints).toBe(2);
    expect(minTie.aoPoints).toBe(2);
    expect(minTie.akaTotal).toBe(24.0);
    expect(minTie.aoTotal).toBe(24.0);
    expect(minTie.tiebreakerReason).toBe("min1");
    expect(minTie.winner).toBe("1");

    // Same middle 3 and same low dropped (7.8), AO has higher max dropped score (8.9 vs 8.6)
    const maxTie = evaluateKataJudges(
      ["8.6", "8.0", "7.8", "8.0", "8.0"],
      ["8.0", "8.9", "7.8", "8.0", "8.0"],
      5
    );
    expect(maxTie.akaPoints).toBe(1);
    expect(maxTie.aoPoints).toBe(1);
    expect(maxTie.tiebreakerReason).toBe("max1");
    expect(maxTie.winner).toBe("2");
  });
});
