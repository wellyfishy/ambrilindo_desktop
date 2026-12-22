import type { BaganItem } from "$lib/types";

/**
 * True when a bagan already has a known positive match count and every match is finished.
 */
export function isBaganCompleted(
  bagan: Pick<BaganItem, "total_matches" | "finished_matches">
): boolean {
  const total = bagan.total_matches ?? 0;
  const finished = bagan.finished_matches ?? 0;
  return total > 0 && finished >= total;
}

/**
 * Rotates a tatami's scheduled bagan order so bagans coming right AFTER `currentBaganId`
 * appear first, followed by earlier bagans on the same tatami.
 */
export function rotateTatamiBaganOrder(
  tatamiBaganOrder: number[],
  currentBaganId: number
): number[] {
  if (tatamiBaganOrder.length === 0) return [];
  const curPos = tatamiBaganOrder.indexOf(currentBaganId);
  if (curPos < 0) return [...tatamiBaganOrder];
  return [
    ...tatamiBaganOrder.slice(curPos + 1),
    ...tatamiBaganOrder.slice(0, curPos),
  ];
}

/**
 * Orders "Bagan Lain" following the tatami schedule (`tatamiBaganOrder`, starting right after
 * `currentBaganId`), then remaining bagans with unfinished ones ahead of completed ones.
 */
export function sortOtherBagansByTatamiOrder(
  bagans: BaganItem[],
  tatamiBaganOrder: number[],
  currentBaganId: number
): BaganItem[] {
  const rotated = rotateTatamiBaganOrder(tatamiBaganOrder, currentBaganId);
  const rankMap = new Map<number, number>();
  rotated.forEach((id, idx) => rankMap.set(id, idx));

  const originalIndex = new Map<number, number>();
  bagans.forEach((b, idx) => originalIndex.set(b.id, idx));

  return [...bagans].sort((a, b) => {
    const ra = rankMap.get(a.id);
    const rb = rankMap.get(b.id);
    const inSchedA = ra !== undefined;
    const inSchedB = rb !== undefined;

    if (inSchedA && inSchedB) return ra! - rb!;
    if (inSchedA !== inSchedB) return inSchedA ? -1 : 1;

    const doneA = isBaganCompleted(a) ? 1 : 0;
    const doneB = isBaganCompleted(b) ? 1 : 0;
    if (doneA !== doneB) return doneA - doneB;

    return (originalIndex.get(a.id) ?? 0) - (originalIndex.get(b.id) ?? 0);
  });
}

/**
 * Builds the prioritized list of other bagans to scan for a recommended next bout:
 * 1. Projected Final target (e.g., winner advancing from Pool A -> Final), even if previously 0 playable
 * 2. Remaining unfinished, unlocked bagans in rotated tatami schedule order
 * 3. Remaining unfinished, unlocked bagans in event order
 * Already-completed bagans are skipped so scan budget is never wasted on finished brackets.
 */
export function buildOtherBaganScanCandidates(
  allBagans: BaganItem[],
  tatamiBaganOrder: number[],
  currentBaganId: number,
  projectionBaganId: number | null,
  isLocked: (b: BaganItem) => boolean
): BaganItem[] {
  const byId = new Map(allBagans.map((b) => [b.id, b]));
  const candidates: BaganItem[] = [];
  const added = new Set<number>([currentBaganId]);

  if (projectionBaganId != null && projectionBaganId !== currentBaganId) {
    const finalB = byId.get(projectionBaganId);
    if (finalB && !isLocked(finalB)) {
      added.add(finalB.id);
      candidates.push(finalB);
    }
  }

  const rotated = rotateTatamiBaganOrder(tatamiBaganOrder, currentBaganId);
  for (const id of rotated) {
    const b = byId.get(id);
    if (b && !added.has(b.id) && !isLocked(b) && !isBaganCompleted(b)) {
      added.add(b.id);
      candidates.push(b);
    }
  }

  const curAllIdx = allBagans.findIndex((b) => b.id === currentBaganId);
  const fallbackOrder =
    curAllIdx >= 0
      ? [...allBagans.slice(curAllIdx + 1), ...allBagans.slice(0, curAllIdx)]
      : allBagans;

  for (const b of fallbackOrder) {
    if (!added.has(b.id) && !isLocked(b) && !isBaganCompleted(b)) {
      added.add(b.id);
      candidates.push(b);
    }
  }

  return candidates;
}
