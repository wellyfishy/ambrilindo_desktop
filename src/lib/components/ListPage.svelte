<script lang="ts" module>
  export interface ListTab<K extends string = string> {
    key: K;
    label: string;
    count: number;
    /** Something still to do. */
    warn?: boolean;
    star?: boolean;
  }
  export interface ListColumn {
    label: string;
    /** Column width (Tailwind class); the others share the rest. */
    width?: string;
    center?: boolean;
    /** Only for screen readers (buttons at the end of the row). */
    silent?: boolean;
    /** Shape of the skeleton: a picture before the text, a second line, or a button. */
    picture?: boolean;
    second?: boolean;
    button?: boolean;
  }

  export const SECONDARY =
    "h-10 px-3.5 bg-white/[0.04] hover:bg-white/[0.08] text-zinc-200 hover:text-white font-semibold text-sm rounded-xl border border-white/[0.1] transition-colors flex items-center gap-2 whitespace-nowrap cursor-pointer disabled:opacity-40 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/40";
  export const PRIMARY =
    "h-10 px-4 bg-white text-black hover:bg-zinc-200 font-bold text-sm rounded-xl shadow-md transition-colors flex items-center gap-2 whitespace-nowrap cursor-pointer disabled:opacity-40 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/60 focus-visible:ring-offset-2 focus-visible:ring-offset-[#14161b]";
</script>

<script lang="ts" generics="T extends { id: number }, K extends string">
  import { t } from "$lib/i18n.svelte";
  import { tick, type Snippet } from "svelte";
  import { listRows, showRow } from "$lib/listMotion";
  import { bonesOut, glideMark, pop, popOut } from "$lib/motion";

  interface Props {
    /** What the list holds: "perguruan". */
    noun: string;
    total: number;
    /** The rows that match, in order. */
    rows: T[];
    loaded: boolean;
    /** Why there is nothing to show. */
    error?: string;
    onretry: () => void;
    tabs: ListTab<K>[];
    tab: K;
    search: string;
    searchHint: string;
    /** Everything else that decides what is shown (sort, other filters). */
    view?: string;
    /** Another filter than the tab or the search is on. */
    filtered?: boolean;
    /** Clears the filters of the page itself. */
    onreset?: () => void;
    columns: ListColumn[];
    actions?: Snippet;
    filters?: Snippet;
    row: Snippet<[T]>;
    /** Icon path and buttons for a list without anything in it. */
    icon: string;
    empty?: Snippet;
  }

  let {
    noun,
    total,
    rows,
    loaded,
    error = "",
    onretry,
    tabs,
    tab = $bindable(),
    search = $bindable(),
    searchHint,
    view = "",
    filtered = false,
    onreset,
    columns,
    actions,
    filters,
    row,
    icon,
    empty,
  }: Props = $props();

  const group = $props.id();
  const SIZES = [25, 50, 100];

  let size = $state(50);
  // Back to the first page whenever something else is shown.
  let chosen = $derived.by(() => {
    void [tab, search, view, size];
    return 1;
  });
  let pages = $derived(size === -1 ? 1 : Math.max(1, Math.ceil(rows.length / size)));
  let page = $derived(Math.min(chosen, pages));
  let first = $derived(size === -1 ? 0 : (page - 1) * size);
  let shown = $derived(size === -1 ? rows : rows.slice(first, first + size));
  let isFiltered = $derived(filtered || !!search.trim() || tab !== tabs[0].key);
  let phase = $derived(!loaded ? "loading" : error ? "failed" : rows.length > 0 ? "rows" : total === 0 ? "empty" : "nothing");

  let box = $state<HTMLElement | null>(null);

  function reset() {
    search = "";
    tab = tabs[0].key;
    onreset?.();
  }

  /** Goes to the page with this row and lights it up. Does nothing when a filter hides it. */
  export async function reveal(id: number) {
    const at = rows.findIndex((r) => r.id === id);
    if (at === -1) return;
    if (size !== -1) chosen = Math.floor(at / size) + 1;
    await tick();
    // After the rows have found their place.
    setTimeout(() => box && showRow(box, id));
  }
</script>

