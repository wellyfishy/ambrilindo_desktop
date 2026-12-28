import { describe, expect, it } from "vitest";
import { categoryTabs, changedSlots, emptyRounds, emptySlotName, fitTree } from "$lib/bagan_view";
import type { BracketMeta } from "$lib/bracket_layout";
import type { BaganItem, DetailBaganItem } from "$lib/types";

const meta = (o: Partial<BracketMeta> = {}): BracketMeta => ({ poolCount: 1, isFinalBagan: false, isRepechageBagan: false, baganName: "", ...o });

/** 15 bouts of a bracket; `taken` gives the athletes as "round-urutan-side". */
function tree(...taken: string[]): DetailBaganItem[] {
  const list: DetailBaganItem[] = [];
  let id = 1;
  for (const [round, n] of [[1, 8], [2, 4], [3, 2], [4, 1]])
    for (let urutan = 1; urutan <= n; urutan++) {
      const at = (side: number) => (taken.includes(`${round}-${urutan}-${side}`) ? id * 10 + side : null);
      list.push({ id: id++, round, urutan, atlet1_id: at(1), atlet2_id: at(2), selesai: false } as DetailBaganItem);
    }
  return list;
}
const bout = (list: DetailBaganItem[], round: number, urutan: number) => list.find((m) => m.round === round && m.urutan === urutan)!;

describe("emptyRounds", () => {
  it("leaves out the rounds nobody fights in", () => {
    expect(emptyRounds(tree("2-1-1", "2-1-2"), meta(), 7)).toBe(1);
    expect(emptyRounds(tree("3-1-1", "3-2-2"), meta(), 3)).toBe(2);
    expect(emptyRounds(tree("1-7-1", "2-1-1"), meta(), 8)).toBe(0);
  });
  it("keeps every round of a bracket without athletes", () => {
    expect(emptyRounds(tree(), meta(), 0)).toBe(0);
  });
  it("starts an empty Final bagan where the pool winners come in", () => {
    expect(emptyRounds(tree(), meta({ isFinalBagan: true }), 1)).toBe(3);
    expect(emptyRounds(tree(), meta({ isFinalBagan: true }), 3)).toBe(2);
    expect(emptyRounds(tree("4-1-1"), meta({ isFinalBagan: true }), 3)).toBe(2);
    expect(emptyRounds(tree("3-1-1"), meta({ isFinalBagan: true }), 1)).toBe(2);
  });
  it("never cuts a repechage", () => {
    expect(emptyRounds(tree("3-1-1"), meta({ isRepechageBagan: true }), 2)).toBe(0);
  });
});

describe("emptySlotName", () => {
  const list = tree("1-7-1", "1-7-2", "2-1-1", "2-4-2");
  it("says who is still coming, and BYE only when nobody is", () => {
    expect(emptySlotName(list, meta(), 0, bout(list, 2, 4), 1)).toBe("Menunggu pemenang");
    expect(emptySlotName(list, meta(), 0, bout(list, 3, 1), 1)).toBe("Menunggu pemenang");
    expect(emptySlotName(list, meta(), 0, bout(list, 4, 1), 2)).toBe("Menunggu pemenang");
    expect(emptySlotName(list, meta(), 0, bout(list, 2, 1), 2)).toBe("BYE");
    expect(emptySlotName(list, meta(), 0, bout(list, 1, 1), 1)).toBe("BYE");
  });
  it("waits for the pools in a Final bagan", () => {
    const final = tree();
    const m = meta({ isFinalBagan: true });
    expect(emptySlotName(final, m, 2, bout(final, 3, 1), 1)).toBe("Menunggu juara pool");
    expect(emptySlotName(final, m, 2, bout(final, 4, 1), 1)).toBe("Menunggu pemenang");
  });
  it("is a bye once the bout is over", () => {
    expect(emptySlotName(list, meta(), 0, { ...bout(list, 3, 1), selesai: true }, 1)).toBe("BYE");
  });
});

describe("categoryTabs", () => {
  const b = (id: number, nama_bagan: string, pool = 1, nomor_tanding_id = 5) => ({ id, nama_bagan, pool, nomor_tanding_id }) as BaganItem;
  it("puts the pools first, then the final and the repechage", () => {
    const list = [b(1, "KADET - Final", 0), b(4, "KADET - REPECHAGE", 3), b(3, "KADET - Pool B", 2), b(2, "KADET - Pool A", 2), b(9, "LAIN", 1, 6)];
    expect(categoryTabs(list, list[0]).map((t) => t.label)).toEqual(["Pool A", "Pool B", "Final", "Repechage"]);
  });
  it("has none for a single bracket, or when two cannot be told apart", () => {
    const one = b(1, "KADET");
    expect(categoryTabs([one], one)).toEqual([]);
    expect(categoryTabs([one, b(2, "KADET 2")], one)).toEqual([]);
    expect(categoryTabs([one], null)).toEqual([]);
  });
});

describe("fitTree", () => {
  it("fits the window without scrolling on the usual screens", () => {
    for (const [w, h] of [[1040, 580], [1620, 900], [700, 580]])
      for (const columns of [1, 2, 3, 4]) {
        const f = fitTree(w, h, columns, false);
        expect(f.width * f.scale).toBeLessThanOrEqual(w + 1);
        expect(f.height * f.scale).toBeLessThanOrEqual(h + 1);
      }
  });
  it("never draws the choice of athletes smaller than its natural size", () => {
    expect(fitTree(900, 500, 4, true).scale).toBeGreaterThanOrEqual(1);
    expect(fitTree(900, 500, 4, true).cardScale).toBe(1);
  });
});

describe("changedSlots", () => {
  it("sends only what changed", () => {
    const before = { 1: { atlet1_id: 10, atlet2_id: null }, 2: { atlet1_id: null, atlet2_id: null } };
    expect(changedSlots(before, structuredClone(before))).toEqual([]);
    expect(changedSlots(before, { ...before, 2: { atlet1_id: 7, atlet2_id: null } })).toEqual([{ match_id: 2, atlet1_id: 7, atlet2_id: null }]);
    expect(changedSlots(before, { ...before, 1: { atlet1_id: null, atlet2_id: null } })).toEqual([{ match_id: 1, atlet1_id: null, atlet2_id: null }]);
  });
});
