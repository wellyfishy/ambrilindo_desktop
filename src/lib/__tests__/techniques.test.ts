import { describe, expect, it } from "vitest";
import { applyTechnique, parseTechniques } from "../techniques";

const press = (...buttons: number[]) => buttons.reduce<number[]>((list, pts) => applyTechnique(list, pts), []);

describe("applyTechnique", () => {
  it("keeps each technique in order", () => {
    expect(press(1, 3, 2)).toEqual([1, 3, 2]);
  });

  it("takes a minus off the latest technique", () => {
    expect(press(1, 2, -1)).toEqual([1, 1]);
    expect(press(1, 3, -1, -1, -1)).toEqual([1]);
    expect(press(2, 1, -1)).toEqual([2]);
    expect(press(2, 1, -2)).toEqual([1]);
  });

  it("has nothing to take off an empty list", () => {
    expect(press(-1)).toEqual([]);
  });
});

describe("parseTechniques", () => {
  it("reads a saved list and ignores anything else", () => {
    expect(parseTechniques("[1,2,3]")).toEqual([1, 2, 3]);
    for (const bad of [null, undefined, "", "rusak", "{}", "[4]", '["1"]']) expect(parseTechniques(bad)).toEqual([]);
  });
});
