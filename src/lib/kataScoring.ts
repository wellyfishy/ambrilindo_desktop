export interface KataJudgeDecision {
  winner: "aka" | "ao" | "seri" | "empty";
  scoreAka: number | null;
  scoreAo: number | null;
}

export type KataTiebreakerReason = "flags" | "total" | "min1" | "max1" | "min2" | "max2" | null;

export interface KataComparisonSummary {
  akaPoints: number;
  aoPoints: number;
  decisions: KataJudgeDecision[];
  akaTotal: number | null;
  aoTotal: number | null;
  winner: "1" | "2" | null;
  tiebreakerUsed: boolean;
  tiebreakerReason: KataTiebreakerReason;
}

function isValidKataScore(v: number): boolean {
  return !Number.isNaN(v) && ((v >= 5.0 && v <= 10.0) || v === 0);
}

function round1(v: number): number {
  return Math.round(v * 10) / 10;
}

/**
 * Computes WKF drop-high/low total for a complete set of judge scores:
 * - 3 judges: sum all 3 (drop 0)
 * - 5 judges: drop 1 high & 1 low, sum middle 3
 * - 7 judges: drop 2 high & 2 low, sum middle 3
 * Returns null until all `judgeCount` scores are valid numbers.
 */
export function computeWkfDropTotal(scores: (number | null)[], judgeCount: number): { total: number; sorted: number[]; drop: number } | null {
  if (scores.length < judgeCount) return null;
  const nums: number[] = [];
  for (let i = 0; i < judgeCount; i++) {
    const v = scores[i];
    if (v === null || !isValidKataScore(v)) return null;
    nums.push(v);
  }
  const sorted = [...nums].sort((a, b) => a - b);
  const drop = judgeCount >= 7 ? 2 : judgeCount >= 5 ? 1 : 0;
  const middle = sorted.slice(drop, sorted.length - drop);
  const sum = round1(middle.reduce((acc, n) => acc + n, 0));
  return { total: sum, sorted, drop };
}

/**
 * Evaluates comparative Kata judge scores (3, 5, or 7 judges) including WKF drop-high/low totals
 * and tiebreaker ladder when judge flags are tied.
 */
export function evaluateKataJudges(
  akaJudgeScores: string[],
  aoJudgeScores: string[],
  judgeCount: number
): KataComparisonSummary {
  let akaPoints = 0;
  let aoPoints = 0;
  const decisions: KataJudgeDecision[] = [];
  const akaParsed: (number | null)[] = [];
  const aoParsed: (number | null)[] = [];

  for (let i = 0; i < judgeCount; i++) {
    const rawAka = (akaJudgeScores[i] ?? "").trim();
    const rawAo = (aoJudgeScores[i] ?? "").trim();
    const vAka = rawAka !== "" ? parseFloat(rawAka) : NaN;
    const vAo = rawAo !== "" ? parseFloat(rawAo) : NaN;

    const hasAka = isValidKataScore(vAka);
    const hasAo = isValidKataScore(vAo);
    akaParsed.push(hasAka ? vAka : null);
    aoParsed.push(hasAo ? vAo : null);

    if (hasAka && hasAo) {
      if (vAka === 0 && vAo > 0) {
        aoPoints += 1;
        decisions.push({ winner: "ao", scoreAka: vAka, scoreAo: vAo });
      } else if (vAo === 0 && vAka > 0) {
        akaPoints += 1;
        decisions.push({ winner: "aka", scoreAka: vAka, scoreAo: vAo });
      } else if (vAka > vAo) {
        akaPoints += 1;
        decisions.push({ winner: "aka", scoreAka: vAka, scoreAo: vAo });
      } else if (vAo > vAka) {
        aoPoints += 1;
        decisions.push({ winner: "ao", scoreAka: vAka, scoreAo: vAo });
      } else {
        decisions.push({ winner: "seri", scoreAka: vAka, scoreAo: vAo });
      }
    } else if (hasAka && !hasAo) {
      decisions.push({ winner: "empty", scoreAka: vAka, scoreAo: null });
    } else if (!hasAka && hasAo) {
      decisions.push({ winner: "empty", scoreAka: null, scoreAo: vAo });
    } else {
      decisions.push({ winner: "empty", scoreAka: null, scoreAo: null });
    }
  }

  const akaDrop = computeWkfDropTotal(akaParsed, judgeCount);
  const aoDrop = computeWkfDropTotal(aoParsed, judgeCount);
  const akaTotal = akaDrop?.total ?? null;
  const aoTotal = aoDrop?.total ?? null;

  if (akaPoints > aoPoints) {
    return { akaPoints, aoPoints, decisions, akaTotal, aoTotal, winner: "1", tiebreakerUsed: false, tiebreakerReason: "flags" };
  }
  if (aoPoints > akaPoints) {
    return { akaPoints, aoPoints, decisions, akaTotal, aoTotal, winner: "2", tiebreakerUsed: false, tiebreakerReason: "flags" };
  }

  // Flags are tied: apply WKF drop-high/low total & dropped score tiebreakers when both sides are complete
  if (akaDrop && aoDrop) {
    if (akaDrop.total !== aoDrop.total) {
      return {
        akaPoints,
        aoPoints,
        decisions,
        akaTotal,
        aoTotal,
        winner: akaDrop.total > aoDrop.total ? "1" : "2",
        tiebreakerUsed: true,
        tiebreakerReason: "total",
      };
    }

    const drop = akaDrop.drop;
    const n = akaDrop.sorted.length;
    if (drop >= 1) {
      const aMin1 = akaDrop.sorted[drop - 1];
      const oMin1 = aoDrop.sorted[drop - 1];
      if (aMin1 !== oMin1) {
        return {
          akaPoints,
          aoPoints,
          decisions,
          akaTotal,
          aoTotal,
          winner: aMin1 > oMin1 ? "1" : "2",
          tiebreakerUsed: true,
          tiebreakerReason: "min1",
        };
      }
      const aMax1 = akaDrop.sorted[n - drop];
      const oMax1 = aoDrop.sorted[n - drop];
      if (aMax1 !== oMax1) {
        return {
          akaPoints,
          aoPoints,
          decisions,
          akaTotal,
          aoTotal,
          winner: aMax1 > oMax1 ? "1" : "2",
          tiebreakerUsed: true,
          tiebreakerReason: "max1",
        };
      }
    }
    if (drop >= 2) {
      const aMin2 = akaDrop.sorted[0];
      const oMin2 = aoDrop.sorted[0];
      if (aMin2 !== oMin2) {
        return {
          akaPoints,
          aoPoints,
          decisions,
          akaTotal,
          aoTotal,
          winner: aMin2 > oMin2 ? "1" : "2",
          tiebreakerUsed: true,
          tiebreakerReason: "min2",
        };
      }
      const aMax2 = akaDrop.sorted[n - 1];
      const oMax2 = aoDrop.sorted[n - 1];
      if (aMax2 !== oMax2) {
        return {
          akaPoints,
          aoPoints,
          decisions,
          akaTotal,
          aoTotal,
          winner: aMax2 > oMax2 ? "1" : "2",
          tiebreakerUsed: true,
          tiebreakerReason: "max2",
        };
      }
    }
  }

  return { akaPoints, aoPoints, decisions, akaTotal, aoTotal, winner: null, tiebreakerUsed: false, tiebreakerReason: null };
}
