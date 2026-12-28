import { describe, expect, it } from "vitest";
import { rowPlan } from "../listMotion";

describe("rowPlan", () => {
  it("deals the whole page when the filter, sort or page changes", () => {
    expect(rowPlan([1, 2, 3], [2, 4], "view")).toEqual({ deal: [2, 4], fade: [], leave: [], slide: false });
  });

  it("only fades new rows while someone types", () => {
    expect(rowPlan([1, 2], [1, 3, 4, 5, 6, 7], "search")).toEqual({ deal: [], fade: [3, 4, 5, 6, 7], leave: [], slide: false });
    expect(rowPlan([], [1, 2, 3, 4, 5], "search").deal).toEqual([]);
  });

  it("deals the first rows of a list that was empty", () => {
    expect(rowPlan([], [1, 2, 3, 4], "data").deal).toEqual([1, 2, 3, 4]);
  });

  it("lets a deleted row leave, the rest closes the gap and the next page's row comes in quietly", () => {
    expect(rowPlan([1, 2, 3], [1, 3, 4], "data")).toEqual({ deal: [], fade: [4], leave: [2], slide: true });
  });

  it("slides a renamed row to its new place", () => {
    expect(rowPlan([1, 2, 3], [2, 3, 1], "data")).toEqual({ deal: [], fade: [], leave: [], slide: true });
  });

  it("does not play a mass change row by row", () => {
    expect(rowPlan([1, 2, 3, 4, 5], [1], "data")).toEqual({ deal: [], fade: [], leave: [], slide: false });
    expect(rowPlan([1], [1, 2, 3, 4, 5], "data").deal).toEqual([2, 3, 4, 5]);
  });
});
