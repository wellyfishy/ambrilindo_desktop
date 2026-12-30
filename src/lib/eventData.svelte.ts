import { hostWords } from "$lib/host_words";
import { t } from "$lib/i18n.svelte";
import { untrack } from "svelte";

/** What went wrong, in words, whatever the command threw. */
export function reason(err: unknown): string {
  if (typeof err === "string") return hostWords(err);
  const message = (err as { message?: unknown } | null)?.message;
  return typeof message === "string" && message ? hostWords(message) : t("Terjadi kesalahan yang tidak dikenal.");
}

/**
 * Data of the open event, read again when the event changes. Until the first answer `loaded` is
 * false (skeleton). `error` is only set while there is nothing to show; a reload that fails keeps
 * the old data and calls `onStale`. An answer that comes after a newer question is dropped.
 */
export function eventData<T>(eventId: () => number, empty: T, read: (eventId: number) => Promise<T>, onStale: (message: string) => void) {
  let value = $state.raw<T>(empty);
  let loaded = $state(false);
  let error = $state("");
  let turn = 0;

  async function reload(): Promise<void> {
    const mine = ++turn;
    try {
      const next = await read(eventId());
      if (mine !== turn) return;
      value = next;
      loaded = true;
      error = "";
    } catch (err) {
      if (mine !== turn) return;
      console.error("Gagal memuat data event:", err);
      if (loaded && !error) onStale(t("Data terbaru belum bisa dimuat: {err}", { err: reason(err) }));
      else error = reason(err);
      loaded = true;
    }
  }

  function start() {
    value = empty;
    loaded = false;
    error = "";
    return reload();
  }

  $effect(() => {
    void eventId();
    untrack(() => void start());
    return () => {
      turn++;
    };
  });

  return {
    get value() {
      return value;
    },
    /** A change that is already saved, shown without reading everything again. */
    set value(next: T) {
      value = next;
    },
    get loaded() {
      return loaded;
    },
    get error() {
      return error;
    },
    reload,
    /** Try again after a failure, with the skeleton. */
    start,
  };
}

/** Runs the work for one row at a time: a second click while the first is being saved does nothing. */
export function onePerRow() {
  const busy = new Set<number>();
  return async (id: number, work: () => Promise<void>) => {
    if (busy.has(id)) return;
    busy.add(id);
    try {
      await work();
    } finally {
      busy.delete(id);
    }
  };
}
