<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import { onMount, tick } from "svelte";
  import { slide } from "svelte/transition";
  import { invoke } from "$lib/api_client";
  import { reason } from "$lib/eventData.svelte";
  import { festivalBagans, festivalBouts, festivalGroups, joinUnits, mixName, mixUnits, shortName, splitOff, suggestMixes, type FestivalMixGroupData, type MixUnit } from "$lib/festival_mix_helper";
  import { sortForDrawing } from "$lib/drawingOrder";
  import { bonesOut, dealChildren, glideHeight, isCalm, pop, spotlight, swapIn, swapOut } from "$lib/motion";
  import type { DrawingCategoryInfo, DrawingSummary } from "$lib/types";
  import Dialog, { FIELD } from "./Dialog.svelte";
  import DrawingDone from "./DrawingDone.svelte";
  import FestivalPickPartner from "./FestivalPickPartner.svelte";
  import FestivalSuggestions from "./FestivalSuggestions.svelte";
  import Fold from "./Fold.svelte";
  import { PRIMARY, SECONDARY } from "./ListPage.svelte";
  import Segmented from "./Segmented.svelte";
  import Tick from "./Tick.svelte";

  interface Props {
    eventId: number;
    /** Opened from this category: only this one (or the merge it belongs to) is chosen. */
    initialCategoryId?: number;
    onClose: () => void;
    /** Brackets changed: read them again, and open one of them. */
    onComplete: (opts?: { focusCategoryId?: number; silentToast?: boolean }) => void;
  }
  let { eventId, initialCategoryId, onClose, onComplete }: Props = $props();

  /** One line of the list: a class, or classes that are drawn together. In the shape of a category. */
  interface Row extends DrawingCategoryInfo {
    unit: MixUnit;
    /** One of its classes has brackets that a drawing throws away. */
    old: boolean;
  }
  type Tab = "all" | "new" | "drawn" | "played";

  let categories = $state.raw<DrawingCategoryInfo[]>([]);
  let mixGroups = $state.raw<FestivalMixGroupData[]>([]);
  let loaded = $state(false);
  let loadError = $state("");
  let error = $state("");
  let busy = $state(false);

  let units = $derived(mixUnits(categories.map((c) => ({ id: c.id, nama: c.nama_nomor_tanding, athletes: c.athlete_count, played: (c.finished_matches ?? 0) > 0 })), mixGroups));
  let suggested = $derived(suggestMixes(units).mixes);
  let rows = $derived.by(() => {
    const byId = new Map(categories.map((c) => [c.id, c]));
    return sortForDrawing(units.map((unit): Row => ({ ...byId.get(unit.id)!, unit, old: unit.classes.some((c) => byId.get(c.id)!.bagan_count > 0), nama_nomor_tanding: shortName(unit.nama), athlete_count: unit.athletes })));
  });

  const blocked = (r: Row) => (r.unit.played ? t("Sudah bertanding") : r.athlete_count < 1 ? t("Belum ada atlet") : null);
  const inTab: Record<Tab, (r: Row) => boolean> = {
    all: () => true,
    new: (r) => r.bagan_count === 0 && !r.unit.played,
    drawn: (r) => r.bagan_count > 0 && !r.unit.played,
    played: (r) => r.unit.played,
  };

  let tab = $state<Tab>("all");
  let search = $state("");
  /** Only the classes with one athlete. */
  let onlyAlone = $state(false);
  let chosen = $state.raw<number[]>([]);
  let shuffleType = $state<"kontingen" | "perguruan">("kontingen");

  let found = $derived.by(() => {
    const q = search.trim().toLowerCase();
    return q ? rows.filter((r) => [r.nama_nomor_tanding, ...r.unit.classes.map((c) => c.nama)].some((x) => x.toLowerCase().includes(q))) : rows;
  });
  let lonely = $derived(rows.filter((r) => r.athlete_count === 1 && !r.unit.played));
  let shown = $derived(onlyAlone ? lonely : found.filter(inTab[tab]));
  let free = $derived(shown.filter((r) => !blocked(r)));
  let freeChosen = $derived(free.filter((r) => chosen.includes(r.id)).length);
  let picked = $derived(rows.filter((r) => chosen.includes(r.id) && !blocked(r)));
  let replaced = $derived(picked.filter((r) => r.old));
  let alone = $derived(picked.filter((r) => r.athlete_count === 1));
  let bagans = $derived(picked.reduce((n, r) => n + festivalBagans(r.athlete_count), 0));

  function toggle(r: Row) {
    if (blocked(r)) return;
    chosen = chosen.includes(r.id) ? chosen.filter((id) => id !== r.id) : [...chosen, r.id];
  }
  function toggleShown() {
    const ids = free.map((r) => r.id);
    chosen = freeChosen === free.length ? chosen.filter((id) => !ids.includes(id)) : [...new Set([...chosen, ...ids])];
  }

  async function load(): Promise<void> {
    try {
      const [cats, groups] = await Promise.all([
        invoke<DrawingCategoryInfo[]>("get_drawing_eligible_festival_categories", { eventId }),
        invoke<FestivalMixGroupData[]>("get_festival_mix_groups", { eventId }),
      ]);
      categories = cats ?? [];
      mixGroups = groups ?? [];
      loadError = "";
    } catch (err) {
      loadError = reason(err);
    }
    loaded = true;
  }

  async function start() {
    loaded = false;
    loadError = "";
    await load();
    if (loadError) return;
    const asked = rows.find((r) => r.unit.classes.some((c) => c.id === initialCategoryId));
    if (asked) {
      chosen = blocked(asked) ? [] : [asked.id];
      await tick();
      document.getElementById(`drawing-category-${asked.id}`)?.scrollIntoView({ block: "center" });
      return;
    }
    chosen = rows.filter((r) => inTab.new(r) && !blocked(r)).map((r) => r.id);
    if (chosen.length > 0) tab = "new";
  }
  onMount(() => void start());

  // ---- Merging ----
  let pickFor = $state.raw<MixUnit | null>(null);
  let suggesting = $state(false);
  let merging = $state(false);
  /** What was merged or split has to be drawn (again), so it is chosen at once. Gives back what went wrong. */
  async function changeMix(next: FestivalMixGroupData[], touched: number[]): Promise<string> {
    if (merging || busy) return t("Tunggu sebentar, perubahan sebelumnya masih diproses.");
    merging = true;
    error = "";
    try {
      await invoke("save_festival_mix_groups", { eventId, mixGroups: next });
      mixGroups = next;
      const now = rows.filter((r) => !blocked(r) && (chosen.includes(r.id) || r.unit.classes.some((c) => touched.includes(c.id))));
      chosen = now.map((r) => r.id);
      if (tab === "drawn" || tab === "played") tab = "all";
      if (lonely.length === 0) onlyAlone = false;
      await tick();
      const row = rows.find((r) => r.unit.classes.some((c) => c.id === touched[0]));
      if (row && !onlyAlone) spotlight(document.getElementById(`drawing-category-${row.id}`));
      return "";
    } catch (err) {
      return reason(err);
    } finally {
      merging = false;
    }
  }
  const idsOf = (list: MixUnit[]) => list.flatMap((u) => u.classes.map((c) => c.id));
  const merge = (unit: MixUnit, others: MixUnit[]) =>
    changeMix(joinUnits(mixGroups, [unit, ...others], mixName([unit, ...others])), idsOf([unit, ...others]));
  const mergeAll = (mixes: MixUnit[][]) => changeMix(mixes.reduce((all, m) => joinUnits(all, m, mixName(m)), mixGroups), idsOf(mixes.flat()));
  const split = (u: MixUnit) => changeMix(splitOff(mixGroups, [u.id]), idsOf([u]));

  // ---- Drawing: what needs a yes is asked first ----
  let ask = $state<"alone" | "replace" | null>(null);
  function begin() {
    if (picked.length === 0) return;
    if (alone.length > 0) ask = "alone";
    else agreed();
  }
  function agreed() {
    if (replaced.length > 0) ask = "replace";
    else void draw();
  }

  let result = $state.raw<{ summary: DrawingSummary; drawn: Row[] } | null>(null);
  async function draw() {
    ask = null;
    busy = true;
    error = "";
    const drawn = picked;
    try {
      const summary = await invoke<DrawingSummary>("execute_drawing_festival_bagan", {
        eventId,
        // The host clears the old brackets of every class it gets, so the merged ones go along.
        categoryIds: drawn.flatMap((r) => r.unit.classes.map((c) => c.id)),
        shuffleType,
      });
      result = { summary, drawn };
      onComplete({ silentToast: true });
    } catch (err) {
      error = reason(err);
    } finally {
      busy = false;
    }
  }
  function openBagan(categoryId: number) {
    onComplete({ focusCategoryId: categoryId, silentToast: true });
    onClose();
  }
