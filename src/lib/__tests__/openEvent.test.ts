import { describe, expect, it } from "vitest";
import { openEvent } from "$lib/openEvent";

describe("openEvent", () => {
  it("takes the event open on the main laptop, not the newest", () => {
    expect(openEvent([{ id: 9 }, { id: 3, is_open: true }, { id: 5 }])?.id).toBe(3);
  });
  it("takes the newest when nothing is open, in any order", () => {
    expect(openEvent([{ id: 3 }, { id: 9, is_open: false }, { id: 5 }])?.id).toBe(9);
    expect(openEvent([])).toBeNull();
  });
});
