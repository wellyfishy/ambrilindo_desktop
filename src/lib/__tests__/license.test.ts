import { describe, expect, it } from "vitest";
import { hasModule, type LicenseStatus } from "../license.svelte";

const END = 1_800_000_000;
const HOUR = 3600;
const st = (o: Partial<LicenseStatus> = {}) => ({ state: "active", modules: ["kata", "kumite", "drawing"], expiresAt: END, ...o }) as LicenseStatus;
const open = (s: LicenseStatus | null, now: number) => (["kata", "kumite", "drawing"] as const).filter((m) => hasModule(m, s, now));

// The same limits as `check` in license.rs: the control panel must not lock what Rust still allows.
describe("hasModule", () => {
  it("is open until the last second", () => {
    expect(open(st(), END)).toEqual(["kata", "kumite", "drawing"]);
    expect(open(st({ expiresAt: null }), END * 2)).toEqual(["kata", "kumite", "drawing"]);
  });
  it("keeps kata and kumite for 48 hours, drawing not", () => {
    for (const state of ["active", "expired"]) {
      expect(open(st({ state }), END + 1)).toEqual(["kata", "kumite"]);
      expect(open(st({ state }), END + 48 * HOUR)).toEqual(["kata", "kumite"]);
      expect(open(st({ state }), END + 48 * HOUR + 1)).toEqual([]);
    }
  });
  it("does not lock on a laptop whose clock is behind the main one", () => {
    expect(open(st({ state: "expired" }), END - 300)).toEqual(["kata", "kumite"]);
  });
  it("gives nothing that was not bought, and nothing for the other states", () => {
    expect(open(st({ state: "expired", modules: ["kata"] }), END + HOUR)).toEqual(["kata"]);
    for (const state of ["none", "invalid", "clock_tampered"]) expect(open(st({ state }), END + HOUR)).toEqual([]);
    expect(open(st({ state: "expired", expiresAt: null }), END)).toEqual([]);
    expect(open(null, END)).toEqual([]);
  });
});
