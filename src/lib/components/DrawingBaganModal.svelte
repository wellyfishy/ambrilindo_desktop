<script lang="ts" module>
  const LIVE_KEY = "ambrilindo.liveDrawing";
  /** Settings of the live drawing, remembered on this device. */
  function readLive() {
    const d = { enabled: false, shuffleMs: 20, durationSec: 5, autoNext: true };
    try {
      return { ...d, ...JSON.parse(localStorage.getItem(LIVE_KEY) || "{}") };
    } catch {
      return d;
    }
  }
  const OFFICIAL = /KADET|JUNIOR|U-?21|UNDER|SENIOR/;
  const capital = (s: string) => s.charAt(0) + s.slice(1).toLowerCase();
</script>

<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import { onMount, tick } from "svelte";
  import { slide } from "svelte/transition";
  import { invoke } from "$lib/api_client";
  import type { BaganItem, DrawingCategoryInfo, DrawingSummary } from "$lib/types";
  import { canon } from "$lib/category_name";
  import { drawingBlocked, filterActiveVrCategoryIds, initialDrawingSelection } from "$lib/bagan_helpers";
  import { isFestivalName } from "$lib/bracket_layout";
  import { reason } from "$lib/eventData.svelte";
  import { bonesOut, dealChildren, glideHeight, isCalm, pop, swapIn, swapOut } from "$lib/motion";
  import {
    clearLiveProgress,
    drawingGroup,
    drawingGroupLabel,
    loadLiveProgress,
    saveLiveProgress,
    sortForDrawing,
    type LiveDrawingProgress,
  } from "$lib/drawingOrder";
  import DeleteDialog from "./DeleteDialog.svelte";
  import Dialog, { FIELD } from "./Dialog.svelte";
  import DrawingDone from "./DrawingDone.svelte";
  import Fold from "./Fold.svelte";
  import { PRIMARY, SECONDARY } from "./ListPage.svelte";
  import LiveDrawingView from "./LiveDrawingView.svelte";
  import Segmented from "./Segmented.svelte";
  import Tick from "./Tick.svelte";

  interface Props {
    eventId: number;
    eventName?: string;
    /** Results of this event go to the web by themselves. */
    liveSync?: boolean;
    /** Opened from this category: only this one is chosen. */
    initialCategoryId?: number;
    onClose: () => void;
    /** Brackets changed: read them again, and open one of them. */
    onComplete: (opts?: { focusCategoryId?: number; silentToast?: boolean }) => void;
    onShowToast?: (msg: string) => void;
  }

  let { eventId, eventName = t("Event"), liveSync = false, initialCategoryId, onClose, onComplete, onShowToast }: Props = $props();

  type Step = "pick" | "draw" | "done";
  type Tab = "new" | "all" | "drawn" | "played";
  const STEPS: Step[] = ["pick", "draw", "done"];

  let categories = $state.raw<DrawingCategoryInfo[]>([]);
  let loaded = $state(false);
  let loadError = $state("");
  let error = $state("");
  let busy = $state(false);

  let step = $state<Step>("pick");
  /** The side the new step comes from. */
  let from = $state<-1 | 1>(1);
  function goto(next: Step) {
    from = STEPS.indexOf(next) > STEPS.indexOf(step) ? 1 : -1;
    step = next;
    error = "";
  }

  // ---- Step 1: which categories ----
  let tab = $state<Tab>("all");
  let search = $state("");
  let chosen = $state.raw<number[]>([]);

  const isNew = (c: DrawingCategoryInfo) => c.bagan_count === 0 && !drawingBlocked(c);
  const played = (c: DrawingCategoryInfo) => (c.finished_matches ?? 0) > 0;
  const inTab: Record<Tab, (c: DrawingCategoryInfo) => boolean> = {
    new: (c) => c.bagan_count === 0,
    all: () => true,
    drawn: (c) => c.bagan_count > 0 && !played(c),
    played,
  };
  let ordered = $derived(sortForDrawing(categories));
  let found = $derived.by(() => {
    const q = search.trim().toLowerCase();
    return q ? ordered.filter((c) => c.nama_nomor_tanding.toLowerCase().includes(q)) : ordered;
  });
  let shown = $derived(found.filter(inTab[tab]));
  let free = $derived(shown.filter((c) => !drawingBlocked(c)));
  let freeChosen = $derived(free.filter((c) => chosen.includes(c.id)).length);
  /** Chosen categories in the order of the ceremony: kata, kata beregu, kumite, kumite beregu. */
  let picked = $derived(ordered.filter((c) => chosen.includes(c.id)));
  let replaced = $derived(picked.filter((c) => c.bagan_count > 0));

  function toggle(c: DrawingCategoryInfo) {
    if (drawingBlocked(c)) return;
    chosen = chosen.includes(c.id) ? chosen.filter((id) => id !== c.id) : [...chosen, c.id];
  }
  function toggleShown() {
    const ids = free.map((c) => c.id);
    chosen = freeChosen === free.length ? chosen.filter((id) => !ids.includes(id)) : [...new Set([...chosen, ...ids])];
  }

  // ---- Step 2: how ----
  let vrIds = $state.raw<number[]>([]);
  let shuffleType = $state<"both" | "kontingen" | "perguruan">("both");
  let live = $state(readLive());
  $effect(() => {
    const snapshot = JSON.stringify(live);
    try {
      localStorage.setItem(LIVE_KEY, snapshot);
    } catch {}
  });
  /** The countdown to come back to after "Tombol". */
  let seconds = $state(Number(readLive().durationSec) || 5);
  function setSeconds(n: number) {
    seconds = Math.max(1, Math.min(600, Math.round(n) || 1));
    live.durationSec = seconds;
  }

  let kumite = $derived(picked.filter((c) => c.is_kumite));
  let vrOn = $derived(kumite.filter((c) => vrIds.includes(c.id)));
  let vrPreset = $derived.by(() => {
    if (vrOn.length === 0) return "none";
    if (vrOn.length === kumite.length) return "all";
    return kumite.every((c) => vrIds.includes(c.id) === OFFICIAL.test(canon(c.nama_nomor_tanding))) ? "official" : null;
  });
  function setVr(preset: string) {
    const others = vrIds.filter((id) => !kumite.some((c) => c.id === id));
    const on = preset === "all" ? kumite : preset === "official" ? kumite.filter((c) => OFFICIAL.test(canon(c.nama_nomor_tanding))) : [];
    vrIds = [...others, ...on.map((c) => c.id)];
  }
  const APART = $derived({ both: t("kontingen dan perguruan"), kontingen: t("kontingen"), perguruan: t("perguruan") });
  let nowSet = $derived([
    ...(kumite.length > 0 ? [vrOn.length === 0 ? t("Tanpa video review") : t("Video review di {n} dari {total} nomor tanding kumite", { n: vrOn.length, total: kumite.length })] : []),
    t("Dipisah menurut {by}", { by: APART[shuffleType] }),
  ]);

  async function load(): Promise<void> {
    try {
      categories = await invoke<DrawingCategoryInfo[]>("get_drawing_eligible_categories", { eventId });
      // Whatever became locked or lost its athletes meanwhile is not chosen any more.
      chosen = chosen.filter((id) => categories.some((c) => c.id === id && !drawingBlocked(c)));
      loadError = "";
    } catch (err) {
      if (loaded && !loadError) error = t("Nomor tanding belum bisa dimuat: {err}", { err: reason(err) });
      else loadError = reason(err);
    }
    loaded = true;
  }

  async function start() {
    loaded = false;
    loadError = "";
    await load();
    if (loadError) return;
    const drawable = categories.filter((c) => !drawingBlocked(c));
    chosen = initialDrawingSelection(drawable, initialCategoryId);
    vrIds = categories.filter((c) => c.is_kumite && c.has_vr).map((c) => c.id);
    if (drawable.some((c) => c.id === initialCategoryId)) goto("draw");
    else if (!initialCategoryId && categories.some(isNew)) tab = "new";
    if (!initialCategoryId) return;
    await tick();
    document.getElementById(`drawing-category-${initialCategoryId}`)?.scrollIntoView({ block: "center" });
  }

  // ---- Drawing ----
  let askReplace = $state(false);
  let result = $state.raw<{ summary: DrawingSummary; drawn: DrawingCategoryInfo[]; stoppedLive: boolean } | null>(null);

  function begin() {
    if (picked.length === 0) return;
    if (replaced.length > 0) askReplace = true;
    else void draw();
  }

  async function draw() {
    askReplace = false;
    if (live.enabled) {
      startLive(picked, 0);
      return;
    }
    busy = true;
    error = "";
    const drawn = picked;
    const ids = drawn.map((c) => c.id);
    try {
      const summary = await invoke<DrawingSummary>("execute_drawing_bagan", {
        eventId,
        categoryIds: ids,
        shuffleType,
        vrCategoryIds: filterActiveVrCategoryIds(vrIds, ids, categories),
      });
      finish(summary, drawn);
    } catch (err) {
      error = reason(err);
    } finally {
      busy = false;
    }
  }

  /** The brackets are saved: the page behind shows them at once, however this dialog is closed. */
  function finish(summary: DrawingSummary, drawn: DrawingCategoryInfo[], stoppedLive = false) {
    result = { summary, drawn, stoppedLive };
    goto("done");
    onComplete({ silentToast: true });
  }

  function openBagan(categoryId: number) {
    onComplete({ focusCategoryId: categoryId, silentToast: true });
    onClose();
  }

  // ---- Live: one category at a time on the big screen ----
  let ceremony = $state.raw<{ categories: DrawingCategoryInfo[]; at: number } | null>(null);
  /** Stopped earlier on this device. */
  let stopped = $state.raw<LiveDrawingProgress | null>(null);
  let resumable = $derived((stopped?.ids ?? []).map((id) => categories.find((c) => c.id === id)).filter((c): c is DrawingCategoryInfo => !!c && !played(c)));
  /** The first one still waiting; a category that is gone or has played is passed over. */
  let resumeAt = $derived(resumable.findIndex((c) => stopped?.ids.slice(stopped.next).includes(c.id)));

  function startLive(cats: DrawingCategoryInfo[], at: number) {
    error = "";
    saveLiveProgress(eventId, cats, at);
    ceremony = { categories: cats, at };
  }
  function forgetStopped() {
    clearLiveProgress(eventId);
    stopped = null;
  }
  function liveEnded(summary: DrawingSummary, drawnIds: number[]) {
    const cats = ceremony?.categories ?? [];
    ceremony = null;
    stopped = loadLiveProgress(eventId);
    if (summary.categories_processed > 0) finish(summary, cats.filter((c) => drawnIds.includes(c.id)), stopped !== null);
    void load();
  }

  // ---- Round robin ----
  let roundRobin = $state.raw<DrawingCategoryInfo | null>(null);
  let rrBusy = $state(false);
  let rrError = $state("");
  const bouts = (c: DrawingCategoryInfo) => (c.athlete_count * (c.athlete_count - 1)) / 2;
  async function createRoundRobin() {
    const c = roundRobin;
    if (!c) return;
    rrBusy = true;
    rrError = "";
    try {
      await invoke("create_round_robin_bagan", { eventId, nomorTandingId: c.id });
      chosen = chosen.filter((id) => id !== c.id);
      roundRobin = null;
      await load();
      onComplete({ silentToast: true });
      onShowToast?.(t("Bagan round robin {name} dibuat ({n} partai).", { name: c.nama_nomor_tanding, n: bouts(c) }));
    } catch (err) {
      rrError = reason(err);
    } finally {
      rrBusy = false;
    }
  }

  // ---- Delete ----
  let toDelete = $state.raw<DrawingCategoryInfo | null>(null);
  let all = $state.raw<BaganItem[] | null>(null);
  let deleting = $state(false);
  let deleteError = $state("");
  async function remove(work: () => Promise<unknown>, said: string) {
    deleting = true;
    deleteError = "";
    try {
      await work();
      toDelete = null;
      all = null;
      await load();
      onComplete({ silentToast: true });
      onShowToast?.(said);
    } catch (err) {
      deleteError = reason(err);
    } finally {
      deleting = false;
    }
  }
  async function askDeleteAll() {
    error = "";
    deleteError = "";
    try {
      all = await invoke<BaganItem[]>("get_bagans", { eventId });
    } catch (err) {
      error = reason(err);
    }
  }
  /** This removes more than the list here shows: festival and BOB brackets go as well. */
  let allLost = $derived.by(() => {
    if (!all) return [];
    const festival = all.filter((b) => isFestivalName(b.nama_bagan)).length;
    const bob = all.filter((b) => b.is_bob).length;
    const also = [festival && t("{n} bagan festival", { n: festival }), bob && t("{n} bagan Best of the Best", { n: bob })].filter(Boolean).join(", ");
    const done = all.reduce((n, b) => n + (b.finished_matches ?? 0), 0);
    return [
      t("Semua {n} bagan{note}", { n: all.length, note: also ? t(", termasuk {also}", { also }) : "" }),
      ...(done > 0 ? [t("Skor dan juara dari {n} partai yang sudah selesai", { n: done })] : []),
      ...(liveSync ? [t("Bagan yang sudah ada di web")] : []),
    ];
  });

  onMount(() => {
    stopped = loadLiveProgress(eventId);
    void start();
  });

  const inField = (e: KeyboardEvent) => e.target instanceof HTMLInputElement;
