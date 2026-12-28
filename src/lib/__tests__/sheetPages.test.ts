import { describe, expect, it } from "vitest";
import { fillSheets } from "../sheet_pages";

const parts = (n: number, height: number, gap = 0) => Array.from({ length: n }, () => ({ height, gap }));

describe("fillSheets", () => {
  it("fills a sheet before it starts the next one", () => {
    expect(fillSheets(parts(5, 40), 100)).toEqual([[0, 1], [2, 3], [4]]);
  });
  it("counts the space between parts, but not above the first one of a sheet", () => {
    expect(fillSheets(parts(4, 45, 10), 100)).toEqual([[0, 1], [2, 3]]);
    expect(fillSheets(parts(4, 46, 10), 100)).toEqual([[0], [1], [2], [3]]);
  });
  it("keeps a heading with what follows", () => {
    expect(fillSheets([{ height: 70 }, { height: 20, keepNext: true }, { height: 30 }], 100)).toEqual([[0], [1, 2]]);
    // two headings in a row
    expect(fillSheets([{ height: 40 }, { height: 20, keepNext: true }, { height: 20, keepNext: true }, { height: 30 }], 100)).toEqual([[0], [1, 2, 3]]);
  });
  it("gives a part that is too high a sheet of its own", () => {
    expect(fillSheets([{ height: 10 }, { height: 150 }, { height: 10 }], 100)).toEqual([[0], [1], [2]]);
  });
  it("loses nothing and keeps the order", () => {
    const list = Array.from({ length: 97 }, (_, i) => ({ height: 20 + ((i * 37) % 50), gap: i % 3 ? 8 : 16, keepNext: i % 11 === 0 }));
    const sheets = fillSheets(list, 300);
    expect(sheets.flat()).toEqual(list.map((_, i) => i));
    for (const s of sheets) expect(s.reduce((n, i, k) => n + list[i].height + (k ? list[i].gap : 0), 0)).toBeLessThanOrEqual(300);
  });
  it("always has one sheet", () => {
    expect(fillSheets([], 100)).toEqual([[]]);
  });
});
