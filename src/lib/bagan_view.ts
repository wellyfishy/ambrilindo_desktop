import { t } from "$lib/i18n.svelte";
import type { BaganItem, DetailBaganItem } from "./types";
import { elimRoundsOf, TREE_COL_GAP, TREE_COL_WIDTH, TREE_HEIGHT, treeWidthFor, type BracketMeta } from "./bracket_layout";

const isRepechageName = (name: string) => /REFERCHANGE|REPECHAGE/i.test(name);

const hasAthlete = (m: DetailBaganItem) => !!(m.atlet1_id || m.atlet2_id || m.atlet1_nama || m.atlet2_nama);

/**
 * Leading rounds nobody fights in (8 athletes start in round 2). An empty Final bagan starts where
 * the pool winners come in: 2 pools meet in the final itself, 4 pools in the semifinals.
 */
export function emptyRounds(matches: DetailBaganItem[], meta: BracketMeta, totalMatches: number): number {
  if (meta.isRepechageBagan) return 0;
  const rounds = elimRoundsOf(matches);
  const first = rounds.findIndex(([, ms]) => ms.some(hasAthlete));
  if (meta.isFinalBagan && rounds.length === 4) {
    const entry = totalMatches === 1 ? 3 : totalMatches === 3 ? 2 : 0;
    return first === -1 ? entry : Math.min(first, entry || first);
  }
  return Math.max(0, first);
}

/** What stands in a slot without an athlete: somebody still comes in, or the opponent has a bye. */
export function emptySlotName(matches: DetailBaganItem[], meta: BracketMeta, skipped: number, m: DetailBaganItem, side: 1 | 2): string {
  if (m.selesai) return t("BYE");
  const comes = (round: number, urutan: number): boolean => {
    const from = matches.find((x) => x.round === round && x.urutan === urutan);
    return !!from && (hasAthlete(from) || comes(round - 1, urutan * 2 - 1) || comes(round - 1, urutan * 2));
  };
  const round = m.round ?? 1;
  if (comes(round - 1, (m.urutan ?? 1) * 2 - (side === 1 ? 1 : 0))) return t("Menunggu pemenang");
  if (meta.isFinalBagan) return round > skipped + 1 ? t("Menunggu pemenang") : t("Menunggu juara pool");
  return t("BYE");
}

export interface CategoryTab {
  value: number;
  label: string;
}

/** The brackets of one category, in playing order: its pools, the final, the repechage. */
export function categoryTabs(bagans: BaganItem[], current: BaganItem | null | undefined): CategoryTab[] {
  if (!current?.nomor_tanding_id) return [];
  const place = (b: BaganItem): [number, string] => {
    const name = b.nama_bagan ?? "";
    if (isRepechageName(name)) return [9, t("Repechage")];
    if (b.pool === 0) return [8, t("Final")];
    const pool = /- POOL ([A-D])\s*$/i.exec(name);
    return pool ? ["ABCD".indexOf(pool[1].toUpperCase()), t("Pool {letter}", { letter: pool[1].toUpperCase() })] : [7, t("Bagan utama")];
  };
  const tabs = bagans
    .filter((b) => b.nomor_tanding_id === current.nomor_tanding_id && !/FESTIVAL/i.test(b.nama_bagan ?? ""))
    .map((b) => ({ value: b.id, at: place(b)[0], label: place(b)[1] }))
    .sort((a, b) => a.at - b.at);
  // Two with the same name say nothing: better no tabs than a wrong guess.
  if (tabs.length < 2 || new Set(tabs.map((t) => t.label)).size < tabs.length) return [];
  return tabs.map(({ value, label }) => ({ value, label }));
}

export interface TreeFit {
  scale: number;
  colWidth: number;
  cardScale: number;
  /** Size of the tree before scaling. */
  width: number;
  height: number;
}

/** The tree fills the window: wide columns on a wide screen, and cards as big as those allow. */
export function fitTree(boxW: number, boxH: number, columns: number, editing: boolean): TreeFit {
  const height = TREE_HEIGHT + 8;
  if (boxW <= 0 || boxH <= 0) return { scale: 1, colWidth: TREE_COL_WIDTH, cardScale: 1, width: treeWidthFor(TREE_COL_WIDTH, columns) + 8, height };
  let scale = Math.min(1.8, boxH / height);
  // Choosing athletes needs letters that can be read: as wide as the window, scrolling down.
  if (editing) scale = Math.max(1, Math.min(1.4, boxW / (treeWidthFor(TREE_COL_WIDTH, columns) + 8)));
  let colWidth = (boxW / scale - 8 - (columns - 1) * TREE_COL_GAP) / columns;
  if (colWidth < TREE_COL_WIDTH) {
    colWidth = TREE_COL_WIDTH;
    scale = Math.max(editing ? 1 : 0.6, boxW / (treeWidthFor(colWidth, columns) + 8));
  }
  colWidth = Math.floor(Math.min(400, colWidth));
  return {
    scale,
    colWidth,
    cardScale: editing ? 1 : Math.max(1, Math.min(1.9, colWidth / 170)),
    width: treeWidthFor(colWidth, columns) + 8,
    height,
  };
}

/** What the server has to change: only the slots that were changed, so a result that came in meanwhile stays. */
export function changedSlots(
  before: Record<number, { atlet1_id: number | null; atlet2_id: number | null }>,
  after: Record<number, { atlet1_id: number | null; atlet2_id: number | null }>,
) {
  const id = (v: unknown) => Number(v) || null;
  return Object.entries(after)
    .filter(([m, a]) => id(a.atlet1_id) !== id(before[Number(m)]?.atlet1_id) || id(a.atlet2_id) !== id(before[Number(m)]?.atlet2_id))
    .map(([m, a]) => ({ match_id: Number(m), atlet1_id: id(a.atlet1_id), atlet2_id: id(a.atlet2_id) }));
}