</script>

{#snippet steps()}
  {#if step !== "done"}
    <ol class="flex items-center gap-1.5 text-sm font-semibold ml-auto mr-1">
      {#each [["pick", t("Pilih nomor tanding")], ["draw", t("Drawing")]] as [key, label], i (key)}
        {@const on = step === key}
        {#if i > 0}<li class="w-6 h-px bg-white/20" aria-hidden="true"></li>{/if}
        <li>
          <button
            type="button"
            aria-current={on ? "step" : undefined}
            disabled={busy || on || (key === "draw" && picked.length === 0)}
            onclick={() => goto(key as Step)}
            class="h-9 pl-1.5 pr-3 rounded-full flex items-center gap-2 transition-colors enabled:cursor-pointer enabled:hover:text-white focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/50 {on ? 'text-white' : 'text-zinc-400'}"
          >
            <span class="w-6 h-6 rounded-full flex items-center justify-center text-[13px] font-bold tabular-nums transition-colors {on ? 'bg-white text-black' : 'bg-white/[0.1]'}">{i + 1}</span>
            {label}
          </button>
        </li>
      {/each}
    </ol>
  {/if}
{/snippet}

{#snippet star()}
  <svg class="w-5 h-5 shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M12 9v3.75m0 3.75h.008M10.29 3.86L1.82 18a2 2 0 001.71 3h16.94a2 2 0 001.71-3L13.71 3.86a2 2 0 00-3.42 0z" /></svg>
{/snippet}

{#snippet categoryRow(c: DrawingCategoryInfo)}
  {@const blocked = drawingBlocked(c)}
  {@const on = chosen.includes(c.id)}
  <div id="drawing-category-{c.id}" class="flex items-center gap-1 pr-1.5 rounded-xl border transition-colors {on ? 'bg-white/[0.07] border-white/40' : 'bg-[#111215] border-white/[0.07]'}">
    <button
      type="button"
      role="checkbox"
      aria-checked={on}
      disabled={!!blocked}
      onclick={() => toggle(c)}
      class="flex-1 min-w-0 min-h-12 pl-3.5 pr-2 py-2 rounded-xl flex items-center gap-3 text-left text-sm enabled:cursor-pointer disabled:cursor-not-allowed focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/60"
    >
      {#if blocked}
        <svg class="w-5 h-5 text-zinc-400 shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><rect x="5" y="11" width="14" height="9" rx="2" /><path d="M8 11V8a4 4 0 018 0v3" /></svg>
      {:else}
        <Tick {on} />
      {/if}
      <span class="flex-1 min-w-0 truncate font-semibold {blocked ? 'text-zinc-400' : 'text-white'}" title={c.nama_nomor_tanding}>{c.nama_nomor_tanding}</span>
      {#if (c.athletes_not_in_bagan ?? 0) > 0}
        <span class="shrink-0 text-rose-300 font-semibold">{t("{n} atlet belum masuk bagan", { n: c.athletes_not_in_bagan })}</span>
      {/if}
      {#if blocked}
        <span class="shrink-0 text-zinc-400">{blocked}</span>
      {:else if c.bagan_count > 0}
        <span class="shrink-0 {on ? 'text-amber-300 font-semibold' : 'text-zinc-400'}">{on ? t("Bagan lama diganti") : t("Sudah drawing")}</span>
      {/if}
      {#if c.athlete_count > 0}
        <span class="shrink-0 w-[4.5rem] text-right text-zinc-300 tabular-nums">{c.is_beregu ? t("{n} tim", { n: c.athlete_count }) : t("{n} atlet", { n: c.athlete_count })}</span>
      {/if}
    </button>
    {#if c.bagan_count === 0 && c.athlete_count >= 2 && c.athlete_count <= 10}
      <button type="button" onclick={() => ((rrError = ""), (roundRobin = c))} aria-label={t("Round robin untuk {name}", { name: c.nama_nomor_tanding })} class="h-9 px-3 rounded-lg text-[13px] font-semibold text-zinc-300 hover:text-white hover:bg-white/[0.08] border border-white/[0.12] transition-colors cursor-pointer whitespace-nowrap focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/50">{t("Round robin")}</button>
    {:else if c.bagan_count > 0}
      <button type="button" onclick={() => ((deleteError = ""), (toDelete = c))} aria-label={t("Hapus bagan {name}", { name: c.nama_nomor_tanding })} title={t("Hapus bagan")} class="w-9 h-9 rounded-lg flex items-center justify-center text-zinc-400 hover:text-rose-300 hover:bg-rose-500/10 transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-rose-300/60">
        <svg class="w-[18px] h-[18px]" fill="none" stroke="currentColor" viewBox="0 0 24 24" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M19 7l-.867 12.142A2 2 0 0116.138 21H7.862a2 2 0 01-1.995-1.858L5 7m5 4v6m4-6v6m1-10V4a1 1 0 00-1-1h-4a1 1 0 00-1 1v3M4 7h16" /></svg>
      </button>
    {/if}
  </div>
{/snippet}

{#snippet pick()}
  <div class="flex flex-wrap items-center gap-2.5 pb-3">
    <Segmented
      label={t("Tampilkan")}
      value={tab}
      onpick={(v) => (tab = v)}
      options={([["all", t("Semua")], ["new", t("Belum drawing")], ["drawn", t("Sudah drawing")], ["played", t("Sudah bertanding")]] as [Tab, string][]).map(([value, label]) => ({ value, label, count: loaded && !loadError ? found.filter(inTab[value]).length : undefined }))}
    />
    <div class="relative flex-1 min-w-48">
      <svg class="w-4 h-4 absolute left-3.5 top-1/2 -translate-y-1/2 text-zinc-400 pointer-events-none" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M21 21l-4.35-4.35M17 11a6 6 0 11-12 0 6 6 0 0112 0z" /></svg>
      <input data-first type="text" bind:value={search} placeholder={t("Cari nomor tanding")} aria-label={t("Cari nomor tanding")} class="{FIELD} pl-10" />
    </div>
  </div>

  <div class="h-[min(52vh,460px)] flex flex-col min-h-0 relative">
    {#if !loaded}
      <div out:bonesOut class="bones absolute inset-0 space-y-2 z-10" aria-hidden="true">
        {#each Array.from({ length: 9 }) as _, i (i)}<div class="bone h-12" style="opacity: {1 - i * 0.09}"></div>{/each}
      </div>
      <p class="sr-only" role="status">{t("Memuat nomor tanding")}</p>
    {:else if loadError}
      <div class="m-auto text-center space-y-4">
        <p class="text-sm text-rose-200 max-w-md select-text">{loadError}</p>
        <button type="button" onclick={start} class="{PRIMARY} mx-auto">{t("Coba lagi")}</button>
      </div>
    {:else if categories.length === 0}
      <p class="m-auto text-base font-semibold text-zinc-300">{t("Belum ada nomor tanding")}</p>
    {:else if shown.length === 0}
      <div class="m-auto text-center space-y-4">
        <p class="text-base font-semibold text-zinc-200">{search.trim() ? t("Tidak ada \"{query}\" di sini", { query: search.trim() }) : tab === "new" ? t("Semua nomor tanding sudah drawing") : t("Belum ada")}</p>
        {#if tab !== "all" || search}
          <button type="button" onclick={() => ((search = ""), (tab = "all"))} class="{SECONDARY} mx-auto">{t("Tampilkan semua")}</button>
        {/if}
      </div>
    {:else}
      {#if free.length > 0}
        <div class="flex items-center justify-between gap-3 pb-2 shrink-0">
          <button type="button" role="checkbox" aria-checked={freeChosen === free.length ? true : freeChosen > 0 ? "mixed" : false} onclick={toggleShown} class="h-10 px-3.5 -ml-px rounded-xl flex items-center gap-3 text-sm font-semibold text-zinc-200 hover:text-white cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/60">
            <Tick on={freeChosen === free.length} some={freeChosen > 0} />
            {t("Pilih semua yang tampil")}
          </button>
          {#if chosen.length > 0}
            <button type="button" in:pop onclick={() => (chosen = [])} class="h-10 px-3 rounded-xl text-sm font-semibold text-zinc-400 hover:text-white cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/60">{t("Kosongkan pilihan ({n})", { n: chosen.length })}</button>
          {/if}
        </div>
      {/if}
      <div class="flex-1 min-h-0 overflow-y-auto -mr-3 pr-3">
        <div class="space-y-1.5" use:dealChildren={tab}>
          {#each shown as c, i (c.id)}
            {#if i === 0 || drawingGroup(shown[i - 1]) !== drawingGroup(c)}
              <h4 class="text-[13px] font-semibold text-zinc-400 {i > 0 ? 'pt-3' : ''} pb-0.5">{capital(drawingGroupLabel(drawingGroup(c)))}</h4>
            {/if}
            {@render categoryRow(c)}
          {/each}
          {#if tab !== "new" && !search.trim() && categories.some((c) => c.bagan_count > 0)}
            <div class="pt-6 pb-1 flex justify-center">
              <button type="button" onclick={askDeleteAll} class="h-10 px-4 rounded-xl text-sm font-semibold text-rose-300/90 hover:text-rose-200 hover:bg-rose-500/10 border border-rose-500/25 transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-rose-300/60">{t("Hapus semua bagan…")}</button>
            </div>
          {/if}
        </div>
      </div>
    {/if}
  </div>
{/snippet}

{#snippet how()}
  <div class="grid grid-cols-2 gap-3" role="group" aria-label={t("Cara drawing")}>
    {#each [false, true] as isLive (isLive)}
      {@const on = live.enabled === isLive}
      <button
        type="button"
        aria-pressed={on}
        onclick={() => (live.enabled = isLive)}
        class="h-[104px] px-5 rounded-2xl border-2 flex items-center gap-4 text-left transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/60 focus-visible:ring-offset-2 focus-visible:ring-offset-[#181a20] {on ? 'border-white bg-white/[0.08] text-white' : 'border-white/[0.1] bg-[#111215] text-zinc-300 hover:border-white/30'}"
      >
        {#if isLive}
          <svg class="w-12 h-12 shrink-0 {on ? 'text-amber-300' : 'text-zinc-400'} transition-colors" viewBox="0 0 48 48" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="4" y="7" width="40" height="27" rx="4" /><path d="M17 42h14M24 34v8" /><path d="M20 14.5v12l10-6z" fill="currentColor" /></svg>
        {:else}
          <svg class="w-12 h-12 shrink-0 {on ? 'text-amber-300' : 'text-zinc-400'} transition-colors" viewBox="0 0 48 48" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 10h10v10H6M6 28h10v10H6M16 15h8v18h-8M24 24h8" /><path d="M34 24l3.5 3.5L43 20" /></svg>
        {/if}
        <span class="text-base font-bold leading-snug">{isLive ? t("Live di layar besar, satu per satu") : t("Langsung semuanya")}</span>
      </button>
    {/each}
  </div>

  <div class="pt-3">
    {#if live.enabled}
      <div transition:slide={{ duration: isCalm() ? 0 : 240 }}>
        <div class="mb-3 p-3.5 rounded-xl bg-[#111215] border border-white/[0.1] grid grid-cols-[auto_1fr] items-center gap-x-5 gap-y-3 text-sm font-semibold text-zinc-300">
          <span>{t("Hasil muncul")}</span>
          <div class="flex flex-wrap items-center gap-3">
            <Segmented label={t("Hasil muncul")} value={Number(live.durationSec) > 0} onpick={(auto) => (live.durationSec = auto ? seconds : 0)} options={[{ value: true, label: t("Setelah hitung mundur") }, { value: false, label: t("Saat tombol ditekan") }]} />
            {#if Number(live.durationSec) > 0}
              <span in:pop class="inline-flex items-center gap-1.5">
                <button type="button" onclick={() => setSeconds(seconds - 1)} disabled={seconds <= 1} aria-label={t("Kurangi satu detik")} class="w-10 h-10 rounded-xl border border-white/[0.12] text-lg text-zinc-200 hover:bg-white/[0.08] cursor-pointer disabled:opacity-40 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/50">−</button>
                <input type="number" min="1" max="600" value={seconds} onchange={(e) => { setSeconds(Number(e.currentTarget.value)); e.currentTarget.value = String(seconds); }} aria-label={t("Lama hitung mundur (detik)")} class="w-14 h-10 bg-transparent text-center text-base font-bold text-white tabular-nums rounded-lg border border-white/[0.12] focus:border-white outline-none [appearance:textfield] [&::-webkit-inner-spin-button]:appearance-none" />
                <button type="button" onclick={() => setSeconds(seconds + 1)} disabled={seconds >= 600} aria-label={t("Tambah satu detik")} class="w-10 h-10 rounded-xl border border-white/[0.12] text-lg text-zinc-200 hover:bg-white/[0.08] cursor-pointer disabled:opacity-40 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/50">+</button>
                <span class="text-zinc-300">{t("detik")}</span>
              </span>
            {/if}
          </div>
          <span>{t("Pindah nomor tanding")}</span>
          <div><Segmented label={t("Pindah nomor tanding")} value={!!live.autoNext} onpick={(v) => (live.autoNext = v)} options={[{ value: true, label: t("Otomatis") }, { value: false, label: t("Saat tombol ditekan") }]} /></div>
          <span>{t("Nama diacak")}</span>
          <div><Segmented label={t("Kecepatan mengacak nama")} value={Number(live.shuffleMs)} onpick={(v) => (live.shuffleMs = v)} options={[{ value: 20, label: t("Sangat cepat") }, { value: 50, label: t("Cepat") }, { value: 100, label: t("Sedang") }, { value: 200, label: t("Pelan") }]} /></div>
        </div>
      </div>
    {/if}

    <Fold title={t("Pengaturan")} now={nowSet}>
      <div class="space-y-2">
        <h4 class="text-sm font-semibold text-zinc-300">{t("Atlet dipisah menurut")}</h4>
        <Segmented label={t("Atlet dipisah menurut")} value={shuffleType} onpick={(v) => (shuffleType = v)} options={[{ value: "both", label: t("Kontingen dan perguruan") }, { value: "kontingen", label: t("Kontingen", { ctx: "satu" }) }, { value: "perguruan", label: t("Perguruan", { ctx: "satu" }) }]} />
      </div>
      {#if kumite.length > 0}
        <div class="space-y-2">
          <h4 class="text-sm font-semibold text-zinc-300">{t("Video review")}</h4>
          <Segmented label={t("Video review")} value={vrPreset} onpick={setVr} options={[{ value: "none", label: t("Tidak dipakai") }, { value: "official", label: t("Kadet, Junior, Senior") }, { value: "all", label: t("Semua kumite") }]} />
          <div class="flex flex-wrap gap-1.5 max-h-36 overflow-y-auto pt-0.5">
            {#each kumite as c (c.id)}
              {@const on = vrIds.includes(c.id)}
              <button type="button" role="checkbox" aria-checked={on} onclick={() => (vrIds = on ? vrIds.filter((id) => id !== c.id) : [...vrIds, c.id])} class="h-9 max-w-full pl-2 pr-3 rounded-lg border flex items-center gap-2 text-[13px] text-left transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/50 {on ? 'border-white/40 bg-white/[0.08] text-white' : 'border-white/[0.1] text-zinc-400 hover:text-white'}">
                <Tick {on} /><span class="truncate">{c.nama_nomor_tanding}</span>
              </button>
            {/each}
          </div>
        </div>
      {/if}
    </Fold>
  </div>

  <div class="pt-4">
    <h4 class="pb-2 text-sm font-semibold text-zinc-300">{live.enabled ? t("Urutan drawing") : "Yang di-drawing"}</h4>
    <ol class="rounded-xl border border-white/[0.08] bg-[#111215] divide-y divide-white/[0.05] text-sm">
      {#each picked as c, i (c.id)}
        <li class="flex items-center gap-3 px-3.5 h-10">
          <span class="w-6 text-right text-zinc-400 tabular-nums shrink-0">{i + 1}</span>
          <span class="flex-1 min-w-0 truncate font-semibold text-white" title={c.nama_nomor_tanding}>{c.nama_nomor_tanding}</span>
          {#if c.is_kumite && vrIds.includes(c.id)}<span class="text-zinc-400 shrink-0">{t("Video review")}</span>{/if}
          {#if c.bagan_count > 0}<span class="text-amber-300 font-semibold shrink-0">{t("Bagan lama diganti")}</span>{/if}
          <span class="w-[4.5rem] text-right text-zinc-300 tabular-nums shrink-0">{c.is_beregu ? t("{n} tim", { n: c.athlete_count }) : t("{n} atlet", { n: c.athlete_count })}</span>
        </li>
      {/each}
    </ol>
  </div>
{/snippet}

<div inert={!!ceremony}>
  <Dialog
    title={step !== "done" ? t("Drawing otomatis") : result?.stoppedLive ? t("Drawing live dihentikan sementara") : t("Drawing selesai")}
    width="max-w-4xl"
    outside={false}
    aside={steps}
    {error}
    {busy}
    submit={step === "pick" ? (picked.length > 0 ? t("Lanjut dengan {n} nomor tanding", { n: picked.length }) : t("Lanjut")) : step === "draw" ? (live.enabled ? t("Buka layar live") : t("Drawing {n} nomor tanding", { n: picked.length })) : undefined}
    submitting={t("Drawing {n} nomor tanding…", { n: picked.length })}
    disabled={picked.length === 0}
    cancelLabel={step === "draw" ? t("Kembali") : t("Batal")}
    oncancel={step === "draw" ? () => goto("pick") : onClose}
    onclose={onClose}
    onsubmit={() => (step === "pick" ? goto("draw") : begin())}
  >
    <!-- Enter in a field does not start anything. -->
    <div role="presentation" onkeydown={(e) => e.key === "Enter" && inField(e) && e.preventDefault()}>
      {#if step === "pick" && resumeAt >= 0 && loaded}
        <div transition:slide={{ duration: isCalm() ? 0 : 220 }}>
          <div class="mb-4 pl-4 pr-2 py-2 rounded-xl bg-amber-500/10 border border-amber-400/35 flex flex-wrap items-center gap-x-3 gap-y-2 text-sm">
            <span class="flex-1 min-w-60 text-amber-100">{t("Drawing live berhenti sebelum")} <b class="text-white">{resumable[resumeAt].nama_nomor_tanding}</b> {t("({n} dari {total} sudah drawing)", { n: resumeAt, total: resumable.length })}</span>
            <button type="button" onclick={forgetStopped} class={SECONDARY}>{t("Abaikan")}</button>
            <button type="button" onclick={() => startLive(resumable, resumeAt)} class={PRIMARY}>{t("Teruskan live")}</button>
          </div>
        </div>
      {/if}
      <div class="swap" use:glideHeight={step}>
        {#if step === "pick"}
          <div in:swapIn={{ from }} out:swapOut={{ to: from === 1 ? -1 : 1 }}>{@render pick()}</div>
        {:else if step === "draw"}
          <div in:swapIn={{ from }} out:swapOut={{ to: from === 1 ? -1 : 1 }}>{@render how()}</div>
        {:else if result}
          <div in:swapIn={{ from }}><DrawingDone summary={result.summary} drawn={result.drawn} {shuffleType} onopen={openBagan} left={result.stoppedLive && resumeAt >= 0 ? resumable.length - resumeAt : 0} onresume={() => startLive(resumable, resumeAt)} /></div>
        {/if}
      </div>
    </div>
  </Dialog>

  {#if askReplace}
    <Dialog title={t("Ganti bagan lama di {n} nomor tanding?", { n: replaced.length })} submit={live.enabled ? t("Ganti, buka layar live") : t("Ganti dan drawing")} onclose={() => (askReplace = false)} onsubmit={draw}>
      <p class="pb-3 text-sm text-amber-200 flex items-center gap-2.5">{@render star()}{t("Susunan yang lama hilang, termasuk yang dibuat manual.")}</p>
      <ul class="max-h-60 overflow-y-auto rounded-xl bg-[#111215] border border-white/[0.08] divide-y divide-white/[0.05] text-sm">
        {#each replaced as c (c.id)}<li class="px-3.5 py-2.5 text-zinc-200">{c.nama_nomor_tanding}</li>{/each}
      </ul>
    </Dialog>
  {/if}

  {#if roundRobin}
    <Dialog title={t("Buat bagan round robin?")} submit={t("Buat bagan")} submitting={t("Membuat…")} busy={rrBusy} error={rrError} onclose={() => (roundRobin = null)} onsubmit={createRoundRobin}>
      <p class="text-base font-bold text-white">{roundRobin.nama_nomor_tanding}</p>
      <p class="pt-1.5 text-sm text-zinc-300">{roundRobin.is_beregu ? t("Semua {n} tim saling bertemu:", { n: roundRobin.athlete_count }) : t("Semua {n} atlet saling bertemu:", { n: roundRobin.athlete_count })} <b class="text-white">{t("{n} partai", { n: bouts(roundRobin) })}</b></p>
    </Dialog>
  {/if}

  {#if toDelete}
    {@const c = toDelete}
    <DeleteDialog
      name="bagan {c.nama_nomor_tanding}"
      lost={[t("Susunan {n} bagan", { n: c.bagan_count }), ...(played(c) ? [t("Skor dan juara dari {n} partai yang sudah selesai", { n: c.finished_matches })] : []), ...(liveSync ? [t("Bagan ini di web")] : [])]}
      kept={[t("Atletnya tetap terdaftar dan bisa di-drawing lagi")]}
      agree={played(c) ? t("Ya, hasil partainya boleh hilang") : ""}
      busy={deleting}
      error={deleteError}
      onclose={() => (toDelete = null)}
      onconfirm={() => remove(() => invoke("delete_category_bagans", { eventId, categoryId: c.id, force: played(c) }), `Bagan ${c.nama_nomor_tanding} dihapus.`)}
    />
  {/if}

  {#if all}
    <DeleteDialog
      name="semua bagan"
      lost={allLost}
      kept={[t("Atlet, kontingen, dan nomor tanding")]}
      agree={t("Ya, hapus semua bagan di event ini")}
      busy={deleting}
      error={deleteError}
      onclose={() => (all = null)}
      onconfirm={() => remove(() => invoke("delete_all_bagans", { eventId }), "Semua bagan dihapus.")}
    />
  {/if}
</div>

{#if ceremony}
  <LiveDrawingView
    {eventId}
    {eventName}
    categories={ceremony.categories}
    startIndex={ceremony.at}
    {shuffleType}
    vrCategoryIds={filterActiveVrCategoryIds(vrIds, ceremony.categories.map((c) => c.id), categories)}
    shuffleMs={Number(live.shuffleMs) || 20}
    durationMs={Number.isFinite(Number(live.durationSec)) ? Number(live.durationSec) * 1000 : 5000}
    autoNext={!!live.autoNext}
    onFinish={liveEnded}
  />
{/if}
