<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import { onMount, tick } from "svelte";
  import { flip } from "svelte/animate";
  import { invoke } from "$lib/api_client";
  import type {
    DrawingCategoryInfo,
    DrawingSummary,
    ManualBracketPreview,
    ManualDrawingAthlete,
    ManualPreviewMatch,
    ManualSlotInput,
  } from "$lib/types";
  import { drawingBlocked } from "$lib/bagan_helpers";
  import { drawingGroup, drawingGroupLabel, sortForDrawing } from "$lib/drawingOrder";
  import { reason } from "$lib/eventData.svelte";
  import { modal } from "$lib/modal";
  import { bonesOut, carryCards, dealChildren, dim, growIn, growOut, isCalm, keepCards, pop } from "$lib/motion";
  import Dialog, { FIELD } from "./Dialog.svelte";
  import { PRIMARY, SECONDARY } from "./ListPage.svelte";
  import Segmented from "./Segmented.svelte";
  import Tick from "./Tick.svelte";

  interface Props {
    eventId: number;
    onClose: () => void;
    /** Called after the bracket was saved. */
    onSuccess: (summary: DrawingSummary, category: DrawingCategoryInfo) => void;
  }

  let { eventId, onClose, onSuccess }: Props = $props();

  /** Per pool (one 16-slot bracket). */
  const MAX_ATHLETES = 16;
  const R1_MATCHES = MAX_ATHLETES / 2;
  /** 4 pools x 16, like the random drawing. */
  const MAX_TOTAL = 64;
  const POOL_LETTERS = ["A", "B", "C", "D"];
  const POOL_CHOICES = [1, 2, 4];
  const emptySlots = (): (number | null)[] => Array(MAX_ATHLETES).fill(null);
  /** What the random drawing would pick for this many athletes. */
  const defaultPools = (n: number) => (n <= 16 ? 1 : n <= 32 ? 2 : 4);

  /** Moves keyboard focus into a newly shown step / dialog (the modal opens over other UI). */
  function focusOnMount(node: HTMLElement) {
    node.focus();
  }

  // Step 1: category
  let categories = $state<DrawingCategoryInfo[]>([]);
  let isLoading = $state(true);
  let loadError = $state<string | null>(null);
  let categorySearch = $state("");
  let category = $state<DrawingCategoryInfo | null>(null);
  let hasVr = $state(false);

  // Step 2: placement, per pool. allSlots[p][i] = athlete id; partai = floor(i / 2) + 1, posisi = i % 2 + 1.
  // With 2+ pools the backend also creates the Final bagan where the pool winners meet.
  let athletes = $state<ManualDrawingAthlete[]>([]);
  let poolCount = $state(1);
  let activePool = $state(0);
  let allSlots = $state<(number | null)[][]>([emptySlots()]);
  /** The pool on screen. */
  let slots = $derived(allSlots[activePool] ?? emptySlots());
  let selectedAthleteId = $state<number | null>(null);
  let selectedSlot = $state<{ pool: number; index: number } | null>(null);
  let poolSearch = $state("");
  let isLoadingAthletes = $state(false);
  let isSaving = $state(false);
  let saveError = $state<string | null>(null);
  let athletesFailed = $state(false);
  /** Pending "discard placement?" question: what to do if the operator says yes. */
  let confirmLeave = $state<null | "back" | "close">(null);

  let eligible = $derived(
    sortForDrawing(categories)
      .filter((c) => !c.nama_nomor_tanding.toLowerCase().includes("festival"))
      .filter((c) => c.nama_nomor_tanding.toLowerCase().includes(categorySearch.trim().toLowerCase()))
  );

  let byId = $derived(new Map(athletes.map((a) => [a.id, a])));
  let placedIds = $derived(new Set(allSlots.flat().filter((s): s is number => s !== null)));
  let placedCount = $derived(placedIds.size);
  let allPlaced = $derived(athletes.length > 0 && placedCount === athletes.length);

  let unplaced = $derived(
    athletes
      .filter((a) => !placedIds.has(a.id))
      .filter((a) => {
        const q = poolSearch.trim().toLowerCase();
        if (!q) return true;
        return [a.nama_atlet, a.utusan_nama, a.perguruan_nama].some((v) => (v || "").toLowerCase().includes(q));
      })
  );

  /** Round-1 bouts where two athletes of the same kontingen or perguruan meet. */
  function collisionOf(matchIndex: number, ps: (number | null)[] = slots): string | null {
    const a = ps[matchIndex * 2] != null ? byId.get(ps[matchIndex * 2]!) : undefined;
    const b = ps[matchIndex * 2 + 1] != null ? byId.get(ps[matchIndex * 2 + 1]!) : undefined;
    if (!a || !b) return null;
    if (a.utusan_id != null && a.utusan_id === b.utusan_id) return t("Sekontingen: {name}", { name: a.utusan_nama || "-" });
    if (a.perguruan_id != null && a.perguruan_id === b.perguruan_id) return t("Seperguruan: {name}", { name: a.perguruan_nama || "-" });
    return null;
  }

  let collisionCount = $derived(
    allSlots.flatMap((ps) => Array.from({ length: R1_MATCHES }, (_, m) => collisionOf(m, ps))).filter(Boolean).length
  );

  // ---- Bracket geometry (fixed 16-slot tree: 8 → 4 → 2 → final) ----
  const ROUND_TITLES = $derived([t("16 besar"), t("Perempat final"), t("Semifinal"), t("Final")]);
  const SLOT_H = 38;
  const CARD_H = 22 + SLOT_H * 2 + 2; // header + two slots + border
  const UNIT = CARD_H + 12;
  const COL_W = 216;
  const GAP_X = 34;
  const TREE_W = 4 * COL_W + 3 * GAP_X;
  const TREE_H = R1_MATCHES * UNIT - 12;
  const MATCH_OFFSET = [0, 8, 12, 14];

  const colX = (r: number) => r * (COL_W + GAP_X);
  function cardCenter(r: number, j: number): number {
    if (r === 0) return j * UNIT + CARD_H / 2;
    return (cardCenter(r - 1, 2 * j) + cardCenter(r - 1, 2 * j + 1)) / 2;
  }
  const cardTop = (r: number, j: number) => cardCenter(r, j) - CARD_H / 2;
  /** Bout number across the bracket: round 1 = 1–8, quarterfinal = 9–12, semifinal = 13–14, final = 15. */
  const matchNumber = (r: number, j: number) => MATCH_OFFSET[r] + j + 1;

  const connectorPaths: string[] = [1, 2, 3].flatMap((r) =>
    Array.from({ length: R1_MATCHES >> r }, (_, j) => {
      const xa = colX(r - 1) + COL_W;
      const xm = xa + GAP_X / 2;
      const ya = cardCenter(r - 1, 2 * j);
      const yb = cardCenter(r - 1, 2 * j + 1);
      return `M${xa} ${ya} H${xm} V${yb} H${xa} M${xm} ${cardCenter(r, j)} H${colX(r)}`;
    })
  );

  // ---- Live preview of later rounds (BYEs advanced by the same engine that saves) ----
  function slotPayload(): ManualSlotInput[] {
    return allSlots.flatMap((ps, p) =>
      ps.flatMap((atletId, i) =>
        atletId === null ? [] : [{ atlet_id: atletId, match_num: Math.floor(i / 2) + 1, position: (i % 2) + 1, pool: p + 1 }]
      )
    );
  }

  let preview = $state<Map<string, ManualPreviewMatch>>(new Map());
  let previewSeq = 0;
  $effect(() => {
    const cat = category;
    const payload = slotPayload();
    const pools = poolCount;
    const seq = ++previewSeq;
    if (!cat || payload.length === 0) {
      preview = new Map();
      return;
    }
    const timer = setTimeout(async () => {
      try {
        const res = await invoke<ManualBracketPreview>("preview_manual_drawing_bagan", { categoryId: cat.id, slots: payload, poolCount: pools });
        if (seq === previewSeq) preview = new Map(res.matches.map((m) => [`${m.pool ?? 1}-${m.round}-${m.urutan}`, m]));
      } catch {
        if (seq === previewSeq) preview = new Map();
      }
    }, 120);
    return () => clearTimeout(timer);
  });

  /**
   * Bouts that could never be played: one side empty while the other side still has a
   * bout to win first. Same rule as `unreachable_bouts` in bracket.rs (the save refuses these).
   */
  function deadBoutsOf(ps: (number | null)[]): Set<number> {
    const dead = new Set<number>();
    for (let r = 1; r <= 3; r++) {
      for (let j = 0; j < R1_MATCHES >> r; j++) {
        const a = subtreeCount(r - 1, 2 * j, ps);
        const b = subtreeCount(r - 1, 2 * j + 1, ps);
        if ((a === 0 && b >= 2) || (b === 0 && a >= 2)) dead.add(matchNumber(r, j));
      }
    }
    return dead;
  }
  let deadByPool = $derived(allSlots.map(deadBoutsOf));
  let deadBouts = $derived(deadByPool[activePool] ?? new Set<number>());
  /** Problems per pool, for the footer: dead bouts, and (with pools) fewer than 2 athletes. */
  let poolSizes = $derived(allSlots.map((ps) => ps.filter((x) => x !== null).length));
  let poolProblems = $derived(
    allSlots.flatMap((_, p) => {
      const label = poolCount > 1 ? `${t("Pool {letter}:", { letter: POOL_LETTERS[p] })} ` : "";
      const out: { pool: number; bout?: number; text: string }[] = [];
      const dead = [...deadByPool[p]].sort((x, y) => x - y);
      if (dead.length) out.push({ pool: p, bout: dead[0], text: t("{label}partai {list} tanpa lawan, isi sisi yang kosong", { label, list: dead.join(", ") }) });
      if (poolCount > 1 && placedCount === athletes.length && poolSizes[p] < 2) out.push({ pool: p, text: t("{label}isi minimal 2 atlet", { label }) });
      return out;
    })
  );
  /** Brings the operator to the bout that keeps the bracket from being saved. */
  async function showProblem(problem: { pool: number; bout?: number }) {
    activePool = problem.pool;
    await tick();
    panel?.querySelector(`[data-bout="${problem.bout}"]`)?.scrollIntoView({ block: "center", inline: "nearest", behavior: isCalm() ? "auto" : "smooth" });
  }

  /** How many athletes sit in round 1 under this bout. */
  function subtreeCount(r: number, j: number, ps: (number | null)[] = slots): number {
    if (r === 0) return (ps[2 * j] != null ? 1 : 0) + (ps[2 * j + 1] != null ? 1 : 0);
    return subtreeCount(r - 1, 2 * j, ps) + subtreeCount(r - 1, 2 * j + 1, ps);
  }

  /** Why a pool count cannot hold this category, or null. */
  function poolChoiceBlocked(n: number): string | null {
    if (athletes.length > n * MAX_ATHLETES) return t("Lebih dari {n} atlet", { n: n * MAX_ATHLETES });
    if (n > 1 && athletes.length < n * 2) return t("Minimal {n} atlet", { n: n * 2 });
    return null;
  }

  /** Change the number of pools; athletes of pools that disappear go back to the list. */
  function setPoolCount(n: number) {
    if (n === poolCount || poolChoiceBlocked(n)) return;
    allSlots = Array.from({ length: n }, (_, p) => allSlots[p] ?? emptySlots());
    poolCount = n;
    activePool = Math.min(activePool, n - 1);
    selectedAthleteId = null;
    selectedSlot = null;
  }

  /** One side of a later-round bout: an athlete already through on a BYE, or what will fill it. */
  function previewSlot(r: number, j: number, p: number): { athlete?: ManualDrawingAthlete; label: string; empty?: boolean } {
    const m = preview.get(`${activePool + 1}-${r + 1}-${j + 1}`);
    const id = p === 0 ? m?.atlet1_id : m?.atlet2_id;
    const athlete = id != null ? byId.get(id) : undefined;
    if (athlete) return { athlete, label: "" };
    const n = subtreeCount(r - 1, 2 * j + p);
    if (n >= 2) return { label: t("Pemenang partai {no}", { no: matchNumber(r - 1, 2 * j + p) }) };
    if (n === 1) return { label: t("BYE") };
    return { label: t("Kosong"), empty: true };
  }

  async function loadCategories() {
    isLoading = true;
    loadError = null;
    try {
      categories = await invoke<DrawingCategoryInfo[]>("get_drawing_eligible_categories", { eventId });
    } catch (err) {
      loadError = reason(err);
    } finally {
      isLoading = false;
    }
  }

  async function chooseCategory(c: DrawingCategoryInfo) {
    if (drawingBlocked(c)) return;
    category = c;
    hasVr = c.is_kumite && c.has_vr;
    poolCount = defaultPools(c.athlete_count);
    activePool = 0;
    allSlots = Array.from({ length: poolCount }, emptySlots);
    selectedAthleteId = null;
    selectedSlot = null;
    poolSearch = "";
    saveError = null;
    athletesFailed = false;
    isLoadingAthletes = true;
    try {
      const loaded = await invoke<ManualDrawingAthlete[]>("get_manual_drawing_athletes", { categoryId: c.id });
      if (category?.id !== c.id) return;
      athletes = loaded;
      const needed = defaultPools(loaded.length);
      poolCount = needed;
      activePool = 0;
      allSlots = Array.from({ length: needed }, emptySlots);
      if (loaded.length > MAX_TOTAL) {
        saveError = t("Nomor tanding ini punya {n} atlet (paling banyak {max}).", { n: loaded.length, max: MAX_TOTAL });
      }
    } catch (err) {
      if (category?.id !== c.id) return;
      saveError = reason(err);
      athletesFailed = true;
      athletes = [];
    } finally {
      isLoadingAthletes = false;
    }
  }

  let panel = $state<HTMLElement | null>(null);
  /** The athletes that change place are seen going there. */
  async function move(ids: (number | null)[], change: () => void) {
    const before = panel && keepCards(panel);
    change();
    await tick();
    if (panel && before) carryCards(panel, before, ids.filter((id) => id !== null).map(String));
  }

  function pickAthlete(id: number) {
    selectedSlot = null;
    selectedAthleteId = selectedAthleteId === id ? null : id;
  }

  function clickSlot(i: number) {
    const current = slots[i];
    if (selectedAthleteId !== null) {
      // Put the picked unplaced athlete here; whoever was here returns to the unplaced list.
      const next = [...slots];
      next[i] = selectedAthleteId;
      void move([selectedAthleteId, current], () => {
        setActiveSlots(next);
        selectedAthleteId = null;
        selectedSlot = null;
      });
      return;
    }

    if (selectedSlot !== null) {
      if (selectedSlot.pool === activePool && selectedSlot.index === i) {
        selectedSlot = null;
        return;
      }
      // Click-to-swap (or move into empty slot) across matches and even across pools
      const srcPool = selectedSlot.pool;
      const srcIdx = selectedSlot.index;
      const srcVal = allSlots[srcPool]?.[srcIdx] ?? null;
      const dstVal = allSlots[activePool]?.[i] ?? null;
      void move([srcVal, dstVal], () => {
        allSlots = allSlots.map((ps, p) => {
          if (p !== srcPool && p !== activePool) return ps;
          const copy = [...ps];
          if (p === srcPool) copy[srcIdx] = dstVal;
          if (p === activePool) copy[i] = srcVal;
          return copy;
        });
        selectedSlot = null;
      });
      return;
    }

    if (current !== null) {
      selectedSlot = { pool: activePool, index: i };
    }
  }

  function removeFromSlot(i: number) {
    if (slots[i] === null) return;
    if (selectedSlot?.pool === activePool && selectedSlot?.index === i) {
      selectedSlot = null;
    }
    const next = [...slots];
    next[i] = null;
    void move([slots[i]], () => setActiveSlots(next));
  }

  function setActiveSlots(next: (number | null)[]) {
    allSlots = allSlots.map((ps, p) => (p === activePool ? next : ps));
  }

  function clearAll() {
    allSlots = Array.from({ length: poolCount }, emptySlots);
    selectedAthleteId = null;
    selectedSlot = null;
  }

  function goBack() {
    category = null;
    athletes = [];
    saveError = null;
    clearAll();
  }

  function backToCategories() {
    if (placedCount > 0) confirmLeave = "back";
    else goBack();
  }

  function requestClose() {
    if (isSaving) return;
    if (category && placedCount > 0) confirmLeave = "close";
    else onClose();
  }

  function discardAndLeave() {
    const action = confirmLeave;
    confirmLeave = null;
    if (action === "back") goBack();
    else if (action === "close") onClose();
  }

  async function save() {
    if (!category || !allPlaced || isSaving) return;
    isSaving = true;
    saveError = null;
    try {
      const payload = slotPayload();
      const summary = await invoke<DrawingSummary>("execute_manual_drawing_bagan", {
        eventId,
        categoryId: category.id,
        slots: payload,
        hasVr: category.is_kumite && hasVr,
        poolCount,
      });
      onSuccess(summary, category);
    } catch (err) {
      saveError = reason(err);
    } finally {
      isSaving = false;
    }
  }

  /** Esc first drops what is in the hand. */
  function onEscape() {
    if (selectedSlot !== null) selectedSlot = null;
    else if (selectedAthleteId !== null) selectedAthleteId = null;
    else requestClose();
  }

  const nameOf = (id: number | null | undefined) => (id != null && byId.get(id)?.nama_atlet) || t("atlet ini");
  const capital = (s: string) => s.charAt(0) + s.slice(1).toLowerCase();

  onMount(loadCategories);
