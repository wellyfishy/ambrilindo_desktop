<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import { onMount } from "svelte";
  import { slide } from "svelte/transition";
  import { invoke } from "$lib/api_client";
  import { subscribeBracketUpdates } from "$lib/liveSync";
  import { reason } from "$lib/eventData.svelte";
  import type { StandingItem, SummaryBaganResult, SummaryJuaraResult, SummaryWinnerAthlete } from "$lib/types";
  import { bonesOut, dealChildren, isCalm, pop, popOut } from "$lib/motion";
  import { printWithOrientation } from "$lib/print_helper";
  import { resolveMediaLogos } from "$lib/media_helper";
  import KlasemenMedaliPrintSheet from "./KlasemenMedaliPrintSheet.svelte";
  import { PRIMARY, SECONDARY } from "./ListPage.svelte";
  import Medal from "./Medal.svelte";
  import PageNote from "./PageNote.svelte";
  import Segmented from "./Segmented.svelte";

  interface Props {
    eventId: number;
    eventName?: string;
    hostAddress?: string;
    /** To Juara per bagan. */
    onOpenWinners: () => void;
  }

  let { eventId, eventName = "", hostAddress = "", onOpenWinners }: Props = $props();

  type Tab = "perguruan" | "kontingen";

  let summaryData = $state<SummaryJuaraResult | null>(null);
  let errorMessage = $state("");
  let logoMap = $state<Record<string, string>>({});
  /** There are champions, but only in classes that do not count here (festival, BOB). */
  let onlyUncounted = $state(false);

  // Default to perguruan first per FORKI domain guidelines
  let activeTab = $state<Tab>("perguruan");
  let tabName = $derived(activeTab === "perguruan" ? t("perguruan") : t("kontingen"));
  let searchQuery = $state("");
  let filterOnlyWithMedals = $state(true);
  /** Opened rows, by tab and id: a perguruan and a kontingen can have the same id. */
  let opened = $state<Record<string, boolean>>({});
  /** One row opens with movement, all of them at once do not. */
  let atOnce = $state(false);

  $effect(() => {
    if (eventId) {
      summaryData = null;
      opened = {};
      loadSummaryData();
    }
  });

  // New results come in by themselves: nothing blinks and what was open stays open.
  onMount(() => {
    let timer: ReturnType<typeof setTimeout> | null = null;
    const unsub = subscribeBracketUpdates(() => {
      if (timer) clearTimeout(timer);
      timer = setTimeout(() => {
        timer = null;
        loadSummaryData();
      }, 350);
    });
    return () => {
      unsub();
      if (timer) clearTimeout(timer);
    };
  });

  const medals = (d: SummaryJuaraResult) => d.total_gold + d.total_silver + d.total_bronze + d.total_uncounted;

  let asked = 0;
  async function loadSummaryData() {
    if (!eventId) return;
    const mine = ++asked;
    try {
      const res = await invoke<SummaryJuaraResult>("get_summary_juara", { eventId });
      const winners = medals(res) > 0 ? null : await invoke<SummaryBaganResult>("get_summary_bagan", { eventId }).catch(() => null);
      if (mine !== asked) return;
      onlyUncounted = !!winners?.bagans.some((b) => b.winners.length > 0);
      errorMessage = "";
      summaryData = res;
      const logos = [...res.utusan_standings, ...res.perguruan_standings].flatMap((k) => k.logo ?? []);
      if (logos.length > 0) resolveMediaLogos(logos, hostAddress).then((resolved) => (logoMap = resolved));
    } catch (err) {
      if (mine === asked) errorMessage = reason(err);
    }
  }

  function retry() {
    errorMessage = "";
    loadSummaryData();
  }

  let currentList = $derived(!summaryData ? [] : activeTab === "perguruan" ? summaryData.perguruan_standings : summaryData.utusan_standings);
  let filteredList = $derived.by(() => {
    const q = searchQuery.toLowerCase().trim();
    return currentList.filter((item) => (!q || nameOf(item).toLowerCase().includes(q)) && (!filterOnlyWithMedals || item.total > 0 || item.uncounted_gold > 0));
  });

  /** Athletes without one are registered under "-". */
  function nameOf(item: StandingItem): string {
    return /^[-–—\s]*$/.test(item.nama) ? t("Tanpa {team}", { team: tabName }) : item.nama;
  }

  const keyOf = (item: StandingItem) => `${activeTab}-${item.id}`;
  let allOpen = $derived(filteredList.length > 0 && filteredList.every((i) => opened[keyOf(i)]));

  function toggleRow(item: StandingItem) {
    atOnce = false;
    opened[keyOf(item)] = !opened[keyOf(item)];
  }

  function toggleAll() {
    atOnce = true;
    const open = !allOpen;
    for (const item of filteredList) opened[keyOf(item)] = open;
  }

  function resetFilters() {
    searchQuery = "";
    filterOnlyWithMedals = true;
  }

  function groupsOf(item: StandingItem): { label: string; color: string; winners: SummaryWinnerAthlete[] }[] {
    const of = (place: string) => item.winners.filter((w) => w.is_counted && w.juara.startsWith(place));
    return [
      { label: t("Emas"), color: "bg-amber-400", winners: of("1") },
      { label: t("Perak"), color: "bg-slate-300", winners: of("2") },
      { label: t("Perunggu"), color: "bg-orange-600", winners: of("3") },
      { label: t("Emas tanpa lawan, tidak dihitung"), color: "border-2 border-amber-400", winners: item.winners.filter((w) => !w.is_counted) },
    ].filter((g) => g.winners.length > 0);
  }

  let phase = $derived(
    errorMessage && !summaryData
      ? "failed"
      : !summaryData
        ? "loading"
        : medals(summaryData) === 0 && filterOnlyWithMedals
          ? "empty"
          : filteredList.length === 0
            ? "nothing"
            : "list",
  );

  const COLS = "grid grid-cols-[72px_minmax(0,1fr)_76px_76px_88px_76px_36px] gap-2 px-4 items-center";
  /** Rank 1, 2 and 3 with a counted medal; a rank can be shared. */
  const TOP: Record<number, string> = {
    1: "bg-gradient-to-r from-amber-400/25 via-amber-400/[0.07] to-transparent",
    2: "bg-gradient-to-r from-slate-200/[0.17] via-slate-200/[0.04] to-transparent",
    3: "bg-gradient-to-r from-orange-500/[0.17] via-orange-500/[0.04] to-transparent",
  };
  const isTop = (item: StandingItem) => item.rank <= 3 && item.total > 0 && !searchQuery.trim();
