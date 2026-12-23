/**
 * Kumite techniques behind a corner's score, in the order scored: 1 Yuko, 2 Waza-ari, 3 Ippon.
 * Saved with the bout for the round-robin statistics (Yuko / Waza-ari / Ippon scored and conceded).
 */
export type Techniques = number[];

/** Reads the saved list; anything unreadable counts as "not recorded" (empty). */
export function parseTechniques(raw: string | null | undefined): Techniques {
  try {
    const list = JSON.parse(raw || "[]");
    return Array.isArray(list) && list.every((v) => v === 1 || v === 2 || v === 3) ? list : [];
  } catch {
    return [];
  }
}

/**
 * The list after a score button. A minus takes the points off the latest technique, so the counts
 * keep adding up to the score: Waza-ari pressed for a Yuko, then -1, leaves a Yuko.
 */
export function applyTechnique(list: Techniques, pts: number): Techniques {
  if (pts >= 1 && pts <= 3) return [...list, pts];
  const next = [...list];
  for (let left = -pts; left > 0 && next.length > 0; ) {
    const last = next[next.length - 1];
    if (last <= left) next.pop();
    else next[next.length - 1] = last - left;
    left -= Math.min(last, left);
  }
  return next;
}