</script>

{#snippet seed(size: string)}
  <svg class="{size} shrink-0 text-amber-300" viewBox="0 0 24 24" fill="currentColor" role="img" aria-label={t("Unggulan")}><path d="M12 2l3.09 6.26L22 9.27l-5 4.87 1.18 6.88L12 17.77l-6.18 3.25L7 14.14 2 9.27l6.91-1.01L12 2z" /></svg>
{/snippet}

{#snippet lens()}
  <svg class="w-4 h-4 absolute left-3.5 top-1/2 -translate-y-1/2 text-zinc-400 pointer-events-none" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M21 21l-4.35-4.35M17 11a6 6 0 11-12 0 6 6 0 0112 0z" /></svg>
{/snippet}

<div in:dim|global out:dim|global class="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/75 backdrop-blur-xs select-none">
  <div
    bind:this={panel}
    use:modal={{ onescape: onEscape }}
    in:growIn|global
    out:growOut|global
    class="grows w-full {category ? 'max-w-[1360px]' : 'max-w-4xl'} h-full max-h-[940px] bg-[#181a20] border border-white/[0.12] rounded-2xl shadow-2xl flex flex-col overflow-hidden text-zinc-200"
    role="dialog"
    aria-modal="true"
    aria-label={t("Drawing manual")}
    aria-busy={isSaving}
  >
    <div class="{category ? 'pl-3' : 'pl-6'} pr-4 py-3 border-b border-white/[0.08] flex items-center gap-3 shrink-0">
      {#if category}
        <button type="button" onclick={backToCategories} disabled={isSaving} class="{SECONDARY} !border-transparent !bg-transparent hover:!bg-white/[0.08]">
          <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M15 19l-7-7 7-7" /></svg>
          {t("Nomor tanding lain")}
        </button>
      {/if}
      {#key category?.id}
        <h3 in:pop class="flex-1 min-w-0 text-lg font-black text-white tracking-tight truncate origin-left" title={category?.nama_nomor_tanding}>{category ? category.nama_nomor_tanding : t("Drawing manual")}</h3>
      {/key}
      <button type="button" onclick={requestClose} disabled={isSaving} aria-label={t("Tutup")} class="w-10 h-10 rounded-xl text-zinc-400 hover:text-white hover:bg-white/[0.08] flex items-center justify-center transition-colors cursor-pointer shrink-0 disabled:opacity-40 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/40">
        <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M6 18L18 6M6 6l12 12" /></svg>
      </button>
    </div>

    {#if !category}
      <!-- Step 1: choose a category -->
      <div class="px-6 pt-5 pb-3 shrink-0">
        <div class="relative">
          {@render lens()}
          <input data-first type="text" bind:value={categorySearch} use:focusOnMount placeholder={t("Cari nomor tanding")} aria-label={t("Cari nomor tanding")} class="{FIELD} pl-10" />
        </div>
      </div>
      <div class="relative flex-1 overflow-y-auto min-h-0 px-6 pb-5">
        {#if isLoading}
          <div out:bonesOut class="bones absolute inset-x-6 top-0 space-y-1.5" aria-hidden="true">
            {#each Array.from({ length: 9 }) as _, i (i)}<div class="bone h-12" style="opacity: {1 - i * 0.09}"></div>{/each}
          </div>
          <p class="sr-only" role="status">{t("Memuat nomor tanding")}</p>
        {:else if loadError}
          <div class="h-full flex flex-col items-center justify-center gap-4">
            <p class="text-sm text-rose-200 select-text" role="alert">{loadError}</p>
            <button type="button" onclick={loadCategories} class={PRIMARY}>{t("Coba lagi")}</button>
          </div>
        {:else if eligible.length === 0}
          <p class="h-full flex items-center justify-center text-base font-semibold text-zinc-300">{categorySearch.trim() ? t("Tidak ada \"{query}\"", { query: categorySearch.trim() }) : t("Belum ada nomor tanding prestasi")}</p>
        {:else}
          <div class="space-y-1.5" use:dealChildren={0}>
            {#each eligible as c, i (c.id)}
              {@const blocked = drawingBlocked(c)}
              {#if i === 0 || drawingGroup(eligible[i - 1]) !== drawingGroup(c)}
                <h4 class="text-[13px] font-semibold text-zinc-400 {i > 0 ? 'pt-3' : ''} pb-0.5">{capital(drawingGroupLabel(drawingGroup(c)))}</h4>
              {/if}
              <button
                type="button"
                disabled={!!blocked}
                onclick={() => chooseCategory(c)}
                class="w-full min-h-12 px-3.5 py-2 rounded-xl border border-white/[0.07] bg-[#111215] flex items-center gap-3 text-left text-sm transition-colors enabled:hover:border-white/30 enabled:cursor-pointer disabled:cursor-not-allowed focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/60"
              >
                <span class="flex-1 min-w-0 truncate font-semibold {blocked ? 'text-zinc-400' : 'text-white'}" title={c.nama_nomor_tanding}>{c.nama_nomor_tanding}</span>
                {#if blocked}
                  <span class="shrink-0 text-zinc-400">{blocked}</span>
                {:else if c.bagan_count > 0}
                  <span class="shrink-0 text-zinc-400">{t("Sudah drawing")}</span>
                {/if}
                {#if c.athlete_count > 0}<span class="shrink-0 w-[4.5rem] text-right text-zinc-300 tabular-nums">{c.athlete_count} {c.is_beregu ? t("tim", { n: c.athlete_count }) : t("atlet", { n: c.athlete_count })}</span>{/if}
                {#if !blocked}
                  <svg class="w-4 h-4 text-zinc-400 shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M9 5l7 7-7 7" /></svg>
                {/if}
              </button>
            {/each}
          </div>
        {/if}
      </div>
    {:else}
      {@const team = category.is_beregu ? t("tim") : t("atlet")}
      <!-- Step 2: place athletes -->
      <div class="flex-1 min-h-0 flex" in:pop>
        <div class="w-64 shrink-0 border-r border-white/[0.08] flex flex-col min-h-0">
          <div class="px-3 pt-4 pb-2 shrink-0">
            <div class="flex items-baseline justify-between px-1 pb-2.5 text-sm font-semibold">
              <span class="text-white">{t("Belum ditempatkan")}</span>
              {#key athletes.length - placedCount}<span in:pop class="text-base text-white font-black tabular-nums">{athletes.length - placedCount}</span>{/key}
            </div>
            <div class="relative">
              {@render lens()}
              <input type="text" bind:value={poolSearch} use:focusOnMount placeholder={t("Cari {team}, kontingen", { team })} aria-label={t("Cari {team}", { team })} class="{FIELD} pl-10" />
            </div>
          </div>
          <div class="relative flex-1 overflow-y-auto min-h-0 px-2 pb-3">
            {#if isLoadingAthletes}
              <div out:bonesOut class="bones absolute inset-x-2 top-0 space-y-1.5" aria-hidden="true">
                {#each Array.from({ length: 9 }) as _, i (i)}<div class="bone h-12" style="opacity: {1 - i * 0.09}"></div>{/each}
              </div>
              <p class="sr-only" role="status">{t("Memuat {team}", { team })}</p>
            {:else if unplaced.length === 0 && !athletesFailed}
              <p in:pop class="px-3 py-3 text-sm font-semibold {allPlaced ? 'text-emerald-300' : 'text-zinc-300'}">{allPlaced ? t("Semua sudah ditempatkan") : t("Tidak ada yang cocok")}</p>
            {:else}
              {#each unplaced as a (a.id)}
                {@const on = selectedAthleteId === a.id}
                <div animate:flip={{ duration: isCalm() ? 0 : 180 }}>
                  <button
                    type="button"
                    data-card={a.id}
                    onclick={() => pickAthlete(a.id)}
                    aria-pressed={on}
                    class="w-full text-left px-3 py-2 rounded-lg transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/60 {on ? 'bg-white text-black' : 'hover:bg-white/[0.07] text-white'}"
                  >
                    <span class="flex items-center gap-1.5 text-sm font-semibold">
                      {#if a.is_priority}{@render seed("w-3.5 h-3.5")}{/if}
                      <span class="truncate">{a.nama_atlet || t("Atlet #{id}", { id: a.id })}</span>
                    </span>
                    <span class="block text-[13px] truncate {on ? 'text-zinc-700' : 'text-zinc-400'}">{a.utusan_nama || "-"}{a.perguruan_nama ? `, ${a.perguruan_nama}` : ""}</span>
                  </button>
                </div>
              {/each}
            {/if}
          </div>
        </div>

        <!-- Bracket: round 1 is placed by the operator; later rounds are the live preview -->
        <div class="flex-1 min-w-0 flex flex-col min-h-0">
          <div class="flex flex-wrap items-center gap-2 px-5 pt-4 pb-3 shrink-0">
            {#if poolCount > 1}
              <Segmented label={t("Pool yang tampil")} value={activePool} onpick={(p) => (activePool = p)} options={allSlots.map((_, p) => ({ value: p, label: t("Pool {letter}", { letter: POOL_LETTERS[p] }), count: poolSizes[p], problem: deadByPool[p].size > 0 ? t("Ada partai tanpa lawan") : undefined }))} />
            {/if}
            <span class="flex-1"></span>
            <span class="text-sm font-semibold text-zinc-300">{t("Jumlah pool")}</span>
            <!-- 2 or 4 pools: the save also creates the Final bagan (pool winners meet there) -->
            <Segmented label={t("Jumlah pool")} value={poolCount} onpick={setPoolCount} options={POOL_CHOICES.map((n) => ({ value: n, label: String(n), off: poolChoiceBlocked(n) ?? undefined }))} />
            {#if category.is_kumite}
              <button type="button" role="checkbox" aria-checked={hasVr} onclick={() => (hasVr = !hasVr)} class="{SECONDARY} !gap-2.5"><Tick on={hasVr} />{t("Video review")}</button>
            {/if}
            <button type="button" onclick={clearAll} disabled={placedCount === 0} class={SECONDARY}>{t("Kosongkan")}</button>
          </div>

          <p class="px-5 pb-3 text-sm font-semibold shrink-0 {selectedSlot !== null || selectedAthleteId !== null ? 'text-amber-300' : 'text-zinc-300'}" aria-live="polite">
            {#if selectedSlot !== null}
              {t("Klik tempat baru untuk {name}{note}", { name: nameOf(allSlots[selectedSlot.pool]?.[selectedSlot.index]), note: poolCount > 1 ? t(", boleh di pool lain") : "" })}
            {:else if selectedAthleteId !== null}
              {t("Klik tempat untuk {name}", { name: nameOf(selectedAthleteId) })}
            {:else if allPlaced}
              {t("Klik {team} di bagan untuk menukar tempatnya", { team })}
            {:else}
              {t("Klik {team} di kiri, lalu klik tempatnya di bagan", { team })}
            {/if}
          </p>

          <div class="flex-1 min-h-0 overflow-auto px-5 pb-5">
            {#key `${activePool}-${poolCount}`}
              <div in:pop class="origin-top-left">
                <div class="relative h-6" style="width: {TREE_W}px;">
                  {#each ROUND_TITLES as title, r (r)}
                    <span class="absolute text-[13px] font-semibold text-zinc-300" style="left: {colX(r)}px;">{r === 3 && poolCount > 1 ? t("Juara pool {letter}", { letter: POOL_LETTERS[activePool] }) : title}</span>
                  {/each}
                </div>

                <div class="relative" style="width: {TREE_W}px; height: {TREE_H}px;">
                  <!-- Connector lines (decorative; every card is named by its partai number) -->
                  <svg class="absolute inset-0 pointer-events-none" width={TREE_W} height={TREE_H} aria-hidden="true">
                    {#each connectorPaths as d, k (k)}<path {d} fill="none" stroke="#71717a" stroke-width="1.5" />{/each}
                  </svg>

                  <!-- Round 1: the operator's slots -->
                  {#each Array.from({ length: R1_MATCHES }, (_, m) => m) as m (m)}
                    {@const collision = collisionOf(m)}
                    <div class="absolute rounded-lg border bg-[#111215] overflow-hidden transition-colors {collision ? 'border-amber-400/70' : 'border-white/[0.16]'}" style="left: {colX(0)}px; top: {cardTop(0, m)}px; width: {COL_W}px; height: {CARD_H}px;" role="group" aria-label={t("Partai {no}", { no: m + 1 })}>
                      <div class="flex items-center justify-between gap-2 h-[22px] px-2 border-b border-white/[0.08] text-xs font-semibold">
                        <span class="text-zinc-400">{t("Partai {no}", { no: m + 1 })}</span>
                        {#if collision}<span in:pop class="text-amber-300 truncate" title={collision}>{collision.split(":")[0]}</span>{/if}
                      </div>
                      {#each [m * 2, m * 2 + 1] as i (i)}
                        {@const a = slots[i] != null ? byId.get(slots[i]!) : undefined}
                        {@const held = selectedSlot?.pool === activePool && selectedSlot?.index === i}
                        {@const target = selectedAthleteId !== null || selectedSlot !== null}
                        <div class="w-full flex items-center {i % 2 === 0 ? 'border-b border-white/[0.06]' : ''} {held ? 'bg-amber-400/20 ring-2 ring-inset ring-amber-400' : ''}" style="height: {SLOT_H}px;">
                          <button
                            type="button"
                            onclick={() => clickSlot(i)}
                            disabled={!a && !target}
                            aria-label={a
                              ? t("Tempat {n}: {name}. Klik untuk {action}", { n: i + 1, name: a.nama_atlet, action: selectedAthleteId !== null ? "mengganti" : selectedSlot !== null ? t("menukar tempat") : "memindahkan" })
                              : t("Tempat {n} kosong", { n: i + 1 })}
                            class="flex-1 min-w-0 h-full flex items-center gap-2 pl-2 pr-1 text-left transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-white/60
                              {a ? 'hover:bg-white/[0.07] cursor-pointer' : target ? 'bg-white/[0.07] hover:bg-white hover:text-black text-white cursor-pointer' : 'cursor-default text-zinc-400'}"
                          >
                            <span class="w-4 text-right text-xs tabular-nums shrink-0 {a ? 'text-zinc-400' : ''}">{i + 1}</span>
                            {#if a}
                              <span data-card={a.id} class="min-w-0 flex-1">
                                <span class="flex items-center gap-1 text-[13px] font-semibold text-white leading-tight">
                                  {#if a.is_priority}{@render seed("w-3 h-3")}{/if}
                                  <span class="truncate">{a.nama_atlet || t("Atlet #{id}", { id: a.id })}</span>
                                </span>
                                <span class="block text-xs text-zinc-400 truncate leading-tight">{a.utusan_nama || "-"}</span>
                              </span>
                            {:else}
                              <span class="text-[13px] font-semibold">{selectedSlot !== null ? t("Pindah ke sini") : selectedAthleteId !== null ? t("Taruh di sini") : t("Kosong")}</span>
                            {/if}
                          </button>
                          {#if a}
                            <button type="button" onclick={() => removeFromSlot(i)} title={t("Kembalikan ke daftar")} aria-label={t("Kembalikan {name} ke daftar", { name: a.nama_atlet })} class="w-8 h-full flex items-center justify-center text-zinc-400 hover:text-rose-300 hover:bg-white/[0.07] transition-colors shrink-0 cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-white/60">
                              <svg class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M6 18L18 6M6 6l12 12" /></svg>
                            </button>
                          {/if}
                        </div>
                      {/each}
                    </div>
                  {/each}

                  <!-- Rounds 2-4: preview (BYE winners already advanced) -->
                  {#each [1, 2, 3] as r (r)}
                    {#each Array.from({ length: R1_MATCHES >> r }, (_, j) => j) as j (j)}
                      {@const n = matchNumber(r, j)}
                      {@const dead = deadBouts.has(n)}
                      <div data-bout={n} class="absolute rounded-lg border bg-[#14161b] overflow-hidden transition-colors {dead ? 'border-rose-400' : r === 3 ? 'border-amber-400/50' : 'border-white/[0.1]'}" style="left: {colX(r)}px; top: {cardTop(r, j)}px; width: {COL_W}px; height: {CARD_H}px;" role="group" aria-label={t("Partai {no}{note}", { no: n, note: dead ? t(", tidak akan punya lawan") : '' })}>
                        <div class="flex items-center justify-between gap-2 h-[22px] px-2 border-b border-white/[0.06] text-xs font-semibold">
                          <span class="text-zinc-400">{t("Partai {no}", { no: n })}</span>
                          {#if dead}<span in:pop class="text-rose-300">{t("Tanpa lawan")}</span>{/if}
                        </div>
                        {#each [0, 1] as p (p)}
                          {@const slot = previewSlot(r, j, p)}
                          <div class="flex items-center gap-2 px-2 {p === 0 ? 'border-b border-white/[0.05]' : ''}" style="height: {SLOT_H}px;">
                            {#if slot.athlete}
                              {#key slot.athlete.id}
                                <span in:pop class="min-w-0 flex-1 origin-left">
                                  <span class="block text-[13px] font-semibold text-zinc-100 truncate leading-tight">{slot.athlete.nama_atlet || t("Atlet #{id}", { id: slot.athlete.id })}</span>
                                  <span class="block text-xs text-zinc-400 truncate leading-tight">{t("Langsung lolos (BYE)")}</span>
                                </span>
                              {/key}
                            {:else}
                              <span class="text-[13px] truncate {slot.empty ? 'text-zinc-400' : 'text-zinc-300'}">{slot.label}</span>
                            {/if}
                          </div>
                        {/each}
                      </div>
                    {/each}
                  {/each}
                </div>
              </div>
            {/key}
          </div>
        </div>
      </div>

      <div class="px-6 py-3.5 border-t border-white/[0.08] flex items-center gap-5 shrink-0 text-sm">
        <div class="flex-1 min-w-0 flex flex-wrap items-center gap-x-4 gap-y-1.5">
          {#if saveError}
            <span class="text-rose-200 select-text" role="alert">{saveError}</span>
            {#if athletesFailed}<button type="button" onclick={() => category && chooseCategory(category)} class={SECONDARY}>{t("Coba lagi")}</button>{/if}
          {:else}
            <span class="flex items-center gap-3" role="status">
              <span class="w-40 h-2 rounded-full bg-white/[0.1] overflow-hidden" aria-hidden="true"><span class="block h-full rounded-full origin-left transition-transform duration-300 {allPlaced ? 'bg-emerald-400' : 'bg-white'}" style="transform: scaleX({athletes.length ? placedCount / athletes.length : 0})"></span></span>
              <span class="font-semibold text-white tabular-nums">{t("{n} dari {total} {team}", { n: placedCount, total: athletes.length, team })}</span>
            </span>
            {#if collisionCount > 0}<span in:pop class="text-amber-300">{t("{n} partai sekontingen atau seperguruan, tetap bisa disimpan", { n: collisionCount })}</span>{/if}
            {#each poolProblems as problem (problem.text)}
              <button type="button" in:pop onclick={() => showProblem(problem)} class="text-rose-300 font-semibold underline decoration-rose-300/40 underline-offset-4 hover:decoration-rose-300 cursor-pointer rounded focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-rose-300/60">{problem.text}</button>
            {/each}
          {/if}
        </div>
        <button type="button" onclick={save} disabled={!allPlaced || poolProblems.length > 0 || isSaving} class="{PRIMARY} {isSaving ? 'working !opacity-100' : ''} shrink-0">
          {isSaving ? t("Menyimpan…") : category.bagan_count > 0 ? t("Ganti bagan lama") : t("Simpan bagan")}
        </button>
      </div>
    {/if}
  </div>
</div>

{#if confirmLeave}
  <Dialog title={t("Buang susunan ini?")} submit={t("Buang")} danger cancelLabel={t("Tetap di sini")} onclose={() => (confirmLeave = null)} onsubmit={discardAndLeave}>
    <p class="text-sm text-zinc-200 tabular-nums">{category?.is_beregu ? t("{n} tim sudah ditempatkan dan belum disimpan.", { n: placedCount }) : t("{n} atlet sudah ditempatkan dan belum disimpan.", { n: placedCount })}</p>
  </Dialog>
{/if}
