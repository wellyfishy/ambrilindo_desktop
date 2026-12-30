<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import { onMount } from "svelte";
  import { invoke } from "$lib/api_client";
  import { subscribeBracketUpdates } from "$lib/liveSync";
  import { isBobBaganName } from "$lib/bagan_helpers";
  import type { BaganDaysResult, SummaryBaganResult, SummaryBaganItem } from "$lib/types";
  import { groupJuaraByDay } from "$lib/juaraDays";
  import { bonesOut, dealChildren, pop, popOut } from "$lib/motion";
  import { printWithOrientation } from "$lib/print_helper";
  import { resolveMediaLogos } from "$lib/media_helper";
  import { reason } from "$lib/eventData.svelte";
  import { dayName } from "$lib/timetable_helpers";
  import DaftarJuaraPrintSheet from "./DaftarJuaraPrintSheet.svelte";
  import { PRIMARY, SECONDARY } from "./ListPage.svelte";
  import Medal from "./Medal.svelte";
  import PageNote from "./PageNote.svelte";
  import Segmented from "./Segmented.svelte";

  interface Props {
    eventId: number;
    eventName?: string;
    hostAddress?: string;
    onOpenBobModal?: () => void;
    onOpenBagan: (id: number, name: string) => void;
    /** To the page where the brackets are drawn. */
    onOpenCategories?: () => void;
  }

  let { eventId, eventName = t("Event"), hostAddress, onOpenBobModal, onOpenBagan, onOpenCategories }: Props = $props();

  type Division = "prestasi" | "festival" | "bob";

  let errorMessage = $state("");
  let summaryData = $state<SummaryBaganResult | null>(null);
  // Jadwal day of each bagan: the list (and its printout) is split per day
  let baganDays = $state<BaganDaysResult | null>(null);
  let logoMap = $state<Record<string, string>>({});

  // Filters & Search
  let searchQuery = $state("");
  let filterType = $state<"all" | "kata" | "kumite">("all");
  let filterDivision = $state<"all" | Division>("all");
  let filterStatus = $state<"all" | "completed" | "uncompleted">("all");
  let filterDay = $state<string>("all");

  $effect(() => {
    if (eventId) {
      filterDay = "all";
      summaryData = null;
      loadSummaryBagan();
    }
  });

  // New results come in by themselves: nothing blinks and the list stays where it is.
  onMount(() => {
    let timer: ReturnType<typeof setTimeout> | null = null;
    const unsub = subscribeBracketUpdates(() => {
      if (timer) clearTimeout(timer);
      timer = setTimeout(() => {
        timer = null;
        loadSummaryBagan();
      }, 350);
    });
    return () => {
      unsub();
      if (timer) clearTimeout(timer);
    };
  });

  let asked = 0;
  async function loadSummaryBagan() {
    if (!eventId) return;
    const mine = ++asked;
    try {
      const [summary, days] = await Promise.all([
        invoke<SummaryBaganResult>("get_summary_bagan", { eventId }),
        invoke<BaganDaysResult>("get_bagan_days", { eventId }).catch(() => null),
      ]);
      if (mine !== asked) return;
      errorMessage = "";
      summaryData = summary;
      baganDays = days;
      const logos = summary.bagans.flatMap((b) => b.winners.flatMap((w) => w.logo ?? []));
      if (logos.length > 0) resolveMediaLogos(logos, hostAddress).then((resolved) => (logoMap = resolved));
    } catch (err) {
      if (mine === asked) errorMessage = reason(err);
    }
  }

  function retry() {
    errorMessage = "";
    loadSummaryBagan();
  }

  function getDivision(bagan: SummaryBaganItem): Division {
    const name = (bagan.nama_bagan || "").toUpperCase();
    if (name.includes("FESTIVAL")) return "festival";
    if (isBobBaganName(bagan.nama_bagan)) return "bob";
    return "prestasi";
  }

  function isKata(bagan: SummaryBaganItem): boolean {
    return bagan.tipe_tanding === "1" || (bagan.nama_bagan || "").toUpperCase().includes("KATA");
  }

  /** Days that have a bagan. One group is no choice. */
  let dayGroups = $derived.by(() => {
    if (!summaryData?.bagans || !baganDays || (baganDays.days?.length ?? 0) === 0) return [];
    return groupJuaraByDay(summaryData.bagans, baganDays).filter((g) => g.label);
  });

  // Filtered bagans (these are printed too)
  let filteredBagans = $derived.by(() => {
    if (!summaryData?.bagans) return [];
    const q = searchQuery.toLowerCase().trim();

    let sourceBagans = summaryData.bagans;
    if (filterDay !== "all" && dayGroups.length > 0) {
      const targetGroup = dayGroups.find((g) => g.key === filterDay);
      sourceBagans = targetGroup ? targetGroup.bagans : [];
    }

    return sourceBagans.filter((b) => {
      if (filterDivision !== "all" && getDivision(b) !== filterDivision) return false;
      if (filterType !== "all" && isKata(b) !== (filterType === "kata")) return false;
      if (filterStatus !== "all" && b.is_selesai !== (filterStatus === "completed")) return false;
      if (!q) return true;
      return (
        b.nama_bagan.toLowerCase().includes(q) ||
        b.kode.toLowerCase().includes(q) ||
        b.winners.some(
          (w) =>
            w.nama_atlet.toLowerCase().includes(q) ||
            w.perguruan_nama.toLowerCase().includes(q) ||
            w.utusan_nama.toLowerCase().includes(q)
        )
      );
    });
  });

  let isFiltered = $derived(!!searchQuery.trim() || filterType !== "all" || filterDivision !== "all" || filterStatus !== "all" || filterDay !== "all");

  function resetFilters() {
    searchQuery = "";
    filterType = "all";
    filterDivision = "all";
    filterStatus = "all";
    filterDay = "all";
  }

  let total = $derived(summaryData?.total_bagans ?? 0);
  let completed = $derived(summaryData?.completed_bagans ?? 0);
  let divisions = $derived.by(() => {
    const there = new Set((summaryData?.bagans ?? []).map(getDivision));
    return ([["prestasi", t("Prestasi")], ["festival", t("Festival")], ["bob", t("Best of the Best")]] as const).filter(([key]) => there.has(key));
  });
  let phase = $derived(errorMessage && !summaryData ? "failed" : !summaryData ? "loading" : total === 0 ? "empty" : filteredBagans.length === 0 ? "nothing" : "list");
  /** Another choice: the cards arrive anew. Not while typing. */
  let view = $derived([filterType, filterDivision, filterStatus, filterDay].join());