</script>

<svelte:head>
  <style>
    @page {
      size: A4 portrait;
      margin: 8mm;
    }
  </style>
</svelte:head>

{#snippet dot(color: string)}<span class="w-2.5 h-2.5 rounded-full {color}" aria-hidden="true"></span>{/snippet}

<div class="h-full flex flex-col px-6 py-5 select-none bg-[#14161b] text-zinc-200 overflow-hidden font-sans print-sheet">
  <div class="no-print flex-1 flex flex-col gap-3 min-h-0" aria-busy={phase === "loading"}>
    <div class="flex flex-wrap items-center justify-between gap-x-5 gap-y-3 shrink-0 min-h-10">
      <div class="flex flex-wrap items-center gap-x-5 gap-y-2 text-sm" aria-label={t("Jumlah medali")}>
        {#each [[t("emas"), summaryData?.total_gold, "bg-amber-400"], [t("perak"), summaryData?.total_silver, "bg-slate-300"], [t("perunggu"), summaryData?.total_bronze, "bg-orange-600"]] as const as [label, count, color] (label)}
          <span class="flex items-center gap-2 text-zinc-300">
            {@render dot(color)}
            {#if count === undefined}<span class="bone h-6 w-8"></span>{:else}{#key count}<strong in:pop class="text-xl font-black text-white tabular-nums">{count}</strong>{/key}{/if}
            {label}
          </span>
        {/each}
        {#if summaryData && summaryData.total_uncounted > 0}
          <span class="text-zinc-400"><strong class="font-bold text-zinc-200 tabular-nums">{summaryData.total_uncounted}</strong> {t("emas tanpa lawan tidak dihitung")}</span>
        {/if}
      </div>
      <button type="button" onclick={() => printWithOrientation("portrait", "8mm")} disabled={!summaryData || medals(summaryData) === 0} class={SECONDARY}>
        <svg class="w-[18px] h-[18px]" fill="none" stroke="currentColor" stroke-width="2" viewBox="0 0 24 24" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M17 17h2a2 2 0 002-2v-4a2 2 0 00-2-2H5a2 2 0 00-2 2v4a2 2 0 002 2h2m2 4h6a2 2 0 002-2v-4H7v4a2 2 0 002 2zm8-12V5a2 2 0 00-2-2H9a2 2 0 00-2 2v4h10z" /></svg>
        {t("Cetak")}
      </button>
    </div>

    <div class="flex flex-wrap items-center gap-2 shrink-0">
      <Segmented
        label={t("Klasemen")}
        value={activeTab}
        onpick={(v) => (activeTab = v)}
        options={[
          { value: "perguruan" as const, label: t("Perguruan"), count: summaryData?.perguruan_standings.length ?? 0 },
          { value: "kontingen" as const, label: t("Kontingen"), count: summaryData?.utusan_standings.length ?? 0 },
        ]}
      />
      <div class="relative flex-1 min-w-[220px]">
        <svg class="w-4 h-4 text-zinc-400 absolute left-3 top-1/2 -translate-y-1/2 pointer-events-none" fill="none" stroke="currentColor" stroke-width="2" viewBox="0 0 24 24" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M21 21l-4.35-4.35M17 11a6 6 0 11-12 0 6 6 0 0112 0z" /></svg>
        <input
          type="text"
          bind:value={searchQuery}
          onkeydown={(e) => {
            if (e.key !== "Escape" || !searchQuery) return;
            e.preventDefault();
            searchQuery = "";
          }}
          placeholder={t("Cari {team}", { team: tabName })}
          aria-label={t("Cari {team}", { team: tabName })}
          class="w-full h-11 bg-[#181a20] text-sm text-white pl-9 pr-10 rounded-xl border border-white/[0.1] focus:border-white outline-none transition-colors placeholder:text-zinc-400 select-text"
        />
        {#if searchQuery}
          <button type="button" in:pop out:popOut onclick={() => (searchQuery = "")} aria-label={t("Hapus pencarian")} class="absolute right-1.5 top-1.5 w-8 h-8 rounded-lg text-zinc-400 hover:text-white hover:bg-white/[0.08] flex items-center justify-center transition-colors cursor-pointer">
            <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M6 18L18 6M6 6l12 12" /></svg>
          </button>
        {/if}
      </div>
      <button
        type="button"
        role="switch"
        aria-checked={filterOnlyWithMedals}
        onclick={() => (filterOnlyWithMedals = !filterOnlyWithMedals)}
        class="{SECONDARY} !h-11"
      >
        <span class="relative inline-block w-9 h-5 rounded-full transition-colors {filterOnlyWithMedals ? 'bg-emerald-500' : 'bg-zinc-600'}" aria-hidden="true">
          <span class="absolute top-0.5 left-0.5 w-4 h-4 rounded-full bg-white transition-transform {filterOnlyWithMedals ? 'translate-x-4' : ''}"></span>
        </span>
        {t("Hanya peraih medali")}
      </button>
      <button type="button" onclick={toggleAll} disabled={phase !== "list"} class="{SECONDARY} !h-11">{allOpen ? t("Tutup semua") : t("Buka semua")}</button>
    </div>

    <div class="relative flex-1 min-h-0 rounded-2xl border border-white/[0.08] bg-[#181a20] overflow-hidden flex flex-col shadow-lg">
      {#if phase === "failed"}
        <PageNote failed title={t("Juara umum belum bisa dibuka")} text={errorMessage}>
          <button type="button" onclick={retry} class={PRIMARY}>{t("Coba lagi")}</button>
        </PageNote>
      {:else if phase === "empty"}
        <PageNote
          title={onlyUncounted ? t("Juara festival dan Best of the Best tidak masuk Juara umum") : t("Belum ada medali")}
          icon="M12 15a6 6 0 100-12 6 6 0 000 12zM8.5 14L7 22l5-3 5 3-1.5-8"
        >
          {#if onlyUncounted}<button type="button" onclick={onOpenWinners} class={PRIMARY}>{t("Lihat Juara per bagan")}</button>{/if}
        </PageNote>
      {:else if phase === "nothing"}
        <PageNote title={searchQuery.trim() ? t("\"{query}\" tidak ditemukan", { query: searchQuery.trim() }) : t("Belum ada {team}", { team: tabName })} icon="M21 21l-4.35-4.35M17 11a6 6 0 11-12 0 6 6 0 0112 0z">
          {#if searchQuery.trim()}<button type="button" onclick={resetFilters} class={PRIMARY}>{t("Tampilkan semua")}</button>{/if}
        </PageNote>
      {:else if phase === "list"}
        <div class="flex-1 min-h-0 overflow-y-auto scrollbar-thin">
          <div class="{COLS} sticky top-0 z-10 h-11 bg-[#111215] text-zinc-300 text-[13px] font-semibold shadow-[inset_0_-1px_0_rgb(255_255_255/0.08)]">
            <span class="text-center">{t("Peringkat")}</span>
            <span>{activeTab === "perguruan" ? t("Perguruan", { ctx: "satu" }) : t("Kontingen", { ctx: "satu" })}</span>
            <span class="flex items-center justify-center gap-1.5">{@render dot("bg-amber-400")}{t("Emas")}</span>
            <span class="flex items-center justify-center gap-1.5">{@render dot("bg-slate-300")}{t("Perak")}</span>
            <span class="flex items-center justify-center gap-1.5">{@render dot("bg-orange-600")}{t("Perunggu")}</span>
            <span class="text-center">{t("Total")}</span>
          </div>
          <div use:dealChildren={`${activeTab}${filterOnlyWithMedals}`}>
            {#each filteredList as item (keyOf(item))}
              {@const open = !!opened[keyOf(item)]}
              {@const top = isTop(item)}
              <div class="border-b border-white/[0.06]">
                <button
                  type="button"
                  aria-expanded={open}
                  aria-label={t("{name}: {g} emas, {s} perak, {b} perunggu. {open} atletnya", { name: nameOf(item), g: item.gold, s: item.silver, b: item.bronze, open: open ? t("Tutup") : t("Lihat") })}
                  onclick={() => toggleRow(item)}
                  class="{COLS} w-full text-left cursor-pointer transition-colors hover:bg-white/[0.05] focus-visible:outline-none focus-visible:bg-white/[0.08] {top ? `${TOP[item.rank]} ${item.rank === 1 ? 'min-h-[76px]' : 'min-h-16'}` : 'min-h-12'}"
                >
                  <span class="flex justify-center">
                    {#if top}<Medal place={item.rank} big={item.rank === 1} />{:else}<span class="text-sm font-bold text-zinc-400 tabular-nums">{item.total > 0 ? item.rank : "–"}</span>{/if}
                  </span>
                  <span class="flex flex-wrap items-center gap-x-3 min-w-0 py-1.5">
                    {#if item.logo && logoMap[item.logo]}
                      <img src={logoMap[item.logo]} alt="" class="{top ? 'w-9 h-9' : 'w-7 h-7'} object-contain shrink-0" onerror={(e) => ((e.currentTarget as HTMLElement).style.display = "none")} />
                    {/if}
                    <span class="min-w-0 break-words leading-snug text-white {top ? (item.rank === 1 ? 'text-xl font-black tracking-tight' : 'text-base font-extrabold') : 'text-sm font-semibold'}">{nameOf(item)}</span>
                    {#if item.uncounted_gold > 0}<span class="text-[13px] text-amber-300 shrink-0">{t("+{n} tanpa lawan", { n: item.uncounted_gold })}</span>{/if}
                  </span>
                  {#each [[item.gold, "text-amber-300"], [item.silver, "text-slate-100"], [item.bronze, "text-orange-400"], [item.total, "text-white"]] as const as [n, color], i (i)}
                    <span class="text-center tabular-nums {top ? (item.rank === 1 ? 'text-2xl' : 'text-lg') : 'text-[15px]'} {n === 0 ? 'text-zinc-400 font-semibold' : `${color} font-black`}">{n}</span>
                  {/each}
                  <svg class="w-4 h-4 mx-auto transition-transform duration-200 {open ? 'rotate-180 text-white' : 'text-zinc-400'}" fill="none" stroke="currentColor" stroke-width="2.5" viewBox="0 0 24 24" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M19 9l-7 7-7-7" /></svg>
                </button>
                {#if open}
                  <div transition:slide={{ duration: atOnce || isCalm() ? 0 : 240 }}>
                    <div class="pl-24 pr-4 pb-5 pt-3 space-y-4">
                      {#each groupsOf(item) as g (g.label)}
                        <section aria-label={g.label}>
                          <h3 class="flex items-center gap-2 text-sm font-bold text-white mb-2">{@render dot(g.color)}{g.label} <span class="font-normal text-zinc-400 tabular-nums">{g.winners.length}</span></h3>
                          <ul class="grid grid-cols-2 2xl:grid-cols-3 gap-x-5 gap-y-2.5 pl-[18px]">
                            {#each g.winners as winner}
                              {@const other = activeTab === "perguruan" ? winner.utusan_nama : winner.perguruan_nama}
                              <li class="min-w-0 text-[13px] leading-snug select-text">
                                <span class="block text-sm font-semibold text-white break-words">{winner.nama_atlet}</span>
                                {#if other && other !== "-" && other !== item.nama}<span class="block text-zinc-200 break-words">{other}</span>{/if}
                                <span class="block text-zinc-400 break-words">{winner.bagan_kode ? `${winner.bagan_kode} ` : ""}{winner.bagan_nama}</span>
                              </li>
                            {/each}
                          </ul>
                        </section>
                      {:else}
                        <p class="text-sm text-zinc-400 text-center py-1">{t("Belum ada medali")}</p>
                      {/each}
                    </div>
                  </div>
                {/if}
              </div>
            {/each}
          </div>
        </div>
      {/if}
      {#if phase === "loading"}
        <div out:bonesOut class="bones absolute inset-0 z-10 bg-[#181a20]" role="status">
          <span class="sr-only">{t("Membuka Juara umum")}</span>
          <div aria-hidden="true">
            <div class="h-11 bg-[#111215]"></div>
            {#each { length: 12 } as _, i (i)}
              <div class="{COLS} border-b border-white/[0.06] {i === 0 ? 'h-[76px]' : i < 3 ? 'h-16' : 'h-12'}">
                <span class="bone !rounded-full mx-auto {i === 0 ? 'w-9 h-9' : 'w-7 h-7'}"></span>
                <span class="bone h-4" style:width="{[34, 26, 40, 22, 30][i % 5]}%"></span>
                {#each { length: 4 } as _, c (c)}<span class="bone h-4 w-7 mx-auto"></span>{/each}
              </div>
            {/each}
          </div>
        </div>
      {/if}
    </div>
  </div>

  <!-- ================= PRINT VIEW: MENGAMBIL DARI KOMPONEN BERSAMA KLASEMEN ================= -->
  <section class="print-only hidden booklet-page-portrait bg-white text-slate-900 p-8 print:p-0 rounded-md shadow-none border-none">
    <KlasemenMedaliPrintSheet
      standingsKontingen={summaryData?.utusan_standings ?? []}
      standingsPerguruan={summaryData?.perguruan_standings ?? []}
      totalGold={summaryData?.total_gold ?? 0}
      totalSilver={summaryData?.total_silver ?? 0}
      totalBronze={summaryData?.total_bronze ?? 0}
      grandTotal={(summaryData?.total_gold ?? 0) + (summaryData?.total_silver ?? 0) + (summaryData?.total_bronze ?? 0)}
      eventName={summaryData?.event_name || eventName}
      pageLabelKontingen={t("Klasemen Medali Kontingen")}
      pageLabelPerguruan={t("Klasemen Medali Perguruan")}
      {logoMap}
    />
  </section>
</div>

<style>
  @media print {
    @page {
      size: A4 portrait;
      margin: 8mm;
    }
    :global(body) {
      background: white !important;
      color: black !important;
    }
    .print-sheet {
      background: white !important;
      color: black !important;
      padding: 0 !important;
      overflow: visible !important;
    }
    :global(.print-sheet div) {
      border-color: #cbd5e1 !important;
    }
    .no-print {
      display: none !important;
    }
    .print-only {
      display: block !important;
    }
  }
</style>
