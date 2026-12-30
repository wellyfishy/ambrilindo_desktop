import { describe, expect, it } from "vitest";

/** Not a plain import: svelte-check would want types for the script. */
const script = "../../../scripts/i18n/check.mjs";

describe("texts", () => {
  it("are all in t(...) and all have a translation (npm run i18n lists them)", async () => {
    const { check } = await import(/* @vite-ignore */ script);
    expect(check()).toEqual({ missing: [], unused: [], params: [], unmarked: [], dynamic: [] });
  }, 60_000);
});