</script>

<svelte:head>
  <style>
    @page {
      size: A4 portrait;
      margin: 8mm;
    }
  </style>
</svelte:head>

<div class="h-full flex flex-col select-none bg-[#14161b] text-zinc-200 overflow-hidden font-sans print-sheet">
  <div class="no-print flex flex-col flex-1 min-h-0 gap-3 px-6 pt-5" aria-busy={phase === "loading"}>
    <div class="flex flex-wrap items-center justify-between gap-3 shrink-0">
      <Segmented
        label={t("Tampilkan bagan")}
        value={filterStatus}
        onpick={(v) => (filterStatus = v)}
        options={[
          { value: "all" as const, label: t("Semua bagan"), count: total },
          { value: "completed" as const, label: t("Sudah ada juara"), count: completed },
          { value: "uncompleted" as const, label: t("Belum selesai"), count: Math.max(0, total - completed) },
        ]}
      />
      <div class="flex items-center gap-2">
        {#if onOpenBobModal}
          <button
            type="button"
            onclick={onOpenBobModal}
            disabled={completed === 0}
            title={completed === 0 ? t("Tunggu sampai ada juara 1") : undefined}
            class="h-10 px-4 rounded-xl border border-amber-500/50 bg-amber-500/15 hover:bg-amber-500/25 text-amber-200 text-sm font-bold flex items-center gap-2 whitespace-nowrap transition-colors cursor-pointer disabled:opacity-40 disabled:cursor-not-allowed focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-amber-300"
          >
            <svg class="w-[18px] h-[18px]" fill="none" stroke="currentColor" stroke-width="2" viewBox="0 0 24 24" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M8 21h8M12 17v4M7 4h10v5a5 5 0 01-10 0V4zM17 5h3v2a3 3 0 01-3 3M7 5H4v2a3 3 0 003 3" /></svg>
            {t("Buat bagan Best of the Best")}
          </button>
        {/if}
        <button type="button" onclick={() => printWithOrientation("portrait", "8mm")} disabled={phase !== "list"} class={SECONDARY}>
          <svg class="w-[18px] h-[18px]" fill="none" stroke="currentColor" stroke-width="2" viewBox="0 0 24 24" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M17 17h2a2 2 0 002-2v-4a2 2 0 00-2-2H5a2 2 0 00-2 2v4a2 2 0 002 2h2m2 4h6a2 2 0 002-2v-4H7v4a2 2 0 002 2zm8-12V5a2 2 0 00-2-2H9a2 2 0 00-2 2v4h10z" /></svg>
          {isFiltered && phase === "list" ? t("Cetak {n} bagan ini", { n: filteredBagans.length }) : t("Cetak")}
        </button>
      </div>
    </div>

    <div class="flex flex-wrap items-center gap-2 shrink-0">
      <div class="relative flex-1 min-w-[260px]">
        <svg class="w-4 h-4 text-zinc-400 absolute left-3 top-1/2 -translate-y-1/2 pointer-events-none" fill="none" stroke="currentColor" stroke-width="2" viewBox="0 0 24 24" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M21 21l-4.35-4.35M17 11a6 6 0 11-12 0 6 6 0 0112 0z" /></svg>
        <input
          type="text"
          bind:value={searchQuery}
          onkeydown={(e) => {
            if (e.key !== "Escape" || !searchQuery) return;
            e.preventDefault();
            searchQuery = "";
          }}
          placeholder={t("Cari atlet, kontingen, atau bagan")}
          aria-label={t("Cari atlet, kontingen, atau bagan")}
          class="w-full h-11 bg-[#181a20] text-sm text-white pl-9 pr-10 rounded-xl border border-white/[0.1] focus:border-white outline-none transition-colors placeholder:text-zinc-400 select-text"
        />
        {#if searchQuery}
          <button type="button" in:pop out:popOut onclick={() => (searchQuery = "")} aria-label={t("Hapus pencarian")} class="absolute right-1.5 top-1.5 w-8 h-8 rounded-lg text-zinc-400 hover:text-white hover:bg-white/[0.08] flex items-center justify-center transition-colors cursor-pointer">
            <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M6 18L18 6M6 6l12 12" /></svg>
          </button>
        {/if}
      </div>
      <Segmented label={t("Jenis")} value={filterType} onpick={(v) => (filterType = v)} options={[{ value: "all" as const, label: t("Semua") }, { value: "kata" as const, label: t("Kata") }, { value: "kumite" as const, label: t("Kumite") }]} />
      {#if divisions.length > 1}
        <Segmented label={t("Kelompok")} value={filterDivision} onpick={(v) => (filterDivision = v)} options={[{ value: "all" as const, label: t("Semua kelompok") }, ...divisions.map(([value, label]) => ({ value, label }))]} />
      {/if}
      {#if dayGroups.length > 1}
        <Segmented label={t("Hari")} value={filterDay} onpick={(v) => (filterDay = v)} options={[{ value: "all", label: t("Semua hari") }, ...dayGroups.map((g) => ({ value: g.key, label: dayName(g.label).split(",")[0], count: g.bagans.length }))]} />
      {/if}
      {#if isFiltered && phase === "list"}
        <button type="button" in:pop out:popOut onclick={resetFilters} class="h-10 px-3 rounded-xl text-sm font-semibold text-zinc-300 hover:text-white hover:bg-white/[0.06] transition-colors cursor-pointer whitespace-nowrap">{t("Tampilkan semua")}</button>
      {/if}
    </div>

    <div class="relative flex-1 min-h-0 -mx-6 flex flex-col">
      {#if phase === "failed"}
        <PageNote failed title={t("Daftar juara belum bisa dibuka")} text={errorMessage}>
          <button type="button" onclick={retry} class={PRIMARY}>{t("Coba lagi")}</button>
        </PageNote>
      {:else if phase === "empty"}
        <PageNote title={t("Belum ada bagan")} icon="M8 21h8M12 17v4M7 4h10v5a5 5 0 01-10 0V4zM17 5h3v2a3 3 0 01-3 3M7 5H4v2a3 3 0 003 3">
          {#if onOpenCategories}<button type="button" onclick={onOpenCategories} class={PRIMARY}>{t("Buka Nomor tanding")}</button>{/if}
        </PageNote>
      {:else if phase === "nothing"}
        <PageNote title={searchQuery.trim() ? t("\"{query}\" tidak ditemukan", { query: searchQuery.trim() }) : t("Tidak ada bagan di pilihan ini")} icon="M21 21l-4.35-4.35M17 11a6 6 0 11-12 0 6 6 0 0112 0z">
          <button type="button" onclick={resetFilters} class={PRIMARY}>{t("Tampilkan semua")}</button>
        </PageNote>
      {:else if phase === "list"}
        <div class="flex-1 min-h-0 overflow-y-auto px-6 pb-6 scrollbar-thin">
          {#each groupJuaraByDay(filteredBagans, baganDays) as group (group.key)}
            {#if group.label && dayGroups.length > 1}
              <h2 class="sticky top-0 z-10 bg-[#14161b] pt-2 pb-2.5 text-lg font-black text-white tracking-tight flex items-baseline gap-3">
                {dayName(group.label)}
                <span class="text-sm font-normal tracking-normal text-zinc-400 tabular-nums">{t("{n} bagan", { n: group.bagans.length })}</span>
              </h2>
            {/if}
            <div use:dealChildren={view} class="grid grid-cols-1 lg:grid-cols-2 2xl:grid-cols-3 gap-3 items-start pb-3">
              {#each group.bagans as bagan (bagan.id)}
                {@const div = getDivision(bagan)}
                <article class="bg-[#181a20] border border-white/[0.08] rounded-2xl p-3">
                  <button
                    type="button"
                    onclick={() => onOpenBagan(bagan.id, bagan.nama_bagan)}
                    title={t("Buka bagan")}
                    class="group/head w-full min-h-9 px-1.5 rounded-lg flex items-center gap-2.5 text-left cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/50"
                  >
                    <span class="text-sm font-semibold text-zinc-400 tabular-nums shrink-0">{bagan.kode}</span>
                    <span class="flex-1 min-w-0 text-sm font-bold text-white leading-snug break-words">{bagan.nama_bagan}</span>
                    {#if bagan.winners.length === 0}<span class="text-[13px] text-zinc-400 shrink-0">{t("Belum ada juara")}</span>{/if}
                    {#if div === "bob"}<span class="px-2 py-0.5 rounded-md bg-purple-500/20 text-purple-200 text-xs font-bold shrink-0">{t("Best of the Best")}</span>{/if}
                    <svg class="w-4 h-4 text-zinc-400 group-hover/head:text-white group-hover/head:translate-x-0.5 transition shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M9 5l7 7-7 7" /></svg>
                  </button>

                  <ol class="space-y-1 {bagan.winners.length > 0 ? 'mt-2' : ''}">
                    {#each bagan.winners as winner (winner.juara + "_" + winner.athlete_id)}
                      {@const first = winner.juara === "1"}
                      <li in:pop class="flex items-center gap-3 rounded-xl px-2.5 {first ? 'py-2.5 bg-gradient-to-r from-amber-400/20 to-amber-400/[0.03]' : 'py-1.5'}">
                        <Medal place={winner.juara} big={first} plain={winner.is_uncounted} />
                        {#if winner.logo && logoMap[winner.logo]}<img src={logoMap[winner.logo]} alt="" class="w-7 h-7 object-contain shrink-0" />{/if}
                        <span class="flex-1 min-w-0 select-text">
                          <span class="block break-words leading-snug text-white {first ? 'text-base font-black' : 'text-sm font-semibold'}">{winner.nama_atlet}</span>
                          {#if winner.members?.length}<span class="block text-[13px] text-zinc-300 leading-snug">{winner.members.join(", ")}</span>{/if}
                          {#if winner.is_uncounted}<span class="block text-[13px] text-amber-300">{t("Tanpa lawan")}</span>{/if}
                        </span>
                        <span class="max-w-[42%] shrink-0 text-right text-[13px] leading-snug select-text">
                          <span class="block text-zinc-200 break-words">{winner.perguruan_nama || winner.utusan_nama || "–"}</span>
                          {#if winner.perguruan_nama && winner.utusan_nama && winner.perguruan_nama !== winner.utusan_nama}<span class="block text-zinc-400 break-words">{winner.utusan_nama}</span>{/if}
                        </span>
                      </li>
                    {/each}
                  </ol>
                </article>
              {/each}
            </div>
          {/each}
        </div>
      {/if}
      {#if phase === "loading"}
        <div out:bonesOut class="bones absolute inset-0 z-10 bg-[#14161b] px-6" role="status">
          <span class="sr-only">{t("Membuka daftar juara")}</span>
          <div class="grid grid-cols-1 lg:grid-cols-2 2xl:grid-cols-3 gap-3" aria-hidden="true">
            {#each { length: 9 } as _, i (i)}
              <div class="bg-[#181a20] border border-white/[0.08] rounded-2xl p-3">
                <div class="h-9 flex items-center px-1.5"><div class="bone h-3.5" style:width="{[72, 58, 66][i % 3]}%"></div></div>
                {#each { length: 4 } as _, r (r)}
                  <div class="flex items-center gap-3 px-2.5 {r === 0 ? 'mt-2 py-2.5' : 'py-2'}">
                    <div class="bone !rounded-full {r === 0 ? 'w-9 h-9' : 'w-7 h-7'}"></div>
                    <div class="bone h-3.5" style:width="{[46, 34, 40, 30][(i + r) % 4]}%"></div>
                    <div class="bone h-3 ml-auto w-24"></div>
                  </div>
                {/each}
              </div>
            {/each}
          </div>
        </div>
      {/if}
    </div>
  </div>

  <!-- ================= PRINT VIEW: MENGAMBIL DARI KOMPONEN BERSAMA DAFTAR JUARA ================= -->
  <section class="print-only hidden booklet-page-portrait bg-white text-slate-900 p-8 print:p-0 rounded-md shadow-none border-none">
    <DaftarJuaraPrintSheet
      bagans={filteredBagans}
      eventName={summaryData?.event_name || eventName}
      pageLabel={t("Daftar juara semua nomor tanding")}
      {logoMap}
      {baganDays}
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
    .no-print {
      display: none !important;
    }
    .print-only {
      display: block !important;
    }
    .booklet-page-portrait {
      width: 100% !important;
      min-height: 270mm !important;
      padding: 0 !important;
      box-sizing: border-box !important;
    }
  }
</style>
