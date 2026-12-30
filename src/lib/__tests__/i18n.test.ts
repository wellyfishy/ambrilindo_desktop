import { setLanguage, t } from "../i18n.svelte";
import { describe, expect, it } from "vitest";

/** Not a plain import: svelte-check would want types for the script. */
const script = "../../../scripts/i18n/check.mjs";

describe("texts", () => {
  it("are all in t(...) and all have a translation (npm run i18n lists them)", async () => {
    const { check } = await import(/* @vite-ignore */ script);
    expect(check()).toEqual({ missing: [], unused: [], params: [], unmarked: [], dynamic: [] });
  }, 60_000);
});

describe("singular and plural", () => {
  it("follow n, also when another number comes first", () => {
    setLanguage("en");
    const text = (n: number) => t("{a} dari {b} atlet dari {team}, jadi {n} partai tetap sekontingen", { a: 6, b: 10, team: "X", n });
    expect(text(1)).toContain("1 bout stays");
    expect(text(2)).toContain("2 bouts stay");
    setLanguage("id");
  });
});
