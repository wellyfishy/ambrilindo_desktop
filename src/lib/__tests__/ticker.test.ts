import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { startTicker } from "../ticker";

class FakeWorker {
  static last: FakeWorker;
  onmessage: (() => void) | null = null;
  onerror: (() => void) | null = null;
  terminated = false;
  constructor(public url: URL | string) {
    FakeWorker.last = this;
  }
  postMessage() {}
  terminate() {
    this.terminated = true;
  }
}

describe("startTicker", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it("ticks without workers, until it is stopped", () => {
    vi.stubGlobal("Worker", undefined);
    const tick = vi.fn();
    const t = startTicker(tick, 40);
    vi.advanceTimersByTime(200);
    expect(tick).toHaveBeenCalledTimes(5);
    t.stop();
    vi.advanceTimersByTime(200);
    expect(tick).toHaveBeenCalledTimes(5);
  });

  it("uses a file of the app, not a blob: the built app's content policy blocks blobs", () => {
    vi.stubGlobal("Worker", FakeWorker);
    startTicker(() => {}).stop();
    expect(String(FakeWorker.last.url)).not.toMatch(/^blob:/);
    expect(FakeWorker.last.terminated).toBe(true);
  });

  it("keeps ticking when the worker is blocked after it was made", () => {
    vi.stubGlobal("Worker", FakeWorker);
    const tick = vi.fn();
    const t = startTicker(tick, 40);
    FakeWorker.last.onerror?.();
    vi.advanceTimersByTime(80);
    expect(tick).toHaveBeenCalledTimes(2);
    t.stop();
    FakeWorker.last.onerror?.();
    vi.advanceTimersByTime(80);
    expect(tick).toHaveBeenCalledTimes(2);
  });
});
