import { describe, expect, it } from "vitest";
import { byFit, fullName, joinUnits, mixNotes, mixUnits, nearestFor, splitOff, suggestMixes, suggestMultiCategoryBaganName, takeOut, type FestivalMixGroupData, type MixClass } from "../festival_mix_helper";

const cls = (id: number, name: string, athletes = 1, played = false): MixClass => ({ id, nama: `FESTIVAL ${name}`, athletes, played });
const DINI = cls(1, "PRA USIA DINI - KUMITE -20 KG PUTRA");
const USIA = cls(2, "USIA DINI - KUMITE -20 KG PUTRA");
const HEAVY = cls(3, "USIA DINI - KUMITE -45 KG PUTRA");
const GIRL = cls(4, "USIA DINI - KATA PERORANGAN PUTRI", 6);
const PRA = cls(5, "PRA USIA DINI - KATA PERORANGAN PUTRI");
const KADET = cls(6, "KADET - KATA PERORANGAN PUTRI");
const all = [DINI, USIA, HEAVY, GIRL, PRA, KADET];
const group = (primary: number, ...others: number[]): FestivalMixGroupData => ({ primary_category_id: primary, secondary_category_ids: others, bagan_name: `FESTIVAL G${primary}` });
const pick = (groups: FestivalMixGroupData[], ...ids: number[]) => mixUnits(all, groups).filter((u) => ids.includes(u.id));

describe("mixUnits", () => {
  it("shows merged classes as one, in the place of the primary class", () => {
    const units = mixUnits(all, [group(4, 5)]);
    expect(units.map((u) => u.id)).toEqual([1, 2, 3, 4, 6]);
    expect(units[3]).toMatchObject({ nama: "FESTIVAL G4", athletes: 7, merged: true });
  });
  it("reads broken merges like the host: unknown classes, a class in two merges, a merge in a merge", () => {
    expect(mixUnits(all, [group(99, 1)]).every((u) => !u.merged)).toBe(true);
    expect(mixUnits(all, [group(1, 2), group(3, 2)]).filter((u) => u.merged).map((u) => u.id)).toEqual([1]);
    expect(mixUnits(all, [group(1, 2), group(2, 3)]).filter((u) => u.merged).map((u) => [u.id, u.classes.length])).toEqual([[2, 2]]);
  });
  it("is played as soon as one of its classes is", () => {
    expect(mixUnits([DINI, { ...USIA, played: true }], [group(1, 2)])[0].played).toBe(true);
  });
});

describe("joinUnits", () => {
  it("merges two classes", () => {
    expect(joinUnits([], pick([], 1, 2), "usia dini campuran")).toEqual([{ primary_category_id: 1, secondary_category_ids: [2], bagan_name: "FESTIVAL USIA DINI CAMPURAN" }]);
  });
  it("adds a class to a merge without breaking it up", () => {
    const groups = [group(4, 5), group(2, 3)];
    expect(joinUnits(groups, pick(groups, 1, 2), "X")).toEqual([group(4, 5), { primary_category_id: 2, secondary_category_ids: [1, 3], bagan_name: "FESTIVAL X" }]);
  });
  it("makes one flat merge of two merges", () => {
    const groups = [group(1, 3), group(4, 5)];
    const next = joinUnits(groups, pick(groups, 1, 4), "FESTIVAL X");
    expect(next).toEqual([{ primary_category_id: 4, secondary_category_ids: [1, 3, 5], bagan_name: "FESTIVAL X" }]);
    expect(mixUnits(all, next).find((u) => u.id === 4)!.classes.length).toBe(4);
  });
  it("sends the class with one athlete to the bigger class", () => {
    expect(joinUnits([], pick([], 4, 5), "X")[0]).toMatchObject({ primary_category_id: 4, secondary_category_ids: [5] });
  });
});

describe("splitOff", () => {
  it("drops the whole merge with its primary class, or only one of the others", () => {
    expect(splitOff([group(1, 2, 3), group(4, 5)], [1])).toEqual([group(4, 5)]);
    expect(splitOff([group(1, 2, 3)], [3])).toEqual([group(1, 2)]);
    expect(splitOff([group(1, 2)], [2])).toEqual([]);
  });
});

describe("takeOut", () => {
  const auto = (...ids: number[]) => suggestMultiCategoryBaganName(ids.map((id) => all.find((c) => c.id === id)!.nama));
  const unit = (groups: FestivalMixGroupData[], id: number) => mixUnits(all, groups).find((u) => u.id === id)!;
  it("ends a merge of two, whichever leaves", () => {
    const groups = [group(1, 2), group(4, 5)];
    for (const id of [1, 2]) expect(takeOut(groups, unit(groups, 1), id)).toEqual([group(4, 5)]);
  });
  it("keeps the other two together, also when the first class leaves", () => {
    const groups = [{ ...group(1, 2, 3), bagan_name: auto(1, 2, 3) }];
    expect(takeOut(groups, unit(groups, 1), 3)).toEqual([{ primary_category_id: 1, secondary_category_ids: [2], bagan_name: auto(1, 2) }]);
    expect(takeOut(groups, unit(groups, 1), 1)).toEqual([{ primary_category_id: 2, secondary_category_ids: [3], bagan_name: auto(2, 3) }]);
  });
  it("keeps a name that somebody typed, not the long automatic one of before", () => {
    const named = (bagan_name: string) => [{ ...group(1, 2, 3), bagan_name }];
    expect(takeOut(named("FESTIVAL SINGA"), unit(named("FESTIVAL SINGA"), 1), 3)[0].bagan_name).toBe("FESTIVAL SINGA");
    const old = named("FESTIVAL (MIX PRA USIA DINI & USIA DINI) - KUMITE (MIX -20 KG & -45 KG) PUTRA");
    expect(takeOut(old, unit(old, 1), 3)[0].bagan_name).toBe(auto(1, 2));
  });
});

