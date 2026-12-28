import { describe, expect, it } from "vitest";
import { classBefore, forcedClashes, markClashes, moveInTatami, moveToTatami, rosterState, shownSections, swapAthletes } from "../festival_roster";
import type { FestivalCategory, FestivalRosterData } from "../types";

const ath = (id: number, utusan: string) => ({ id, nama: `ATLET ${id}`, perguruan: "INKAI", utusan, jenis_kelamin: "PUTRA" });
const cat = (id: number, nama: string, tatami: number, ...contingents: string[]): FestivalCategory => {
  const list = contingents.map((u, i) => ath(id * 10 + i, u));
  const matches = [];
  for (let i = 0; i < list.length; i += 2) matches.push({ match_num: i / 2 + 1, aka: list[i], ao: list[i + 1] ?? null, is_clash: false });
  return { id, nama, display_name: nama.replace("FESTIVAL ", ""), discipline: nama.includes("KATA") ? "kata" : "kumite", tatami_id: tatami, matches, atlet_count: list.length, match_count: matches.length, mixed_from: [] };
};
function roster(): FestivalRosterData {
  const sections = [
    { tatami_id: 71, tatami_number: 1, categories: [cat(1, "FESTIVAL USIA DINI - KATA PUTRA", 71, "A", "A", "B"), cat(2, "FESTIVAL PEMULA - KUMITE -30 KG PUTRA", 71, "A", "B")], total_athletes: 5, total_matches: 3 },
    { tatami_id: 72, tatami_number: 2, categories: [cat(3, "FESTIVAL PRA USIA DINI - KATA PUTRA", 72, "-", "-"), cat(4, "FESTIVAL KADET - KUMITE -50 KG PUTRI", 72, "C")], total_athletes: 3, total_matches: 2 },
  ];
  return { event_id: 1, event_name: "X", tatamis: [], sections, total_categories: 4, total_athletes: 8, total_matches: 5, total_clashes: 0 };
}
const order = (d: FestivalRosterData) => d.sections.map((s) => s.categories.map((c) => c.id));

describe("festival roster", () => {
  it("marks athletes of one contingent, not athletes without one", () => {
    const d = roster();
    markClashes(d);
    expect(d.total_clashes).toBe(1);
    expect(d.sections[0].categories[0].matches[0].is_clash).toBe(true);
  });
  it("knows how many clashes no pairing can avoid", () => {
    const forced = (...u: string[]) => forcedClashes(cat(9, "FESTIVAL X", 71, ...u)).bouts;
    expect(forced("A", "A", "B", "B")).toBe(0);
    expect(forced("A", "A", "B")).toBe(0); // A - B, the other A waits
    expect(forced("A", "A", "A", "B")).toBe(1);
    expect(forced("A", "A", "A", "A", "B")).toBe(1); // A - B, A - A, one waits
    expect(forced("A", "A", "A", "A", "A", "A", "B", "B", "C", "D")).toBe(1);
    expect(forced("-", "-", "-")).toBe(0);
    expect(forcedClashes(cat(9, "FESTIVAL X", 71, "A", "b ", "B"))).toMatchObject({ contingent: "B", athletes: 2 });
  });
  it("swaps two athletes of one class and counts the clashes again", () => {
    const d = roster();
    expect(swapAthletes(d, { category: 1, match: 1, corner: "ao" }, { category: 1, match: 2, corner: "aka" })).toBe(true);
    expect(d.sections[0].categories[0].matches.map((m) => [m.aka.id, m.ao?.id])).toEqual([[10, 12], [11, undefined]]);
    expect(d.total_clashes).toBe(0);
  });
  it("does not swap with an empty corner, another class or the athlete itself", () => {
    const d = roster();
    const at = { category: 1, match: 1, corner: "aka" as const };
    for (const other of [{ category: 1, match: 2, corner: "ao" as const }, { category: 2, match: 1, corner: "aka" as const }, at]) expect(swapAthletes(d, at, other)).toBe(false);
  });
  it("puts a class where it belongs on the other tatami, or at the end of a hand-made order", () => {
    const d = roster();
    expect(moveToTatami(d, 1, 72, false)).toBe(true);
    expect(order(d)).toEqual([[2], [3, 1, 4]]);
    expect(d.sections.map((s) => s.total_athletes)).toEqual([2, 6]);
    const e = roster();
    moveToTatami(e, 1, 72, true);
    expect(order(e)).toEqual([[2], [3, 4, 1]]);
    expect(moveToTatami(e, 1, 72, true)).toBe(false);
  });
  it("moves a class past the next one that is shown", () => {
    const d = roster();
    d.sections[0].categories.push(cat(5, "FESTIVAL SENIOR - KATA PUTRA", 71, "A"));
    expect(moveInTatami(d.sections[0], 5, -1, [1, 5])).toBe(true);
    expect(order(d)[0]).toEqual([5, 1, 2]);
    expect(moveInTatami(d.sections[0], 5, 1, [5, 1])).toBe(true);
    expect(order(d)[0]).toEqual([1, 5, 2]);
    expect(moveInTatami(d.sections[0], 1, -1, [1, 5, 2])).toBe(false);
  });
  it("saves the order and the pairs as they are shown", () => {
    expect(rosterState(roster(), true)).toEqual({ tatami_assignments: { "71": [1, 2], "72": [3, 4] }, athlete_pairings: { "1": [10, 11, 12], "2": [20, 21], "3": [30, 31], "4": [40] }, manual_order: true });
  });
  it("keeps the classes of a merge beside it, for when it is split", () => {
    const d = roster();
    d.sections[0].categories[0].mixed_from = [{ id: 1, nama: "A", atlet_count: 2 }, { id: 9, nama: "B", atlet_count: 1 }];
    expect(rosterState(d, false).tatami_assignments["71"]).toEqual([1, 9, 2]);
  });
  it("finds classes by tatami, discipline, name, athlete and contingent", () => {
    const ids = (f: object) => shownSections(roster(), { tatami: "all", discipline: "all", search: "", ...f }).flatMap((s) => s.categories.map((c) => c.id));
    expect(ids({})).toEqual([1, 2, 3, 4]);
    expect(ids({ tatami: 72, discipline: "kata" })).toEqual([3]);
    expect(ids({ search: "atlet 21" })).toEqual([2]);
    expect(ids({ search: "festival" })).toEqual([]);
    expect(ids({ search: "kadet" })).toEqual([4]);
    expect(ids({ alone: true })).toEqual([4]);
  });
  it("sorts like the host: kata, young, putra first", () => {
    const names = ["FESTIVAL SENIOR - KATA PUTRA", "FESTIVAL PEMULA - KUMITE PUTRI", "FESTIVAL PRA PEMULA - KATA PUTRI", "FESTIVAL PRA PEMULA - KATA PUTRA", "FESTIVAL PEMULA - KUMITE PUTRA"];
    expect([...names].sort((a, b) => (classBefore(a, b) ? -1 : 1))).toEqual([names[3], names[2], names[0], names[4], names[1]]);
  });
});
