import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { boardSides, boardViewFromPayload, DEFAULT_BOARD_VIEW, loadBoardView, saveBoardView, showsSide } from "../boardLayout";

describe("boardSides", () => {
  it("starts side by side with AO left, until the operator chooses otherwise", () => {
    expect(DEFAULT_BOARD_VIEW).toEqual({ layout: "split", swapped: false, solo: null });
  });
  it("puts AO left and AKA right by default", () => {
    expect(boardSides({ layout: "split", swapped: false, solo: null })).toEqual(["ao", "aka"]);
  });
  it("swaps only the split board", () => {
    expect(boardSides({ layout: "split", swapped: true, solo: null })).toEqual(["aka", "ao"]);
    expect(boardSides({ layout: "stacked", swapped: true, solo: null })).toEqual(["ao", "aka"]);
  });
});

describe("boardViewFromPayload", () => {
  const split = { layout: "split", swapped: true, solo: null } as const;
  it("keeps the current view when the payload has no view", () => {
    expect(boardViewFromPayload({ tatami: 1, matchId: 5 }, split)).toBe(split);
  });
  it("applies the view and ignores unknown values", () => {
    expect(boardViewFromPayload({ boardLayout: "split", boardSwapped: false }, DEFAULT_BOARD_VIEW)).toEqual({ layout: "split", swapped: false, solo: null });
    expect(boardViewFromPayload({ boardLayout: "x", boardSwapped: "yes" }, split)).toBe(split);
  });
});

describe("solo", () => {
  const solo = { ...DEFAULT_BOARD_VIEW, solo: "ao" } as const;
  it("shows both corners unless one is chosen", () => {
    expect([showsSide(DEFAULT_BOARD_VIEW, "aka"), showsSide(DEFAULT_BOARD_VIEW, "ao")]).toEqual([true, true]);
    expect([showsSide(solo, "aka"), showsSide(solo, "ao")]).toEqual([false, true]);
  });
  it("follows the payload: a corner, null for both, missing or unknown keeps it", () => {
    expect(boardViewFromPayload({ boardSolo: "aka" }, solo).solo).toBe("aka");
    expect(boardViewFromPayload({ boardSolo: null }, solo)).toEqual(DEFAULT_BOARD_VIEW);
    expect(boardViewFromPayload({ matchId: 5 }, solo)).toBe(solo);
    expect(boardViewFromPayload({ boardSolo: "x" }, solo)).toBe(solo);
  });
});

describe("load / save", () => {
  const store = new Map<string, string>();
  beforeEach(() => {
    store.clear();
    vi.stubGlobal("localStorage", {
      getItem: (k: string) => store.get(k) ?? null,
      setItem: (k: string, v: string) => void store.set(k, v),
    });
  });
  afterEach(() => vi.unstubAllGlobals());

  it("remembers the view per tatami", () => {
    saveBoardView(2, { layout: "split", swapped: true, solo: null });
    saveBoardView(3, { layout: "stacked", swapped: false, solo: null });
    expect(loadBoardView(2)).toEqual({ layout: "split", swapped: true, solo: null });
    expect(loadBoardView(3)).toEqual({ layout: "stacked", swapped: false, solo: null });
    expect(loadBoardView(1)).toEqual(DEFAULT_BOARD_VIEW);
  });
  it("never remembers solo", () => {
    saveBoardView(1, { layout: "stacked", swapped: true, solo: "aka" });
    expect(loadBoardView(1)).toEqual({ layout: "stacked", swapped: true, solo: null });
  });
  it("falls back to the default on broken data", () => {
    store.set("ambrilindo.boardView.1", "{oops");
    expect(loadBoardView(1)).toEqual(DEFAULT_BOARD_VIEW);
  });
});