describe("nearestFor", () => {
  const units = mixUnits(all, []);
  const tips = suggestMixes(units).mixes;
  const nearest = (id: number) => nearestFor(units.find((u) => u.id === id)!, units, tips)?.map((u) => u.id);
  it("is the partner that is suggested for all at once", () => {
    for (const mix of tips) for (const u of mix) expect([u.id, ...nearest(u.id)!].sort()).toEqual(mix.map((x) => x.id).sort());
  });
  it("is the nearest one when nobody fits, never kata for kumite or a boy for a girl", () => {
    expect(nearest(6)).toEqual([4]);
    const apart = mixUnits([KADET, cls(8, "KADET - KATA PERORANGAN PUTRA"), cls(9, "KADET - KUMITE -47 KG PUTRI")], []);
    expect(nearestFor(apart[0], apart, [])).toBeNull();
    expect(byFit(units.find((u) => u.id === 6)!, units).slice(0, 2).map((u) => u.id)).toEqual([4, 5]);
  });
  it("is two others together when three were suggested", () => {
    const three = mixUnits([cls(1, "USIA DINI - KATA PUTRA"), cls(2, "USIA DINI - KATA PUTRA"), cls(3, "USIA DINI - KATA PUTRA")], []);
    const found = suggestMixes(three).mixes;
    expect(found.map((m) => m.length)).toEqual([3]);
    expect(nearestFor(three[2], three, found)!.map((u) => u.id)).toEqual([1, 2]);
  });
  it("is not a class that has played", () => {
    const list = mixUnits([DINI, { ...USIA, played: true }], []);
    expect(nearestFor(list[0], list, [])).toBeNull();
  });
});

describe("mixNotes", () => {
  it("is empty for classes that fit", () => {
    expect(mixNotes(["FESTIVAL PEMULA - KUMITE -55 KG PUTRA", "FESTIVAL PEMULA - KUMITE +55 KG PUTRA"])).toEqual([]);
  });
  it("says in plain words what differs", () => {
    expect(mixNotes([DINI.nama, HEAVY.nama])).toEqual(["beda umur", "beda berat 25 kg"]);
    expect(mixNotes([USIA.nama, GIRL.nama])).toEqual(["kata campur kumite", "putra campur putri"]);
  });
});

describe("suggestMixes", () => {
  const ids = (r: ReturnType<typeof suggestMixes>) => ({ mixes: r.mixes.map((m) => m.map((u) => u.id)), alone: r.alone.map((u) => u.id) });
  it("finds an opponent for classes with one athlete and says who is left", () => {
    expect(ids(suggestMixes(mixUnits(all, [])))).toEqual({ mixes: [[1, 2], [4, 5]], alone: [3, 6] });
  });
  it("takes the nearest class, also when another class with one athlete is further away", () => {
    const list = [PRA, cls(7, "PRA USIA DINI - KATA PERORANGAN PUTRI", 20), cls(8, "USIA DINI - KATA PERORANGAN PUTRI")];
    expect(ids(suggestMixes(mixUnits(list, []))).mixes[0].slice(0, 2)).toEqual([5, 7]);
  });
  it("takes the smallest of the classes that are equally near", () => {
    const list = [cls(1, "USIA DINI - KATA PUTRA"), cls(2, "PRA USIA DINI - KATA PUTRA", 9), cls(3, "PRA PEMULA - KATA PUTRA", 4)];
    expect(ids(suggestMixes(mixUnits(list, []))).mixes).toEqual([[1, 3]]);
  });
  it("offers a merge that exists as an opponent, whole", () => {
    expect(ids(suggestMixes(mixUnits([DINI, USIA, cls(7, "USIA DINI - KUMITE -25 KG PUTRA")], [group(2, 7)])))).toEqual({ mixes: [[1, 2]], alone: [] });
  });
  it("lets the one with the fewest possible opponents choose first", () => {
    // 1 fits only 2; 2 and 3 fit each other as well, but better.
    const r = suggestMixes(mixUnits([cls(1, "PRA USIA DINI - KATA PUTRA"), cls(2, "USIA DINI - KATA PUTRA"), cls(3, "USIA DINI - KATA PUTRA"), cls(4, "PRA PEMULA - KATA PUTRA")], []));
    expect(r.alone).toEqual([]);
    expect(r.mixes.length).toBe(2);
  });
  it("leaves classes alone that have played already", () => {
    expect(ids(suggestMixes(mixUnits([DINI, { ...USIA, played: true }], [])))).toEqual({ mixes: [], alone: [1] });
  });
});

describe("names", () => {
  it("names a merge after what is in it", () => {
    expect(suggestMultiCategoryBaganName([DINI.nama, USIA.nama])).toBe("FESTIVAL PRA USIA DINI + USIA DINI - KUMITE -20 KG PUTRA");
    expect(suggestMultiCategoryBaganName(["FESTIVAL PEMULA - KUMITE -55 KG PUTRA", "FESTIVAL PEMULA - KUMITE +55 KG PUTRA"])).toBe("FESTIVAL PEMULA - KUMITE -55 KG & +55 KG PUTRA");
    expect(suggestMultiCategoryBaganName([USIA.nama, GIRL.nama])).toBe("FESTIVAL USIA DINI - KATA & KUMITE PUTRA & PUTRI");
  });
  it("always starts with FESTIVAL, once", () => {
    expect(fullName(" festival campuran ")).toBe("FESTIVAL CAMPURAN");
    expect(fullName("campuran")).toBe("FESTIVAL CAMPURAN");
  });
});
