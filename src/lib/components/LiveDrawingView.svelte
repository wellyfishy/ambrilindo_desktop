<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  // Drawing live: one category at a time, in ceremony order, full screen for the coaches.
  // The host draws the category first (same anti-clash drawing as the normal button), then
  // the real bracket is shown in the usual bracket template: its first-round slots shuffle
  // through the participants every few milliseconds while a big countdown runs, and all
  // lock in to the real draw at once when it reaches zero.
  // The animation never decides anything. Progress is saved, so a stopped ceremony can be
  // continued later from the next category.
  import { onDestroy, onMount } from "svelte";
  import { scale } from "svelte/transition";
  import { invoke } from "$lib/api_client";
  import type { BaganItem, DetailBaganItem, DrawingCategoryInfo, DrawingSummary, EnrichedAtletItem } from "$lib/types";
  import { drawingGroup, drawingGroupLabel, saveLiveProgress, clearLiveProgress } from "$lib/drawingOrder";
  import { getSharedAudioContext } from "$lib/sounds";
  import { computePodium, deriveBracketMeta, TREE_COL_GAP, TREE_COL_WIDTH, TREE_HEIGHT, treeWidthFor } from "$lib/bracket_layout";
  import BracketTree from "$lib/components/BracketTree.svelte";
  import { PRIMARY, SECONDARY } from "$lib/components/ListPage.svelte";
  import Segmented from "$lib/components/Segmented.svelte";
  import { reason } from "$lib/eventData.svelte";
  import { bonesOut, dim, isCalm, pop } from "$lib/motion";

  interface Props {
    eventId: number;
    eventName: string;
    /** already in ceremony order */
    categories: DrawingCategoryInfo[];
    /** continue a stopped ceremony from this category */
    startIndex?: number;
    shuffleType: string;
    vrCategoryIds: number[];
    shuffleMs: number;
    /** 0 = no timer: shuffle until the operator locks the result */
    durationMs: number;
    autoNext: boolean;
    onFinish: (summary: DrawingSummary, drawnIds: number[]) => void;
  }

  let {
    eventId,
    eventName,
    categories,
    startIndex = 0,
    shuffleType,
    vrCategoryIds,
    shuffleMs,
    durationMs,
    autoNext,
    onFinish,
  }: Props = $props();

  const HOLD_MS = 6000; // result stays this long before the next category (auto mode)
  const HOLD_POOL_MS = 5000; // with pools: each one fills the screen this long, one after the other
  const FINAL_SECONDS = 3; // last seconds of the big countdown turn red
  const INTRO_MS = 10000; // auto mode: athlete table shows this long before the draw starts
  const FLASH_MS = 900; // lock-in flash

  type Phase = "ready" | "shuffle" | "reveal" | "hold" | "error";
  interface Occupant {
    id: number | null;
    nama: string | null;
    kontingen: string | null;
    logo: string | null;
    /** seeded: the bracket draws a star next to this athlete */
    prio: boolean;
  }
  interface Slot {
    match: number; // index in the bagan's match list
    side: 1 | 2;
    real: Occupant;
  }
  interface BaganDraw {
    bagan: BaganItem;
    matches: DetailBaganItem[];
    slots: Slot[];
  }

  // svelte-ignore state_referenced_locally
  let index = $state(startIndex);
  let phase = $state<Phase>("ready");
  let paused = $state(false);
  let errorMessage = $state("");
  let draws = $state<BaganDraw[]>([]);
  let shown = $state<DetailBaganItem[][]>([]); // what the trees draw right now
  let locked = $state(0); // slots already locked to the real draw (across all bagans)
  let holdLeftMs = $state(0);
  // Shuffle countdown (timer mode). Pausing and continuing starts it again from the full time.
  let countdownLeftMs = $state(0);
  let secondsLeft = $derived(Math.max(0, Math.ceil(countdownLeftMs / 1000)));
  let countdownProgress = $derived(durationMs > 0 ? Math.max(0, Math.min(1, countdownLeftMs / durationMs)) : 0);
  let flashId = $state(0); // bumps on every lock-in, replays the flash

  // Sound for the audience: a tick every second, higher for the last 3, a chord at lock-in
  const SOUND_KEY = "ambrilindo.liveDrawing.sound";
  let soundOn = $state(readSound());
  function readSound(): boolean {
    try {
      return localStorage.getItem(SOUND_KEY) !== "0";
    } catch {
      return true;
    }
  }
  function toggleSound() {
    soundOn = !soundOn;
    try {
      localStorage.setItem(SOUND_KEY, soundOn ? "1" : "0");
    } catch {}
  }
  function tone(freq: number, durSec: number, vol = 0.18, delaySec = 0) {
    if (!soundOn) return;
    try {
      const ctx = getSharedAudioContext();
      if (!ctx) return;
      if (ctx.state === "suspended") ctx.resume().catch(() => {});
      const t = ctx.currentTime + delaySec;
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.type = "sine";
      osc.frequency.setValueAtTime(freq, t);
      gain.gain.setValueAtTime(vol, t);
      gain.gain.exponentialRampToValueAtTime(0.001, t + durSec);
      osc.connect(gain);
      gain.connect(ctx.destination);
      osc.onended = () => {
        try {
          osc.disconnect();
          gain.disconnect();
        } catch {}
      };
      osc.start(t);
      osc.stop(t + durSec);
    } catch {}
  }
  function tick(sec: number) {
    if (sec <= FINAL_SECONDS) tone(880, 0.18, 0.22);
    else tone(620, 0.08, 0.1);
  }
  function lockChord() {
    tone(1046.5, 0.6, 0.18);
    tone(1318.5, 0.6, 0.14, 0.06);
    tone(1568, 0.8, 0.12, 0.12);
  }

  // Per category, so drawing a category again replaces its numbers instead of adding to them
  const perCategory = new Map<number, DrawingSummary>();
  function totalSummary(): DrawingSummary {
    const t: DrawingSummary = { categories_processed: 0, bagans_created: 0, total_matches: 0, total_collisions: 0 };
    for (const s of perCategory.values()) {
      t.categories_processed += s.categories_processed;
      t.bagans_created += s.bagans_created;
      t.total_matches += s.total_matches;
      t.total_collisions += s.total_collisions;
    }
    return t;
  }

  let current = $derived(categories[index]);

  // Opening screen of every category: its athletes (or teams) in one table, one screen
  let athletesByCat = $state<Record<number, EnrichedAtletItem[]>>({});
  let athletesLoading = $state(true);
  let athletesError = $state("");
  let introLeftMs = $state(0);
  async function loadAthletes() {
    athletesLoading = true;
    athletesError = "";
    try {
      const all = await invoke<EnrichedAtletItem[]>("get_enriched_athletes", { eventId });
      const map: Record<number, EnrichedAtletItem[]> = {};
      for (const a of all) {
        if (a.nomor_tanding_id == null) continue;
        // a team category lists its teams only, not the members of each team (as drawn)
        if ((a.additional_code || "").toUpperCase().startsWith("MEMBER_")) continue;
        (map[a.nomor_tanding_id] ??= []).push(a);
      }
      // Grouped by kontingen, so coaches find their athletes quickly
      for (const list of Object.values(map)) {
        list.sort(
          (x, y) =>
            (x.utusan_nama || x.perguruan_nama || "").localeCompare(y.utusan_nama || y.perguruan_nama || "") ||
            (x.nama_atlet || "").localeCompare(y.nama_atlet || "")
        );
      }
      athletesByCat = map;
    } catch (e) {
      athletesError = reason(e);
    } finally {
      athletesLoading = false;
    }
  }
  let currentAthletes = $derived(current ? athletesByCat[current.id] ?? [] : []);

  // Table sized to fit one screen: the number of columns that gives the biggest letters
  const TABLE_HEAD_PX = 38;
  const TABLE_COL_GAP_PX = 16;
  let tableLayout = $derived.by(() => {
    const n = Math.max(1, currentAthletes.length);
    const height = stageH - TABLE_HEAD_PX - 8;
    const all = [1, 2, 3, 4].map((cols) => {
      const rows = Math.ceil(n / cols);
      const rowH = Math.max(16, Math.min(64, height / rows));
      const colW = (stageW - TABLE_COL_GAP_PX * (cols - 1)) / cols;
      return { cols, rows, rowH, font: Math.max(10, Math.min(30, rowH * 0.54, colW / 32)) };
    });
    // Everybody has to be on the screen, also on a small projector.
    const fits = all.filter((t) => t.rows * t.rowH <= height + 1);
    if (fits.length === 0) return all[3];
    return fits.reduce((best, fit) => (fit.font > best.font + 0.5 ? fit : best));
  });
  let totalSlots = $derived(draws.reduce((n, d) => n + d.slots.length, 0));

  let ticker: ReturnType<typeof setInterval> | null = null;
  let destroyed = false;
  let skip = false;
  let stopShuffle = $state(false); // operator locked the result (no-timer mode)
  let manualStop = $derived(durationMs <= 0);

  // Area the trees are scaled into
  let stageW = $state(1200);
  let stageH = $state(600);
  // Fill the screen: the tree's height sets the scale, and its columns are widened (not
  // stretched) to use the full width, so a wide TV has no empty sides and long names fit.
  const TREE_GAP_PX = 12;
  const POOL_LABEL_PX = 28;
  const poolName = (i: number) => t("Pool {letter}", { letter: "ABCDEFGH"[i] ?? i + 1 });
  /** The pool the operator wants to see, -1 = all of them. */
  let pickedView = $state<number | null>(null);
  let holdMs = $derived(draws.length > 1 ? HOLD_POOL_MS * draws.length : HOLD_MS);
  let holding = $derived(phase === "hold" && autoNext && index < categories.length - 1);
  let view = $derived(
    draws.length < 2 || phase !== "hold" ? -1 : pickedView ?? (holding ? Math.min(draws.length - 1, Math.floor((holdMs - holdLeftMs) / HOLD_POOL_MS)) : -1)
  );
  let onStage = $derived(draws.map((draw, i) => ({ draw, i })).filter(({ i }) => view === -1 || view === i));
  let treeCols = $derived(onStage.length > 1 && stageW / stageH > 1.6 ? 2 : 1);
  // Card width (at size 1) that shows the longest name and contingent of this category in
  // full: AKA/AO pill + gaps + padding + text, measured with the bracket's own fonts.
  let measureCtx: CanvasRenderingContext2D | null = null;
  function textWidth(text: string, font: string): number {
    if (!measureCtx) measureCtx = document.createElement("canvas").getContext("2d");
    if (!measureCtx) return text.length * 5.5;
    measureCtx.font = font;
    return measureCtx.measureText(text).width;
  }
  let neededCardWidth = $derived.by(() => {
    if (typeof document === "undefined" || draws.length === 0) return 150;
    const family = getComputedStyle(document.body).fontFamily || "sans-serif";
    let widest = 0;
    for (const d of draws) {
      for (const s of d.slots) {
        widest = Math.max(
          widest,
          textWidth(s.real.nama || "", `900 8.5px ${family}`) + 12, // + winner crown room
          textWidth(s.real.kontingen || "", `700 7px ${family}`)
        );
      }
    }
    return Math.ceil(widest + 22 + 4 + 12 + 4); // pill, gap, row padding, border
  });

  // Leading rounds with only BYEs are left out (8 athletes: play starts in round 2), so the
  // rounds that matter get the whole width. Same for every pool of the category.
  let skipRounds = $derived.by(() => {
    if (draws.length === 0) return 0;
    const firsts = draws.map((d) => Math.min(...d.slots.map((s) => d.matches[s.match].round || 1)));
    return Math.max(0, Math.min(2, Math.min(...firsts) - 1));
  });

  let treeFit = $derived.by(() => {
    const n = Math.max(1, onStage.length);
    const columns = 4 - skipRounds;
    const cols = treeCols;
    const rows = Math.ceil(n / cols);
    const boxW = (stageW - TREE_GAP_PX * (cols - 1)) / cols;
    const boxH = (stageH - TREE_GAP_PX * (rows - 1) - (n > 1 ? POOL_LABEL_PX * rows : 0)) / rows;
    let scale = boxH / TREE_HEIGHT;
    let colWidth = (boxW / scale - (columns - 1) * TREE_COL_GAP) / columns;
    if (colWidth < TREE_COL_WIDTH) {
      // narrow screen: keep the normal columns and fit the width instead
      colWidth = TREE_COL_WIDTH;
      scale = boxW / treeWidthFor(colWidth, columns);
    }
    // Bigger match cards, as big as the longest name / contingent of this category allows
    // (the card keeps the column width, so a bigger card leaves less room per letter)
    const cardScale = Math.max(1, Math.min(2.4, colWidth / Math.max(150, neededCardWidth)));
    return { scale: Math.max(0.2, scale), colWidth: Math.floor(colWidth), cardScale, columns };
  });

  function sleep(ms: number) {
    return new Promise((r) => setTimeout(r, ms));
  }

  function shuffled<T>(arr: T[]): T[] {
    const a = [...arr];
    for (let i = a.length - 1; i > 0; i--) {
      const j = Math.floor(Math.random() * (i + 1));
      [a[i], a[j]] = [a[j], a[i]];
    }
    return a;
  }

  function stopTicker() {
    if (ticker) clearInterval(ticker);
    ticker = null;
  }

  function occupant(m: DetailBaganItem, side: 1 | 2): Occupant {
    return side === 1
      ? { id: m.atlet1_id, nama: m.atlet1_nama ?? null, kontingen: m.atlet1_kontingen ?? null, logo: (m as any).atlet1_logo ?? null, prio: !!m.atlet1_is_priority }
      : { id: m.atlet2_id, nama: m.atlet2_nama ?? null, kontingen: m.atlet2_kontingen ?? null, logo: (m as any).atlet2_logo ?? null, prio: !!m.atlet2_is_priority };
  }

  function withOccupant(m: DetailBaganItem, side: 1 | 2, o: Occupant): DetailBaganItem {
    return side === 1
      ? ({ ...m, atlet1_id: o.id, atlet1_nama: o.nama, atlet1_kontingen: o.kontingen, atlet1_logo: o.logo, atlet1_is_priority: o.prio } as DetailBaganItem)
      : ({ ...m, atlet2_id: o.id, atlet2_nama: o.nama, atlet2_kontingen: o.kontingen, atlet2_logo: o.logo, atlet2_is_priority: o.prio } as DetailBaganItem);
  }

  /** Nobody there yet: an empty line, a name would look like a result. */
  const EMPTY: Occupant = { id: null, nama: "\u00A0", kontingen: "\u00A0", logo: null, prio: false };
  const clean = (m: DetailBaganItem) => {
    const left = m.atlet1_id ? m : { ...withOccupant(m, 1, EMPTY), vr1: false };
    return left.atlet2_id ? { ...left } : { ...withOccupant(left, 2, EMPTY), vr2: false };
  };

  /** The bracket with slots < lockedCount real and the rest filled from a random permutation */
  function render(lockedCount: number) {
    let k = 0;
    shown = draws.map((d) => {
      const pool = shuffled(d.slots.map((s) => s.real));
      const out = d.matches.map(clean);
      d.slots.forEach((s, i) => {
        const real = k++ < lockedCount;
        out[s.match] = withOccupant(out[s.match], s.side, real ? s.real : pool[i]);
      });
      return out;
    });
  }

  async function loadDraws(cat: DrawingCategoryInfo): Promise<BaganDraw[]> {
    const bagans = (await invoke<BaganItem[]>("get_bagans", { eventId }))
      .filter(
        (b) =>
          b.nomor_tanding_id === cat.id &&
          b.bagan_kind !== "final" &&
          b.bagan_kind !== "repechage"
      )
      .sort(
        (a, b) =>
          (a.pool_index ?? 999) - (b.pool_index ?? 999) ||
          (a.nama_bagan || "").localeCompare(b.nama_bagan || "")
      );
    const out: BaganDraw[] = [];
    for (const b of bagans) {
      const matches = (await invoke<DetailBaganItem[]>("get_detail_bagan", { baganId: b.id }))
        .filter((m) => !m.team)
        .sort((x, y) => (x.round || 0) - (y.round || 0) || (x.urutan || 0) - (y.urutan || 0));
      // Every athlete's first slot in the bracket (byes start a round later)
      const seen = new Set<number>();
      const slots: Slot[] = [];
      matches.forEach((m, i) => {
        for (const side of [1, 2] as const) {
          const id = side === 1 ? m.atlet1_id : m.atlet2_id;
          if (id && !seen.has(id)) {
            seen.add(id);
            slots.push({ match: i, side, real: occupant(m, side) });
          }
        }
      });
      if (slots.length > 0) out.push({ bagan: b, matches, slots });
    }
    return out;
  }

  async function runCategory() {
    const cat = current;
    if (!cat) return;
    stopTicker();
    paused = false;
    skip = false;
    stopShuffle = false;
    errorMessage = "";
    locked = 0;
    phase = "shuffle";
    pickedView = null;
    draws = [];
    shown = [];
    try {
      const s = await invoke<DrawingSummary>("execute_drawing_bagan", {
        eventId,
        categoryIds: [cat.id],
        shuffleType,
        vrCategoryIds: vrCategoryIds.filter((id) => id === cat.id),
      });
      perCategory.set(cat.id, s);
      draws = await loadDraws(cat);
    } catch (e) {
      phase = "error";
      errorMessage = reason(e);
      return;
    }
    if (destroyed) return;
    if (draws.length === 0) {
      phase = "error";
      errorMessage = t("Bagannya jadi, tetapi tidak ada atlet di dalamnya.");
      return;
    }

    // Shuffle: every slot shows a random participant, every shuffleMs
    render(0);
    ticker = setInterval(() => {
      if (!paused) render(0);
    }, Math.max(10, shuffleMs));
    if (manualStop) {
      // No timer: keep shuffling until the operator stops it
      while (!stopShuffle && !skip && !destroyed) await sleep(40);
    } else {
      await runCountdown();
    }
    if (destroyed) return;

    // Every slot locks in to the real draw at the same moment
    stopTicker();
    locked = totalSlots;
    render(locked);
    countdownLeftMs = 0;
    phase = "reveal";
    flashId += 1;
    lockChord();
    saveLiveProgress(eventId, categories, index + 1);
    await sleep(FLASH_MS);
    if (destroyed) return;
    startHold();
  }

  /**
   * Counts down durationMs while the slots shuffle. Pausing freezes the shuffle; when the
   * operator continues, the countdown starts again from the full time that was set.
   */
  async function runCountdown() {
    countdownLeftMs = durationMs;
    let last = performance.now();
    let wasPaused = false;
    let lastSec = Math.ceil(durationMs / 1000);
    tick(lastSec);
    while (countdownLeftMs > 0 && !destroyed && !skip) {
      await sleep(40);
      const now = performance.now();
      if (paused) {
        wasPaused = true;
        countdownLeftMs = durationMs; // shows the time it will restart from
        last = now;
        continue;
      }
      if (wasPaused) {
        wasPaused = false;
        countdownLeftMs = durationMs;
        lastSec = Math.ceil(durationMs / 1000);
        last = now;
        tick(lastSec);
        continue;
      }
      countdownLeftMs = Math.max(0, countdownLeftMs - (now - last));
      last = now;
      const sec = Math.ceil(countdownLeftMs / 1000);
      if (sec !== lastSec && sec > 0) tick(sec);
      lastSec = sec;
    }
  }

  async function startHold() {
    phase = "hold";
    skip = false;
    if (index >= categories.length - 1) {
      clearLiveProgress(eventId);
      return;
    }
    if (!autoNext) return;
    holdLeftMs = holdMs;
    const myIndex = index;
    let lastTick = performance.now();
    while (holdLeftMs > 0 && !destroyed && phase === "hold" && index === myIndex) {
      await sleep(100);
      const now = performance.now();
      const elapsed = now - lastTick;
      lastTick = now;
      if (!paused) holdLeftMs = Math.max(0, holdLeftMs - elapsed);
    }
    if (!destroyed && phase === "hold" && index === myIndex) next();
  }

  function next() {
    stopTicker();
    paused = false;
    if (index >= categories.length - 1) {
      stop();
      return;
    }
    index += 1;
    showIntro();
  }

  /** Athlete table of the current category; in auto mode the draw starts by itself */
  async function showIntro() {
    phase = "ready";
    draws = [];
    shown = [];
    introLeftMs = 0;
    if (!autoNext) return;
    introLeftMs = INTRO_MS;
    const myIndex = index;
    let lastTick = performance.now();
    while (introLeftMs > 0 && !destroyed && phase === "ready" && index === myIndex) {
      await sleep(100);
      const now = performance.now();
      const elapsed = now - lastTick;
      lastTick = now;
      if (!paused) introLeftMs = Math.max(0, introLeftMs - elapsed);
    }
    if (!destroyed && phase === "ready" && index === myIndex) runCategory();
  }

  function redraw() {
    // Back to the athlete table: seeds can be changed, then "Mulai Undi" draws again
    // (the host replaces a category's bracket when it is drawn again, no results yet)
    stopTicker();
    phase = "ready";
    draws = [];
    shown = [];
    introLeftMs = 0;
    paused = false;
  }

  // ---- Seeded athletes (is_priority): far apart in the draw, star in the bracket ----
  let seedError = $state("");
  let seedSaving = $state<Record<number, boolean>>({});
  let seedCount = $derived(currentAthletes.filter((a) => a.is_priority).length);
  async function toggleSeed(a: EnrichedAtletItem) {
    if (phase !== "ready" || seedSaving[a.id] || a.nomor_tanding_id == null) return;
    const next = !a.is_priority;
    const catId = a.nomor_tanding_id;
    const setLocal = (v: boolean) => {
      athletesByCat = {
        ...athletesByCat,
        [catId]: (athletesByCat[catId] ?? []).map((x) => (x.id === a.id ? { ...x, is_priority: v } : x)),
      };
    };
    seedError = "";
    setLocal(next);
    seedSaving = { ...seedSaving, [a.id]: true };
    try {
      await invoke("toggle_athlete_priority", { id: a.id, isPriority: next });
    } catch (e) {
      seedError = t("Unggulan belum tersimpan: {e}", { e: reason(e) });
      setLocal(!next);
    } finally {
      seedSaving = { ...seedSaving, [a.id]: false };
    }
  }

  function skipAnimation() {
    skip = true;
  }

  function stop() {
    if (destroyed) return;
    stopTicker();
    destroyed = true;
    onFinish(totalSummary(), [...perCategory.keys()]);
  }

  let fullscreen = $state(!!document.fullscreenElement);
  function toggleFullscreen() {
    if (!document.fullscreenElement) document.documentElement.requestFullscreen?.().catch(() => {});
    else document.exitFullscreen?.().catch(() => {});
  }

  let isLast = $derived(index >= categories.length - 1);
  let canPause = $derived(phase === "ready" ? introLeftMs > 0 : phase === "hold" ? holding : phase !== "error" && shown.length > 0);

  /** A button clicked with the mouse gives the keyboard back: Space and Enter stay the shortcuts. */
  function letGo(e: MouseEvent) {
    if (e.detail > 0) (document.activeElement as HTMLElement | null)?.blur();
  }

  function onKey(e: KeyboardEvent) {
    if (e.repeat || destroyed) return;
    const target = e.target as HTMLElement | null;
    if (
      target instanceof HTMLInputElement ||
      target instanceof HTMLTextAreaElement ||
      target instanceof HTMLSelectElement ||
      target instanceof HTMLButtonElement ||
      target?.isContentEditable ||
      target?.closest?.('[role="checkbox"]')
    ) {
      return;
    }
    if (e.key === " ") {
      if (canPause) {
        e.preventDefault();
        paused = !paused;
      }
    } else if (e.key === "Enter" || e.key === "ArrowRight") {
      e.preventDefault();
      if (phase === "ready" && currentAthletes.length > 0) runCategory();
      else if (phase === "shuffle" && manualStop && !stopShuffle) stopShuffle = true;
      else if ((phase === "shuffle" || phase === "reveal") && shown.length > 0) skipAnimation();
      else if (phase === "hold") next();
    }
  }

  let stageEl: HTMLDivElement | null = $state(null);
  let resizeObs: ResizeObserver | null = null;
  onMount(() => {
    window.addEventListener("keydown", onKey);
    loadAthletes();
    if (stageEl) {
      resizeObs = new ResizeObserver(([e]) => {
        stageW = e.contentRect.width;
        stageH = e.contentRect.height;
      });
      resizeObs.observe(stageEl);
    }
  });
  onDestroy(() => {
    destroyed = true;
    stopTicker();
    resizeObs?.disconnect();
    window.removeEventListener("keydown", onKey);
  });
