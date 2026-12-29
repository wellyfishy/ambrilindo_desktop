/**
 * A steady tick for match timers that keeps running when the window is hidden,
 * minimized or covered by another window.
 *
 * requestAnimationFrame stops in a hidden or occluded window (WebView2 too), and plain
 * timers in a hidden page are slowed to once a second or less. A Web Worker's timer is
 * not throttled, so the worker drives the tick; plain setInterval is the fallback where
 * workers are unavailable. Callers still measure elapsed time with performance.now(),
 * so a late tick never makes the clock drift.
 *
 * The worker must be a real file, never a blob: the CSP in `tauri.conf.json` blocks blob
 * workers in the built app (not in `tauri dev`), and the match clock then stood still.
 */
export interface Ticker {
  stop(): void;
}

export function startTicker(onTick: () => void, intervalMs = 40): Ticker {
  let plain: ReturnType<typeof setInterval> | undefined;
  let worker: Worker | undefined;
  let stopped = false;
  // A blocked worker does not throw, it reports an error later: tick without it from then on.
  const fallBack = () => {
    worker?.terminate();
    worker = undefined;
    if (!stopped && plain === undefined) plain = setInterval(onTick, intervalMs);
  };

  try {
    worker = new Worker(new URL("./ticker.worker.ts", import.meta.url), { type: "module" });
    worker.onmessage = () => {
      if (!stopped) onTick();
    };
    worker.onerror = fallBack;
    worker.postMessage(intervalMs);
  } catch {
    fallBack();
  }

  return {
    stop() {
      stopped = true;
      worker?.terminate();
      clearInterval(plain);
    },
  };
}
