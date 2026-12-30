import { describe, expect, it } from "vitest";
import { getAgeGroupRank } from "../auto_schedule";
import { detectCandidateGender } from "../bagan_helpers";
import { areEnglish, canon, writtenAge } from "../category_name";
import { sortForDrawing } from "../drawingOrder";
import { mixFit, mixNotes, parseFestivalCategory, suggestMultiCategoryBaganName } from "../festival_mix_helper";
import { classBefore } from "../festival_roster";
import { classFromName } from "../roster_adapter";
import { rosterName } from "../roster_sheet";
import cases from "./category_names.json";

/** The same category in Indonesian and in English: every reader has to give the same answer. */
const PAIRS = [
  ["KATA PERORANGAN PEMULA PUTRI", "INDIVIDUAL KATA UNDER 14 FEMALE"],
  ["KATA PERORANGAN USIA DINI PUTRA", "BOYS KATA U10"],
  ["KATA BEREGU SENIOR PUTRI", "WOMEN'S TEAM KATA SENIOR"],
  ["KUMITE BEREGU SENIOR PUTRA", "MALE TEAM KUMITE SENIOR"],
  ["KUMITE PRA PEMULA -35 KG PUTRI", "FEMALE KUMITE U12 UNDER 35 KG"],
  ["KUMITE KADET +70 KG PUTRA", "CADETS MEN KUMITE +70 KG"],
  ["KUMITE JUNIOR -53 KG PUTRI", "U18 GIRLS KUMITE -53 KG"],
  ["KUMITE UNDER 21 -60 KG PUTRA", "UNDER 21 MALE KUMITE -60 KG"],
  ["FESTIVAL PRA USIA DINI - KUMITE -20 KG PUTRA", "FESTIVAL UNDER 8 - KUMITE -20 KG MALE"],
];

describe("category names", () => {
  it.each(cases as [string, string][])("reads %s", (name, want) => expect(canon(name)).toBe(want));

  it.each(PAIRS)("%s = %s", (id, en) => {
    const read = (name: string) => ({
      roster: { ...classFromName(1, name, 8), name: "" },
      gender: detectCandidateGender(name),
      age: getAgeGroupRank("", name),
      festival: parseFestivalCategory(name),
    });
    expect(read(en)).toEqual(read(id));
    expect(mixFit(id, en)).toBe(mixFit(id, id));
    expect(mixNotes([id, en])).toEqual([]);
  });

  it("orders English names like Indonesian ones", () => {
    const cat = (n: string) => ({ nama_nomor_tanding: n, is_kumite: n.includes("KUMITE"), is_beregu: canon(n).includes("BEREGU") });
    const order = (names: string[]) => sortForDrawing(names.map(cat)).map((c) => c.nama_nomor_tanding);
    const at = (col: 0 | 1) => order(PAIRS.map((p) => p[col])).map((n) => PAIRS.findIndex((p) => p[col] === n));
    expect(at(1)).toEqual(at(0));
    expect(classBefore("FESTIVAL UNDER 14 - KATA MALE", "FESTIVAL UNDER 14 - KATA FEMALE")).toBe(true);
    expect(classBefore("FESTIVAL UNDER 14 - KATA FEMALE", "FESTIVAL UNDER 8 - KATA MALE")).toBe(false);
  });

  it("names merged classes in the language they are written in", () => {
    expect(suggestMultiCategoryBaganName(["FESTIVAL U13 - KUMITE -47 KG FEMALE", "FESTIVAL U11 - KUMITE +47 KG FEMALE"])).toBe("FESTIVAL U11 + U13 - KUMITE -47 KG & +47 KG FEMALE");
    expect(suggestMultiCategoryBaganName(["FESTIVAL CADET - KATA MALE", "FESTIVAL CADET - KATA FEMALE"])).toBe("FESTIVAL CADET - KATA MALE & FEMALE");
    expect(suggestMultiCategoryBaganName(["FESTIVAL KADET - KATA PERORANGAN PUTRA", "FESTIVAL CADET - KATA MALE"])).toBe("FESTIVAL KADET - KATA PERORANGAN PUTRA");
    expect(areEnglish(["KATA PERORANGAN CADET PUTRI"])).toBe(false);
    expect(writtenAge("KATA FEMALE AGES 12-13")).toBe("AGES 12-13");
  });

  it("splits a name made with the English quick buttons for the printed roster", () => {
    expect(rosterName("TOURNAMENT CADET - TEAM KATA - MALE")).toEqual({ group: "CADET", title: "TEAM KATA - MALE" });
    expect(rosterName("TOURNAMENT KADET - KATA BEREGU PUTRA")).toEqual({ group: "KADET", title: "KATA BEREGU PUTRA" });
  });
});