{#snippet bone(column: ListColumn, i: number)}
  {#if column.silent || column.button}
    <div class="bone h-8 w-14 {column.center ? 'mx-auto' : 'ml-auto'}"></div>
  {:else}
    <div class="flex items-center gap-3">
      {#if column.picture}<div class="bone w-9 h-9 shrink-0"></div>{/if}
      <div class="flex-1 space-y-2">
        <div class="bone h-3.5" style:width="{[62, 48, 70, 55, 66][i % 5]}%"></div>
        {#if column.second}<div class="bone h-2.5" style:width="{[34, 40, 28][i % 3]}%"></div>{/if}
      </div>
    </div>
  {/if}
{/snippet}

{#snippet head()}
  <thead class="bg-[#111215] sticky top-0 z-10 text-zinc-400 text-[13px] select-none">
    <tr class="shadow-[inset_0_-1px_0_rgb(255_255_255/0.08)]">
      {#each columns as column (column.label)}
        <th scope="col" class="{column.width ?? ''} px-4 py-2.5 font-semibold {column.center ? 'text-center' : ''}">
          <span class={column.silent ? "sr-only" : ""}>{column.label}</span>
        </th>
      {/each}
    </tr>
  </thead>
{/snippet}

<div class="h-full flex flex-col gap-3 px-6 py-5 select-none bg-[#14161b] text-zinc-200 overflow-hidden font-sans relative" aria-busy={!loaded}>
  <!-- What there is (click to filter), and what can be done -->
  <div class="flex flex-wrap items-center gap-x-4 gap-y-3 shrink-0">
    <div class="flex-1 grid gap-2" style="min-width: {tabs.length * 124}px; grid-template-columns: repeat({tabs.length}, minmax(0, 1fr))" role="radiogroup" aria-label={t("Tampilkan {noun}", { noun })}>
      {#each tabs as t (t.key)}
        <button
          type="button"
          role="radio"
          aria-checked={tab === t.key}
          onclick={() => (tab = t.key)}
          class="relative isolate text-left rounded-xl px-3 py-2 border bg-[#181a20] transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/50 {t.warn
            ? 'border-amber-500/35 hover:border-amber-400/70'
            : 'border-white/[0.08] hover:border-white/30'}"
        >
          <span class="flex items-center gap-1.5 text-[13px] font-semibold {t.warn ? 'text-amber-300' : 'text-zinc-300'}">
            {#if t.star}
              <svg class="w-3.5 h-3.5 text-amber-300 shrink-0" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M12 2l3.1 6.3 6.9 1-5 4.9 1.2 6.8L12 17.8 5.8 21l1.2-6.8-5-4.9 6.9-1z" /></svg>
            {:else if t.warn}
              <svg class="w-3.5 h-3.5 shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M12 9v4m0 4h.01M10.3 3.9L1.8 18a2 2 0 001.7 3h17a2 2 0 001.7-3L13.7 3.9a2 2 0 00-3.4 0z" /></svg>
            {/if}
            <span class="truncate">{t.label}</span>
          </span>
          <span class="block text-2xl leading-8 font-black tabular-nums {t.warn ? 'text-amber-300' : 'text-white'}">
            {#if !loaded}
              <span class="bone block h-6 w-10 my-1"></span>
            {:else}
              {#key t.count}<span in:pop class="inline-block origin-left">{error ? "–" : t.count}</span>{/key}
            {/if}
          </span>
          <span class="mark border-2 border-white/80 bg-white/[0.09] !-inset-px !w-[calc(100%+2px)] !h-[calc(100%+2px)]" use:glideMark={{ group, on: tab === t.key }} aria-hidden="true"></span>
        </button>
      {/each}
    </div>
    {#if actions}<div class="flex flex-wrap items-center gap-2">{@render actions()}</div>{/if}
  </div>

  <!-- Search, then the other filters -->
  <div class="flex flex-wrap items-center gap-2 shrink-0">
    <div class="relative flex-1 min-w-[240px]">
      <svg class="w-4 h-4 text-zinc-400 absolute left-3 top-1/2 -translate-y-1/2 pointer-events-none" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M21 21l-6-6m2-5a7 7 0 11-14 0 7 7 0 0114 0z" /></svg>
      <input
        type="text"
        bind:value={search}
        onkeydown={(e) => {
          if (e.key !== "Escape" || !search) return;
          e.preventDefault();
          search = "";
        }}
        placeholder={searchHint}
        aria-label={searchHint}
        class="w-full h-10 bg-[#181a20] text-sm text-white pl-9 pr-10 rounded-xl border border-white/[0.1] focus:border-white outline-none transition-colors placeholder:text-zinc-400 select-text"
      />
      {#if search}
        <button type="button" in:pop out:popOut onclick={() => (search = "")} aria-label={t("Hapus pencarian")} class="absolute right-1 top-1 w-8 h-8 rounded-lg text-zinc-400 hover:text-white hover:bg-white/[0.08] flex items-center justify-center cursor-pointer">
          <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M6 18L18 6M6 6l12 12" /></svg>
        </button>
      {/if}
    </div>
    {@render filters?.()}
    {#if isFiltered && phase !== "nothing"}
      <button type="button" in:pop out:popOut onclick={reset} class="h-10 px-3 rounded-xl text-sm font-semibold text-zinc-300 hover:text-white hover:bg-white/[0.06] transition-colors cursor-pointer whitespace-nowrap">{t("Tampilkan semua")}</button>
    {/if}
  </div>

  <div bind:this={box} use:listRows={{ view: `${tab}|${view}|${size}|${page}`, search }} class="relative flex-1 min-h-0 bg-[#181a20] border border-white/[0.08] rounded-2xl overflow-hidden flex flex-col shadow-lg">
    {#if phase === "rows"}
      <div data-scroll class="flex-1 overflow-y-auto overflow-x-hidden min-h-0">
        <table class="w-full table-fixed text-left border-collapse text-sm text-zinc-200 select-text">
          {@render head()}
          <tbody>
            {#each shown as item (item.id)}
              <tr data-row={item.id} class="border-b border-white/[0.05] hover:bg-white/[0.035] transition-colors">{@render row(item)}</tr>
            {/each}
          </tbody>
        </table>
      </div>
      <div class="bg-[#111215] border-t border-white/[0.08] px-4 h-12 flex items-center justify-between text-[13px] text-zinc-400 shrink-0">
        <div class="flex items-center gap-4 tabular-nums">
          <span role="status">{pages > 1 ? `${t("{first}–{x} dari", { first: first + 1, x: first + shown.length })} ` : ""}{rows.length}{pages === 1 && rows.length < total ? ` ${t("dari {n}", { n: total })}` : ""} {noun}</span>
          {#if rows.length > 50 || size !== 50}
            <label class="flex items-center gap-2">
              <span>{t("Per halaman")}</span>
              <select bind:value={size} class="h-8 bg-[#181a20] text-zinc-200 text-[13px] px-2 rounded-lg border border-white/[0.1] outline-none focus:border-white cursor-pointer">
                {#each SIZES as n (n)}<option value={n}>{n}</option>{/each}
                <option value={-1}>{t("Semua")}</option>
              </select>
            </label>
          {/if}
        </div>
        {#if pages > 1}
          <div class="flex items-center gap-1">
            {#each [{ step: -1, label: t("Halaman sebelumnya"), d: "M15 19l-7-7 7-7" }, { step: 1, label: t("Halaman berikutnya"), d: "M9 5l7 7-7 7" }] as b (b.step)}
              {#if b.step === 1}<span class="min-w-[92px] text-center text-zinc-300 tabular-nums">{t("Halaman {page}/{pages}", { page, pages })}</span>{/if}
              <button
                type="button"
                disabled={page + b.step < 1 || page + b.step > pages}
                onclick={() => (chosen = page + b.step)}
                aria-label={b.label}
                class="w-9 h-9 rounded-lg bg-white/[0.04] hover:bg-white/[0.1] border border-white/[0.08] text-zinc-200 hover:text-white disabled:opacity-30 disabled:pointer-events-none flex items-center justify-center transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/40"
              >
                <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d={b.d} /></svg>
              </button>
            {/each}
          </div>
        {/if}
      </div>
    {:else if phase !== "loading"}
      {#key phase}
        <div in:pop class="flex-1 flex flex-col items-center justify-center p-8 gap-4 text-center">
          <div class="w-14 h-14 rounded-2xl bg-white/[0.05] border border-white/[0.1] flex items-center justify-center {phase === 'failed' ? 'text-rose-300' : 'text-zinc-300'}" aria-hidden="true">
            <svg class="w-7 h-7" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="1.5"><path stroke-linecap="round" stroke-linejoin="round" d={phase === "failed" ? "M12 9v4m0 4h.01M10.3 3.9L1.8 18a2 2 0 001.7 3h17a2 2 0 001.7-3L13.7 3.9a2 2 0 00-3.4 0z" : icon} /></svg>
          </div>
          {#if phase === "failed"}
            <div role="alert">
              <p class="text-base font-bold text-white">{t("Daftar {noun} belum bisa dibuka", { noun })}</p>
              <p class="mt-1 text-sm text-zinc-300 max-w-md break-words select-text">{error}</p>
            </div>
            <button type="button" onclick={onretry} class={PRIMARY}>{t("Coba lagi")}</button>
          {:else if phase === "empty"}
            <p class="text-base font-bold text-white">{t("Belum ada {noun}", { noun })}</p>
            <div class="flex flex-wrap items-center justify-center gap-2">{@render empty?.()}</div>
          {:else}
            <p class="text-base font-bold text-white">{search.trim() ? t("\"{query}\" tidak ditemukan", { query: search.trim() }) : t("Tidak ada {noun} di pilihan ini", { noun })}</p>
            <button type="button" onclick={reset} class={PRIMARY}>{t("Tampilkan semua")}</button>
          {/if}
        </div>
      {/key}
    {/if}

    {#if !loaded}
      <div out:bonesOut class="bones absolute inset-0 z-10 bg-[#181a20]" role="status">
        <span class="sr-only">{t("Membuka daftar {noun}", { noun })}</span>
        <table class="w-full table-fixed text-left border-collapse" aria-hidden="true">
          {@render head()}
          <tbody>
            {#each { length: 14 } as _, i (i)}
              <tr class="border-b border-white/[0.05] h-[54px]">
                {#each columns as column, c (column.label)}<td class="px-4">{@render bone(column, i + c * 2)}</td>{/each}
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
  </div>
</div>