</script>

{#snippet warning()}
  <svg class="w-5 h-5 shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M12 9v4m0 4h.01M10.3 3.9L1.8 18a2 2 0 001.7 3h17a2 2 0 001.7-3L13.7 3.9a2 2 0 00-3.4 0z" /></svg>
{/snippet}

{#snippet row(r: Row)}
  {@const why = blocked(r)}
  {@const on = chosen.includes(r.id)}
  <div id="drawing-category-{r.id}" class="flex items-center gap-1 pr-1.5 rounded-xl border transition-colors {on ? 'bg-white/[0.07] border-white/40' : 'bg-[#111215] border-white/[0.07]'}">
    <button
      type="button"
      role="checkbox"
      aria-checked={on}
      disabled={!!why}
      onclick={() => toggle(r)}
      class="flex-1 min-w-0 min-h-12 pl-3.5 pr-2 py-2 rounded-xl flex items-center gap-3 text-left text-sm enabled:cursor-pointer disabled:cursor-not-allowed focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/60"
    >
      {#if why}
        <svg class="w-5 h-5 text-zinc-400 shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><rect x="5" y="11" width="14" height="9" rx="2" /><path d="M8 11V8a4 4 0 018 0v3" /></svg>
      {:else}
        <Tick {on} />
      {/if}
      <span class="flex-1 min-w-0">
        <span class="block font-semibold {why ? 'text-zinc-400' : 'text-white'}">{r.nama_nomor_tanding}</span>
        {#if r.unit.merged}<span class="block pt-0.5 text-[13px] text-zinc-400">{t("Gabungan {list}", { list: r.unit.classes.map((c) => `${shortName(c.nama)} (${c.athletes})`).join(" + ") })}</span>{/if}
      </span>
      {#if why}
        <span class="shrink-0 text-zinc-400">{why}</span>
      {:else if r.old && on}
        <span class="shrink-0 text-amber-300 font-semibold">{t("Bagan lama diganti")}</span>
      {:else if r.bagan_count > 0}
        <span class="shrink-0 text-zinc-400">{t("Sudah drawing")}</span>
      {/if}
      {#if r.athlete_count > 0}
        <span class="shrink-0 text-right tabular-nums w-32 {r.athlete_count === 1 && !why ? 'text-amber-300 font-semibold' : 'text-zinc-300'}">
          {r.athlete_count === 1 ? t("1 atlet") : t("{n} atlet, {groups} grup", { n: r.athlete_count, groups: festivalGroups(r.athlete_count) })}
        </span>
      {/if}
    </button>
    {#if r.unit.merged && !r.unit.played}
      <button type="button" disabled={merging} onclick={async () => (error = await split(r.unit))} aria-label={t("Pisahkan {name}", { name: r.nama_nomor_tanding })} class="h-9 px-3 rounded-lg text-[13px] font-semibold text-zinc-200 hover:text-white hover:bg-white/[0.1] border border-white/[0.14] transition-colors cursor-pointer whitespace-nowrap focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/50">{t("Pisahkan")}</button>
    {/if}
    {#if !why && r.athlete_count === 1}
      <button type="button" disabled={merging} onclick={() => (pickFor = r.unit)} aria-label={t("Gabungkan {name}", { name: r.nama_nomor_tanding })} class="h-8 px-3 rounded-lg text-[13px] font-bold bg-amber-500/15 enabled:hover:bg-amber-500/30 text-amber-200 border border-amber-500/40 whitespace-nowrap transition-colors enabled:cursor-pointer disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-amber-300/60">{t("Gabungkan")}</button>
    {:else if !why && r.athlete_count > 1}
      <button type="button" disabled={merging} onclick={() => (pickFor = r.unit)} aria-label={t("Gabungkan {name} dengan nomor tanding lain", { name: r.nama_nomor_tanding })} title={t("Gabungkan dengan nomor tanding lain")} class="w-9 h-9 rounded-lg flex items-center justify-center text-zinc-400 hover:text-white hover:bg-white/[0.1] transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/50">
        <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M4 5h4c4 0 4 7 8 7h4M4 19h4c4 0 4-7 8-7M17 8.5l3.5 3.5-3.5 3.5" /></svg>
      </button>
    {/if}
  </div>
{/snippet}

<Dialog
  title={result ? t("Drawing festival selesai") : t("Drawing festival")}
  width="max-w-4xl"
  outside={false}
  {error}
  {busy}
  submit={result ? undefined : picked.length > 0 ? t("Drawing {n} nomor tanding jadi {bagans} bagan", { n: picked.length, bagans }) : t("Drawing")}
  submitting={t("Drawing {n} nomor tanding…", { n: picked.length })}
  disabled={picked.length === 0}
  onclose={onClose}
  onsubmit={begin}
>
  <!-- Enter in the search field does not start anything. -->
  <div role="presentation" class="swap" use:glideHeight={!!result} onkeydown={(e) => e.key === "Enter" && e.target instanceof HTMLInputElement && e.preventDefault()}>
    {#if result}
      <div in:swapIn={{ from: 1 }}>
        <DrawingDone summary={{ ...result.summary, categories_processed: result.drawn.length }} drawn={result.drawn} what={t("nomor tanding festival")} bouts={result.drawn.reduce((n, r) => n + festivalBouts(r.athlete_count), 0)} {shuffleType} onopen={openBagan} />
      </div>
    {:else}
      <div out:swapOut={{ to: -1 }}>
        <div>
          {#if loaded && lonely.length > 0}
            <div transition:slide={{ duration: isCalm() ? 0 : 220 }}>
              <div class="mb-4 pl-4 pr-2 py-2 rounded-xl bg-amber-500/10 border border-amber-400/35 flex flex-wrap items-center gap-x-3 gap-y-2 text-sm text-amber-100">
                {@render warning()}
                <span class="flex-1 min-w-60"><b class="text-white">{t("{n} nomor tanding", { n: lonely.length })}</b> {t("hanya punya satu atlet")}</span>
                <button type="button" aria-pressed={onlyAlone} onclick={() => ((onlyAlone = !onlyAlone), (search = ""), (tab = "all"))} class={SECONDARY}>{onlyAlone ? t("Tampilkan semua") : t("Tampilkan")}</button>
                {#if suggested.length > 0}<button type="button" onclick={() => (suggesting = true)} class={PRIMARY}>{t("Gabungkan saran ({n})", { n: suggested.length })}</button>{/if}
              </div>
            </div>
          {/if}
          <div class="flex flex-wrap items-center gap-2.5 pb-3">
            <Segmented
              label={t("Tampilkan")}
              value={tab}
              onpick={(v) => ((tab = v), (onlyAlone = false))}
              options={([["all", t("Semua")], ["new", t("Belum drawing")], ["drawn", t("Sudah drawing")], ["played", t("Sudah bertanding")]] as [Tab, string][]).map(([value, label]) => ({ value, label, count: loaded && !loadError ? found.filter(inTab[value]).length : undefined }))}
            />
            <div class="relative flex-1 min-w-48">
              <svg class="w-4 h-4 absolute left-3.5 top-1/2 -translate-y-1/2 text-zinc-400 pointer-events-none" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M21 21l-4.35-4.35M17 11a6 6 0 11-12 0 6 6 0 0112 0z" /></svg>
              <input data-first type="text" bind:value={search} oninput={() => (onlyAlone = false)} placeholder={t("Cari nomor tanding")} aria-label={t("Cari nomor tanding")} class="{FIELD} pl-10" />
            </div>
          </div>
        </div>

        <div class="h-[min(44vh,400px)] flex flex-col min-h-0 relative">
          {#if !loaded}
            <div out:bonesOut class="bones absolute inset-0 space-y-2 z-10" aria-hidden="true">
              {#each { length: 8 } as _, i (i)}<div class="bone h-12" style="opacity: {1 - i * 0.1}"></div>{/each}
            </div>
            <p class="sr-only" role="status">{t("Memuat nomor tanding festival")}</p>
          {:else if loadError}
            <div class="m-auto text-center space-y-4" role="alert">
              <p class="text-sm text-rose-200 max-w-md select-text">{loadError}</p>
              <button type="button" onclick={start} class="{PRIMARY} mx-auto">{t("Coba lagi")}</button>
            </div>
          {:else if rows.length === 0}
            <p class="m-auto text-base font-semibold text-zinc-300 text-center max-w-sm">{t("Belum ada nomor tanding yang namanya memuat kata FESTIVAL")}</p>
          {:else if shown.length === 0}
            <div class="m-auto text-center space-y-4">
              <p class="text-base font-semibold text-zinc-200">{search.trim() ? t("Tidak ada \"{query}\" di sini", { query: search.trim() }) : onlyAlone ? t("Semua nomor tanding sudah punya lawan") : tab === "new" ? t("Semua nomor tanding sudah drawing") : t("Belum ada")}</p>
              {#if tab !== "all" || search || onlyAlone}<button type="button" onclick={() => ((search = ""), (tab = "all"), (onlyAlone = false))} class="{SECONDARY} mx-auto">{t("Tampilkan semua")}</button>{/if}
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
              <div class="space-y-1.5" use:dealChildren={`${tab}|${onlyAlone}`}>
                {#each shown as r, i (r.id)}
                  {#if i === 0 || shown[i - 1].is_kumite !== r.is_kumite}
                    <h4 class="text-[13px] font-semibold text-zinc-400 {i > 0 ? 'pt-3' : ''} pb-0.5">{r.is_kumite ? t("Kumite") : t("Kata")}</h4>
                  {/if}
                  {@render row(r)}
                {/each}
              </div>
            </div>
          {/if}
        </div>

        <div class="pt-4">
          <Fold title={t("Pengaturan")} now={[t("Dipisah menurut {by}", { by: shuffleType === "kontingen" ? t("kontingen") : t("perguruan") })]}>
            <div class="space-y-2">
              <h4 class="text-sm font-semibold text-zinc-300">{t("Atlet dipisah menurut")}</h4>
              <Segmented label={t("Atlet dipisah menurut")} value={shuffleType} onpick={(v) => (shuffleType = v)} options={[{ value: "kontingen", label: t("Kontingen", { ctx: "satu" }) }, { value: "perguruan", label: t("Perguruan", { ctx: "satu" }) }]} />
            </div>
          </Fold>
        </div>
      </div>
    {/if}
  </div>
</Dialog>

{#if ask === "alone"}
  <Dialog title={t("{n} nomor tanding hanya punya satu atlet", { n: alone.length })} submit={t("Tetap drawing")} onclose={() => (ask = null)} onsubmit={agreed}>
    {#snippet extra()}
      <button type="button" onclick={() => ((ask = null), (search = ""), (tab = "all"), (onlyAlone = true))} class={SECONDARY}>{t("Gabungkan dulu")}</button>
    {/snippet}
    <p class="pb-3 text-sm text-amber-200 flex items-center gap-2.5">{@render warning()}{t("Tidak ada lawannya, jadi atletnya langsung juara.")}</p>
    <ul class="max-h-60 overflow-y-auto rounded-xl bg-[#111215] border border-white/[0.08] divide-y divide-white/[0.05] text-sm">
      {#each alone as r (r.id)}<li class="px-3.5 py-2.5 text-zinc-200">{r.nama_nomor_tanding}</li>{/each}
    </ul>
  </Dialog>
{:else if ask === "replace"}
  <Dialog title={t("Ganti bagan lama di {n} nomor tanding?", { n: replaced.length })} submit={t("Ganti dan drawing")} onclose={() => (ask = null)} onsubmit={draw}>
    <p class="pb-3 text-sm text-amber-200 flex items-center gap-2.5">{@render warning()}{t("Susunan yang lama hilang.")}</p>
    <ul class="max-h-60 overflow-y-auto rounded-xl bg-[#111215] border border-white/[0.08] divide-y divide-white/[0.05] text-sm">
      {#each replaced as r (r.id)}<li class="px-3.5 py-2.5 text-zinc-200">{r.nama_nomor_tanding}</li>{/each}
    </ul>
  </Dialog>
{/if}

{#if pickFor}
  {@const unit = pickFor}
  <FestivalPickPartner {unit} {units} {suggested} merge={(others) => merge(unit, others)} onclose={() => (pickFor = null)} />
{/if}

{#if suggesting}
  <FestivalSuggestions {suggested} merge={mergeAll} onclose={() => (suggesting = false)} />
{/if}