</script>

<svelte:document onfullscreenchange={() => (fullscreen = !!document.fullscreenElement)} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div in:dim|global out:dim|global onclick={letGo} class="fixed inset-0 z-[70] bg-[#0d0e12] text-zinc-100 flex flex-col font-sans select-none" aria-label={t("Drawing live {name}", { name: eventName })}>
  <!-- For the audience: every category in ceremony order -->
  <div class="flex gap-1 shrink-0 px-4 pt-3" aria-hidden="true">
    {#each categories as c, i (c.id)}
      <div class="h-1.5 min-w-0 flex-1 rounded-full transition-colors duration-300 {i < index || (i === index && phase === 'hold') ? 'bg-emerald-500' : i === index ? 'bg-amber-400' : 'bg-white/[0.12]'}"></div>
    {/each}
  </div>

  {#if current}
    <header class="px-4 pt-2 h-[92px] flex items-center gap-5 shrink-0">
      <img src="/img/ambrilindo-logo-dark.png" alt="Ambrilindo" class="h-14 w-auto shrink-0 object-contain" />
      {#key current.id}
        <div in:pop class="@container flex-1 min-w-0 origin-left">
          <!-- As big as the whole name allows: about 0.65em per capital. -->
          <h2 style="font-size: clamp(20px, {100 / (0.65 * Math.max(20, (current.nama_nomor_tanding || '').length))}cqw, 2.6vw)" class="font-black tracking-tight text-white leading-tight truncate" title={current.nama_nomor_tanding}>{current.nama_nomor_tanding}</h2>
          <p class="text-[clamp(15px,1.25vw,22px)] font-semibold text-zinc-300 tabular-nums">
            <span class="text-amber-300">{t("Nomor tanding {i} dari {n}", { i: index + 1, n: categories.length })}</span>, {current.athlete_count} {current.is_beregu ? t("tim", { n: current.athlete_count }) : t("atlet", { n: current.athlete_count })}{#if phase === "ready" && seedCount > 0}{t(", {n} unggulan", { n: seedCount })}{/if}
            {#if view >= 0}{#key view}<span in:pop class="inline-block ml-3 px-3 rounded-lg bg-amber-300 text-black font-black">{poolName(view)}</span>{/key}{/if}
          </p>
        </div>
      {/key}
      {#if phase === "shuffle" && !manualStop && shown.length > 0}
        <div class="ld-ring" class:is-final={!paused && secondsLeft <= FINAL_SECONDS} class:is-paused={paused} role="timer" aria-label={t("Sisa {n} detik", { n: secondsLeft })}>
          <svg class="ld-ring-turn" viewBox="0 0 100 100" aria-hidden="true">
            <circle class="ld-ring-track" cx="50" cy="50" r="44" />
            <circle class="ld-ring-bar" cx="50" cy="50" r="44" style="stroke-dashoffset: {276.46 * (1 - countdownProgress)}" />
          </svg>
          {#key secondsLeft}
            <span class="ld-ring-num">{secondsLeft}</span>
          {/key}
        </div>
      {:else if (phase === "reveal" || phase === "hold") && shown.length > 0}
        <div class="ld-ring is-done" role="img" aria-label={t("Sudah drawing")}>
          <svg viewBox="0 0 100 100" aria-hidden="true"><circle class="ld-ring-track" cx="50" cy="50" r="44" /></svg>
          <svg class="ld-ring-check" viewBox="0 0 24 24" fill="none" stroke="currentColor" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="3" d="M5 13l4 4L19 7" /></svg>
        </div>
      {/if}
      <img src="/img/forki-logo.png" alt="FORKI" class="h-14 w-auto shrink-0 object-contain" />
    </header>
  {/if}

  <!-- Stage: the brackets -->
  <div bind:this={stageEl} class="relative flex-1 min-h-0 mx-4 my-2 overflow-hidden">
    {#if phase === "ready"}
      {#if athletesLoading}
        <div out:bonesOut class="bones absolute inset-0 grid grid-cols-2 gap-x-4 gap-y-2 content-start" aria-hidden="true">
          {#each Array.from({ length: 16 }) as _, i (i)}<div class="bone h-12"></div>{/each}
        </div>
        <p class="sr-only" role="status">{t("Memuat atlet")}</p>
      {:else if athletesError}
        <div class="h-full flex flex-col items-center justify-center gap-5 text-center">
          <p class="text-lg text-rose-200 max-w-2xl" role="alert">{athletesError}</p>
          <button type="button" onclick={loadAthletes} class={PRIMARY}>{t("Coba lagi")}</button>
        </div>
      {:else if currentAthletes.length === 0}
        <p class="h-full flex items-center justify-center text-xl font-semibold text-zinc-300">{t("Belum ada atlet di nomor tanding ini")}</p>
      {:else}
        {@const L = tableLayout}
        {#key current?.id}
          <div class="h-full flex flex-col" style="font-size: {L.font}px;">
            <div class="grid shrink-0" style="grid-template-columns: repeat({L.cols}, minmax(0, 1fr)); column-gap: {TABLE_COL_GAP_PX}px; height: {TABLE_HEAD_PX}px;">
              {#each Array.from({ length: L.cols }) as _, c (c)}
                <div class="ld-th">
                  <span>{t("No")}</span>
                  <span>{current?.is_beregu ? t("Tim") : t("Nama")}</span>
                  <span>{t("Kontingen", { ctx: "satu" })}</span>
                  <svg class="w-5 h-5 justify-self-center text-amber-300" viewBox="0 0 24 24" fill="currentColor" role="img" aria-label={t("Unggulan")}><path d="M12 2l3.09 6.26L22 9.27l-5 4.87 1.18 6.88L12 17.77l-6.18 3.25L7 14.14 2 9.27l6.91-1.01L12 2z" /></svg>
                </div>
              {/each}
            </div>
            <div
              class="grid flex-1 min-h-0 content-start"
              style="grid-auto-flow: column; grid-template-columns: repeat({L.cols}, minmax(0, 1fr)); grid-template-rows: repeat({L.rows}, {L.rowH}px); column-gap: {TABLE_COL_GAP_PX}px;"
            >
              {#each currentAthletes as a, i (a.id)}
                <div class="ld-tr" class:is-odd={(i % L.rows) % 2 === 1} class:is-seed={a.is_priority} style="--d: {(i % L.rows) * 14 + Math.floor(i / L.rows) * 60}ms;">
                  <span class="ld-no">{i + 1}</span>
                  <span class="ld-name">{a.nama_atlet || "-"}</span>
                  <span class="ld-club">{a.utusan_nama || a.perguruan_nama || "-"}</span>
                  <button
                    type="button"
                    role="checkbox"
                    aria-checked={a.is_priority}
                    aria-label={t("Unggulan {name}", { name: a.nama_atlet })}
                    title={a.is_priority ? t("Batal jadi unggulan") : t("Jadikan unggulan")}
                    disabled={seedSaving[a.id]}
                    onclick={() => toggleSeed(a)}
                    class="ld-seed"
                    class:is-on={a.is_priority}
                  ><svg viewBox="0 0 24 24" stroke-width="2" stroke-linejoin="round" aria-hidden="true"><path d="M12 2l3.09 6.26L22 9.27l-5 4.87 1.18 6.88L12 17.77l-6.18 3.25L7 14.14 2 9.27l6.91-1.01L12 2z" /></svg></button>
                </div>
              {/each}
            </div>
          </div>
        {/key}
      {/if}
    {:else if phase === "error"}
      <div in:pop class="h-full flex flex-col items-center justify-center gap-5 text-center">
        <p class="text-2xl font-black text-white">{t("Drawing ini belum berhasil")}</p>
        <p class="text-base text-rose-200 max-w-2xl select-text" role="alert">{errorMessage}</p>
        <button type="button" onclick={runCategory} class={PRIMARY}>{t("Drawing lagi")}</button>
      </div>
    {:else if shown.length === 0}
      <p class="h-full flex items-center justify-center text-2xl font-black text-white working" role="status">{t("Drawing…")}</p>
    {:else}
      <!-- Built anew when the result locks in: after thousands of quick changes the browser can leave
           pieces of an older picture behind. -->
      {#key `${view}-${flashId}`}
        <!-- Fills the stage: it may not grow past its own size, the edges would be cut off. -->
        <div in:scale={{ start: 0.95, duration: isCalm() ? 0 : 280 }} class="h-full grid content-center justify-center" style="gap: {TREE_GAP_PX}px; grid-template-columns: repeat({treeCols}, max-content);">
          {#each onStage as { draw: d, i } (d.bagan.id)}
            {@const meta = deriveBracketMeta(d.bagan.nama_bagan || "", d.bagan.pool)}
            {@const treeW = treeWidthFor(treeFit.colWidth, treeFit.columns)}
            <div class="flex flex-col">
              {#if onStage.length > 1}
                <div class="text-lg font-black text-amber-300 leading-none" style="height: {POOL_LABEL_PX}px;">{poolName(i)}</div>
              {/if}
              <div class="overflow-hidden" style="width: {treeW * treeFit.scale}px; height: {TREE_HEIGHT * treeFit.scale}px;">
                <div class="relative" style="transform: scale({treeFit.scale}); transform-origin: top left; width: {treeW}px; height: {TREE_HEIGHT}px;">
                  <BracketTree
                    matches={shown[i] || d.matches}
                    {meta}
                    podium={computePodium(d.matches, meta)}
                    theme="dark"
                    colWidth={treeFit.colWidth}
                    showPodium={false}
                    cardScale={treeFit.cardScale}
                    hideScores
                    {skipRounds}
                  />
                </div>
              </div>
            </div>
          {/each}
        </div>
      {/key}
    {/if}
    <!-- Giant countdown over the shuffling bracket, every second (red for the last ones) -->
    {#if phase === "shuffle" && !manualStop && !paused && shown.length > 0 && secondsLeft > 0}
      {#key secondsLeft}
        <div class="ld-final" class:is-final={secondsLeft <= FINAL_SECONDS} aria-hidden="true">{secondsLeft}</div>
      {/key}
    {/if}
    {#if paused && phase === "shuffle"}
      <div class="ld-paused" aria-hidden="true">
        <span class="text-[min(16vh,14vw)] font-black leading-none text-white">{t("Jeda")}</span>
        {#if !manualStop}<span class="text-xl font-semibold text-amber-300">{t("Nanti dihitung lagi dari {n} detik", { n: Math.round(durationMs / 1000) })}</span>{/if}
      </div>
    {/if}
    <!-- Lock-in flash: every slot shows its real athlete at the same moment -->
    {#key flashId}
      {#if flashId > 0}
        <div class="ld-flash" aria-hidden="true"></div>
      {/if}
    {/key}
  </div>

  <!-- For the operator: every control in one bar that never moves -->
  <footer class="px-4 h-[68px] bg-[#14161b] border-t border-white/[0.1] flex items-center gap-2 shrink-0">
    {#if !(phase === "hold" && isLast)}
      <button type="button" onclick={stop} class="{SECONDARY} !h-11">{perCategory.size === 0 && phase === "ready" ? t("Tutup") : t("Tutup, teruskan nanti")}</button>
    {/if}
    <button type="button" onclick={toggleSound} aria-pressed={soundOn} aria-label={t("Suara")} title={soundOn ? t("Matikan suara") : t("Nyalakan suara")} class="{SECONDARY} !h-11 !w-11 !px-0 justify-center {soundOn ? '' : '!text-zinc-400'}">
      <svg class="w-5 h-5" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M11 5L6 9H3v6h3l5 4V5z" />{#if soundOn}<path d="M15.5 8.5a5 5 0 010 7M18.5 5.5a9 9 0 010 13" />{:else}<path d="M16 9l6 6M22 9l-6 6" />{/if}</svg>
    </button>
    <button type="button" onclick={toggleFullscreen} aria-pressed={fullscreen} aria-label={t("Layar penuh")} title={fullscreen ? t("Keluar dari layar penuh") : t("Layar penuh")} class="{SECONDARY} !h-11 !w-11 !px-0 justify-center">
      <svg class="w-5 h-5" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d={fullscreen ? "M9 4v5H4M15 4v5h5M9 20v-5H4M15 20v-5h5" : "M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5"} /></svg>
    </button>

    <p class="flex-1 min-w-0 px-3 text-[15px] font-semibold text-zinc-300 truncate tabular-nums {seedError ? '!text-rose-300' : ''}">
      {#if seedError}
        {seedError}
      {:else if paused}
        {t("Dijeda")}
      {:else if phase === "ready" && currentAthletes.length > 0}
        {introLeftMs > 0 ? t("Drawing mulai {n} detik lagi", { n: Math.ceil(introLeftMs / 1000) }) : t("Klik bintang untuk memilih unggulan")}
      {:else if phase === "hold" && !isLast}
        {t("Berikutnya{when}: {name}", { when: holding ? ` ${t("{n} detik lagi", { n: Math.ceil(holdLeftMs / 1000) })}` : "", name: categories[index + 1].nama_nomor_tanding })}
      {:else if phase === "hold"}
        {t("Semua nomor tanding sudah drawing")}
      {/if}
    </p>

    {#if phase === "hold" && draws.length > 1}
      <Segmented label={t("Pool yang tampil")} value={view} onpick={(v) => (pickedView = v)} options={[{ value: -1, label: t("Semua") }, ...draws.map((_, i) => ({ value: i, label: poolName(i) }))]} />
    {/if}
    {#if canPause}
      <button type="button" onclick={() => (paused = !paused)} aria-keyshortcuts="Space" title={t("Spasi")} class="{SECONDARY} !h-11 {paused ? '!bg-white !text-black' : ''}">{paused ? t("Teruskan") : t("Jeda")}</button>
    {/if}
    {#if phase === "ready" || phase === "error"}
      {#if !isLast}<button type="button" onclick={next} class="{SECONDARY} !h-11">{t("Lewati nomor tanding ini")}</button>{/if}
      {#if phase === "ready"}<button type="button" onclick={runCategory} disabled={currentAthletes.length === 0} title={t("Enter")} class="{PRIMARY} !h-11 !px-7">{t("Drawing sekarang")}</button>{/if}
    {:else if phase === "shuffle" || phase === "reveal"}
      <button type="button" onclick={() => (manualStop ? (stopShuffle = true) : skipAnimation())} disabled={shown.length === 0 || phase === "reveal"} title={t("Enter")} class="{manualStop ? PRIMARY : SECONDARY} !h-11 !px-7">{t("Tampilkan hasil")}</button>
    {:else}
      <button type="button" onclick={redraw} class="{SECONDARY} !h-11">{t("Drawing ulang")}</button>
      <button type="button" onclick={next} title={t("Enter")} class="{PRIMARY} !h-11 !px-7">{isLast ? t("Selesai") : t("Nomor tanding berikutnya")}</button>
    {/if}
  </footer>
</div>

<style>
  /* Countdown ring next to the category name */
  .ld-ring {
    position: relative;
    width: 80px;
    height: 80px;
    flex-shrink: 0;
    display: grid;
    place-items: center;
    color: #fbbf24;
  }
  .ld-ring svg:not(.ld-ring-check) {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
  }
  .ld-ring-turn {
    transform: rotate(-90deg);
  }
  .ld-ring-track {
    fill: rgba(255, 255, 255, 0.04);
    stroke: rgba(255, 255, 255, 0.1);
    stroke-width: 7;
  }
  .ld-ring-bar {
    fill: none;
    stroke: currentColor;
    stroke-width: 7;
    stroke-linecap: round;
    stroke-dasharray: 276.46;
    transition: stroke-dashoffset 80ms linear;
    filter: drop-shadow(0 0 6px currentColor);
  }
  .ld-ring-num {
    position: relative;
    font-size: 34px;
    font-variant-numeric: tabular-nums;
    font-weight: 900;
    line-height: 1;
    color: #ffffff;
    animation: ld-num-pop 360ms cubic-bezier(0.2, 1.4, 0.4, 1);
  }
  .ld-ring.is-final { color: #ef4444; animation: ld-pulse 1s ease-in-out infinite; }
  .ld-ring.is-paused { color: #71717a; }
  .ld-ring.is-paused .ld-ring-num { color: #a1a1aa; animation: none; }
  .ld-ring.is-done { color: #34d399; }
  .ld-ring.is-done .ld-ring-track { stroke: #34d399; }
  .ld-ring-check {
    position: relative;
    width: 38px;
    height: 38px;
    color: #34d399;
    animation: ld-num-pop 420ms cubic-bezier(0.2, 1.4, 0.4, 1);
  }

  /* Giant last seconds over the stage */
  .ld-final {
    position: absolute;
    inset: 0;
    z-index: 20;
    display: grid;
    place-items: center;
    pointer-events: none;
    font-weight: 900;
    font-size: min(46vh, 40vw);
    line-height: 1;
    color: #ffffff;
    text-shadow:
      0 0 40px rgba(251, 191, 36, 0.85),
      0 0 120px rgba(251, 191, 36, 0.45);
    animation: ld-final 1s ease-out forwards;
    opacity: 0;
  }
  .ld-final.is-final {
    text-shadow:
      0 0 40px rgba(239, 68, 68, 0.9),
      0 0 120px rgba(239, 68, 68, 0.6);
  }

  /* Opening athlete table (one screen, readable from the hall) */
  .ld-th,
  .ld-tr {
    display: grid;
    grid-template-columns: 2.6em minmax(0, 1.25fr) minmax(0, 1fr) 2.2em;
    align-items: center;
    column-gap: 0.7em;
    padding: 0 0.7em;
  }
  .ld-th {
    font-weight: 700;
    color: #d4d4d8;
    background: #111215;
    border: 1px solid rgba(255, 255, 255, 0.08);
    border-radius: 10px;
  }
  .ld-th > span { font-size: 14px; }
  .ld-th > span:first-child { text-align: right; }
  .ld-tr {
    min-width: 0;
    height: 100%;
    border-radius: 8px;
    border-bottom: 1px solid rgba(255, 255, 255, 0.05);
    animation: ld-row-in 420ms ease-out both;
    animation-delay: var(--d, 0ms);
  }
  .ld-tr.is-odd { background: rgba(255, 255, 255, 0.035); }
  .ld-tr.is-seed { background: rgba(251, 191, 36, 0.12); box-shadow: inset 3px 0 0 #fbbf24; }
  .ld-tr.is-seed .ld-name { color: #fde68a; }
  /* Seeded: an empty or a filled star */
  .ld-seed {
    justify-self: center;
    width: 100%;
    height: 100%;
    display: grid;
    place-items: center;
    border-radius: 6px;
    cursor: pointer;
  }
  .ld-seed svg {
    width: 1.25em;
    height: 1.25em;
    min-width: 16px;
    fill: transparent;
    stroke: #71717a;
    transition: fill 120ms, stroke 120ms;
  }
  .ld-seed:hover svg { stroke: #fbbf24; }
  .ld-seed.is-on svg { fill: #fbbf24; stroke: #fbbf24; }
  .ld-seed:focus-visible { outline: 2px solid #fff; }
  .ld-seed:disabled { opacity: 0.5; cursor: progress; }
  .ld-no {
    font-weight: 800;
    font-variant-numeric: tabular-nums;
    color: #a1a1aa;
    text-align: right;
  }
  .ld-name {
    font-weight: 900;
    color: #ffffff;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .ld-club {
    font-weight: 700;
    font-size: 0.88em;
    color: #d4d4d8;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  @keyframes ld-row-in {
    0% { opacity: 0; transform: translateY(6px); }
    100% { opacity: 1; transform: translateY(0); }
  }

  /* Paused: the countdown will start again from the full time */
  .ld-paused {
    position: absolute;
    inset: 0;
    z-index: 20;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 14px;
    pointer-events: none;
    background: rgba(13, 14, 18, 0.55);
    backdrop-filter: blur(2px);
  }
  /* Lock-in flash */
  .ld-flash {
    position: absolute;
    inset: 0;
    z-index: 25;
    pointer-events: none;
    background: radial-gradient(circle at center, rgba(255, 255, 255, 0.85) 0%, rgba(251, 191, 36, 0.35) 40%, rgba(251, 191, 36, 0) 75%);
    animation: ld-flash 900ms ease-out forwards;
  }

  @media (prefers-reduced-motion: reduce) {
    .ld-tr,
    .ld-ring,
    .ld-ring-num,
    .ld-ring-check { animation: none; }
    .ld-final { animation: none; opacity: 0.85; }
    .ld-flash { display: none; }
  }

  @keyframes ld-num-pop {
    0% { transform: scale(1.6); opacity: 0; }
    100% { transform: scale(1); opacity: 1; }
  }
  @keyframes ld-pulse {
    0%, 100% { transform: scale(1); }
    50% { transform: scale(1.08); }
  }
  @keyframes ld-final {
    0% { transform: scale(1.8); opacity: 0; }
    18% { transform: scale(1); opacity: 0.95; }
    75% { opacity: 0.85; }
    100% { transform: scale(0.7); opacity: 0; }
  }
  @keyframes ld-flash {
    0% { opacity: 0; }
    15% { opacity: 1; }
    100% { opacity: 0; }
  }
</style>
