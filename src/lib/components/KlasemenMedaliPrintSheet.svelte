<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import type { StandingItem } from "$lib/types";
  import { FORKI_LOGO_DATA_URL, AMBRILINDO_LOGO_DATA_URL } from "$lib/assets_base64";
  import type { SignatureInfo } from "$lib/cover_settings";
  import type { Snippet } from "svelte";
  import { piece } from "$lib/print_design/fields";
  import type { BlockStyle } from "$lib/print_design/types";
  import SheetPages from "./SheetPages.svelte";
  import SignatureBlock from "./SignatureBlock.svelte";

  interface Props {
    standingsKontingen: StandingItem[];
    standingsPerguruan: StandingItem[];
    totalGold?: number;
    totalSilver?: number;
    totalBronze?: number;
    grandTotal?: number;
    eventName?: string;
    subTitle?: string;
    pageLabel?: string;
    pageLabelKontingen?: string;
    pageLabelPerguruan?: string;
    customLogoForki?: string;
    customLogoAmbrilindo?: string;
    showBadge?: boolean;
    logoMap?: Record<string, string>;
    /** Signature under each recap table (results booklet) */
    signature?: SignatureInfo | null;
    /** Real A4 sheets, each in this paper. Without it the browser divides the lists while printing. */
    paper?: Snippet<[Snippet, number, number, "kontingen" | "perguruan"]>;
    /** Only this list. */
    only?: "kontingen" | "perguruan" | null;
    /** The sheets have a design of their own: only the list, for a box of this size. */
    box?: { w: number; h: number; scale: number } | null;
    look?: BlockStyle | null;
    /** How many sheets it takes. */
    oncount?: (n: number) => void;
  }

  let {
    standingsKontingen = [],
    standingsPerguruan = [],
    totalGold,
    totalSilver,
    totalBronze,
    grandTotal,
    eventName = "",
    subTitle: givenSubTitle,
    pageLabel: givenPageLabel,
    pageLabelKontingen,
    pageLabelPerguruan,
    customLogoForki = FORKI_LOGO_DATA_URL,
    customLogoAmbrilindo = AMBRILINDO_LOGO_DATA_URL,
    showBadge = true,
    logoMap = {},
    signature = null,
    paper,
    only = null,
    box = null,
    look = null,
    oncount,
  }: Props = $props();
  let subTitle = $derived(givenSubTitle ?? t("Rekapitulasi Resmi"));
  let pageLabel = $derived(givenPageLabel ?? t("Rekapitulasi Medali"));

  const hidden = (part: string) => !!look?.hide?.includes(part);
  /** Words of the table that can be changed. */
  const word = (key: string, standard: string) => look?.words?.[key] || standard;

  type Row = { kind: "row"; key: string; item: StandingItem };
  type Part = { key: string; gap?: number; keepNext?: boolean } & (Row | { kind: "title" | "total" | "none" | "signature" });

  const sum = (items: StandingItem[], key: "gold" | "silver" | "bronze") => items.reduce((n, i) => n + (i[key] || 0), 0);

  let lists = $derived.by(() => {
    const kontingen = { gold: totalGold ?? sum(standingsKontingen, "gold"), silver: totalSilver ?? sum(standingsKontingen, "silver"), bronze: totalBronze ?? sum(standingsKontingen, "bronze") };
    const perguruan = { gold: sum(standingsPerguruan, "gold"), silver: sum(standingsPerguruan, "silver"), bronze: sum(standingsPerguruan, "bronze") };
    return [
      {
        key: "kontingen" as const,
        items: standingsKontingen,
        title: t("REKAPITULASI MEDALI KONTINGEN"),
        badge: t("KLASEMEN KONTINGEN"),
        color: "#155dfc",
        heading: t("Klasemen Medali Kontingen"),
        column: t("Nama Kontingen"),
        empty: t("Belum ada medali"),
        totals: { ...kontingen, total: grandTotal ?? kontingen.gold + kontingen.silver + kontingen.bronze },
        label: pageLabelKontingen || pageLabel || t("Klasemen Kontingen"),
      },
      {
        key: "perguruan" as const,
        items: standingsPerguruan,
        title: t("REKAPITULASI MEDALI PERGURUAN"),
        badge: t("KLASEMEN PERGURUAN"),
        color: "#009966",
        heading: t("Klasemen Medali Perguruan"),
        column: t("Nama Perguruan"),
        empty: t("Belum ada medali"),
        totals: { ...perguruan, total: perguruan.gold + perguruan.silver + perguruan.bronze },
        label: pageLabelPerguruan || pageLabel || t("Klasemen Perguruan"),
      },
    ].filter((list) => !only || list.key === only);
  });
  type List = (typeof lists)[number];

  /** The total stays with the last row, the title of the table with the first one. */
  function partsOf(list: List): Part[] {
    const rows: Part[] = list.items.map((item, i) => ({ kind: "row", key: `row-${i}`, item, keepNext: i === list.items.length - 1 }));
    if (rows.length === 0) rows.push({ kind: "none", key: "none", keepNext: true });
    return [{ kind: "title", key: "title", keepNext: true }, ...rows, { kind: "total", key: "total" }, ...(signature ? [{ kind: "signature" as const, key: "signature" }] : [])];
  }
  let parts = $derived(lists.map(partsOf));
</script>

{#snippet headOf(list: List)}
  <div class="border-b-2 border-slate-900 pb-3 mb-4 flex items-center justify-between gap-4" {...piece("garis-atas", t("Garis atas"))} data-line="bottom">
    <div class="flex items-center space-x-2.5 shrink-0 bg-white p-0.5 rounded">
      <img
        src={customLogoForki}
        {...piece("forki", t("Logo FORKI"))}
        data-src="img:forki"
        alt={t("Logo FORKI")}
        class="h-10 w-auto max-w-[40px] max-h-10 object-contain shrink-0" style="max-height: 40px; max-width: 40px; width: auto; height: auto;"
      />
      <div class="h-8 w-[1px] bg-slate-300 shrink-0" {...piece("garis-logo", t("Garis kecil"))} data-shape></div>
      <img
        src={customLogoAmbrilindo}
        {...piece("ambrilindo", t("Logo Ambrilindo"))}
        data-src="img:ambrilindo"
        alt={t("Logo Ambrilindo")}
        class="h-7 w-auto max-w-[110px] max-h-7 object-contain shrink-0" style="max-height: 28px; max-width: 110px; width: auto; height: auto;"
      />
    </div>

    <!-- Title & Subtitle -->
    <div class="min-w-0">
      <h3 class="text-sm font-black text-slate-950 uppercase tracking-tight leading-snug" {...piece("judul", t("Judul"))}>
        {list.title}
      </h3>
      {#if eventName}
        <p class="text-[11px] text-slate-700 font-bold uppercase tracking-wide truncate mt-0.5" {...piece("event", t("Nama event"), "{event_lengkap}")}>
          {eventName} {#if subTitle}• {subTitle}{/if}
        </p>
      {/if}
    </div>

    <!-- Right Header Badge -->
    {#if showBadge}
      <div class="shrink-0 flex items-center">
        <span class="px-2.5 py-1 rounded text-[10px] font-black uppercase text-white tracking-wider shadow-xs" style="background-color: {list.color};" {...piece("label", t("Label"))}>
          {list.badge}
        </span>
      </div>
    {/if}
  </div>
{/snippet}

{#snippet footOf(list: List, at = 0, count = 1)}
  <div {...piece("garis-bawah", t("Garis bawah"))} data-line="top" class="mt-6 pt-2 border-t border-slate-200 flex items-center justify-between text-[9px] text-slate-500 font-mono">
    <span {...piece("kaki", t("Tulisan bawah"))}>{t("Official Match Result Book • Ambrilindo Tournament Engine")}</span>
    <span {...piece("nomor", t("Nomor lembar"), `${list.label}{urutan_lembar}`)}>{list.label}{count > 1 ? ` (${at + 1}/${count})` : ""}</span>
  </div>
{/snippet}

{#snippet standing(k: StandingItem, key: string)}
  <tr data-part={key} class="{k.rank === 1 ? 'bg-amber-50/70 font-bold' : k.rank <= 3 ? 'bg-slate-50/70' : ''}" class:blk-soft={look?.soft && k.rank % 2 === 0}>
    <td class="px-2.5 py-1 text-center font-mono font-bold border-r border-slate-200">
      {#if k.rank === 1}
        <span class="inline-block px-1.5 py-px rounded bg-amber-500 text-slate-950 font-black text-[10px]">1</span>
      {:else if k.rank === 2}
        <span class="inline-block px-1.5 py-px rounded bg-slate-300 text-slate-950 font-black text-[10px]">2</span>
      {:else if k.rank === 3}
        <span class="inline-block px-1.5 py-px rounded bg-amber-700 text-white font-black text-[10px]">3</span>
      {:else}
        <span class="font-bold text-slate-700">{k.rank}</span>
      {/if}
    </td>
    <td class="px-3 py-1 text-slate-900 border-r border-slate-200 font-bold truncate max-w-xs" class:blk-ink={look?.ink}>
      <div class="flex items-center space-x-2">
        {#if k.logo && logoMap[k.logo] && !hidden("logo")}
          <img
            src={logoMap[k.logo]}
            alt=""
            class="w-4 h-4 max-w-4 max-h-4 object-contain shrink-0 rounded-xs" style="width: 16px; height: 16px; max-width: 16px; max-height: 16px; object-fit: contain;" width="16" height="16"
            onerror={(e) => { (e.currentTarget as HTMLElement).style.display = 'none'; }}
          />
        {/if}
        <span class="truncate">{k.nama}</span>
      </div>
    </td>
    <td class="px-2.5 py-1 text-center font-mono font-black text-amber-700 border-r border-slate-200">{k.gold}</td>
    <td class="px-2.5 py-1 text-center font-mono font-bold text-slate-600 border-r border-slate-200">{k.silver}</td>
    <td class="px-2.5 py-1 text-center font-mono font-bold text-amber-800 border-r border-slate-200">{k.bronze}</td>
    <td class="px-2.5 py-1 text-center font-mono font-black text-slate-950">{k.total}</td>
  </tr>
{/snippet}

<!-- The part of the list that is on one sheet -->
{#snippet table(list: List, here: Part[])}
  {@const rows = here.filter((p) => p.kind === "row")}
  {#if here.some((p) => p.kind === "title")}
    <div data-part="title" class="flow-root">
      <div class="flex items-center space-x-2 mb-2">
        <span class="w-2.5 h-2.5 rounded-full" style="background-color: var(--blk-head, {list.color});"></span>
        <h4 class="text-xs font-black uppercase tracking-wider text-slate-900">
          {word("judul", list.heading)}
        </h4>
      </div>

    </div>
  {/if}
  {#if here.some((p) => p.kind !== "signature")}
    <table class="w-full text-xs text-left border border-slate-300 {paper ? 'shrink-0' : signature ? '' : 'mb-4'}">
      <thead data-part="chrome" class="blk-head text-[10px] uppercase font-black">
        <tr>
          <th class="px-2.5 py-1.5 text-center w-12 border-r border-slate-700">{word("rank", t("Rank"))}</th>
          <th class="px-3 py-1.5 border-r border-slate-700">{word("nama", list.column)}</th>
          <th class="px-2.5 py-1.5 text-center w-16 bg-amber-500 text-slate-950 border-r border-amber-600">{word("emas", t("Emas"))}</th>
          <th class="px-2.5 py-1.5 text-center w-16 bg-slate-200 text-slate-900 border-r border-slate-300">{word("perak", t("Perak"))}</th>
          <th class="px-2.5 py-1.5 text-center w-16 bg-amber-700 text-white border-r border-amber-800">{word("perunggu", t("Perunggu"))}</th>
          <th class="px-2.5 py-1.5 text-center w-16 bg-slate-800 text-white">{word("total", t("Total"))}</th>
        </tr>
      </thead>
      <tbody class="divide-y divide-slate-200">
        {#each rows as p (p.key)}{@render standing(p.item, p.key)}{/each}
        {#if here.some((p) => p.kind === "none")}
          <tr data-part="none">
            <td colspan="6" class="px-3 py-4 text-center text-slate-400 italic">{list.empty}</td>
          </tr>
        {/if}
      </tbody>
      {#if here.some((p) => p.kind === "total")}
        <tfoot data-part="total" class="blk-head font-black text-xs border-t-2 border-slate-900">
          <tr>
            <td colspan="2" class="px-3 py-1.5 text-right uppercase tracking-wider">{word("jumlah", t("Total Keseluruhan"))}</td>
            <td class="px-2.5 py-1.5 text-center text-amber-400 font-mono">{list.totals.gold}</td>
            <td class="px-2.5 py-1.5 text-center text-slate-200 font-mono">{list.totals.silver}</td>
            <td class="px-2.5 py-1.5 text-center text-amber-500 font-mono">{list.totals.bronze}</td>
            <td class="px-2.5 py-1.5 text-center text-white font-mono">{list.totals.total}</td>
          </tr>
        </tfoot>
      {/if}
    </table>
  {/if}
  {#if signature && here.some((p) => p.kind === "signature")}
    <div data-part="signature" class="flow-root"><SignatureBlock {signature} /></div>
  {/if}
{/snippet}

{#if paper}
  {#each lists as list, l (list.key)}
    <SheetPages parts={parts[l]} {box} {oncount}>
      {#snippet head()}{@render headOf(list)}{/snippet}
      {#snippet foot(at: number, count: number)}{#if !signature}<div class="h-4"></div>{/if}{@render footOf(list, at, count)}{/snippet}
      {#snippet body(here)}{@render table(list, here)}{/snippet}
      {#snippet frame(content, i, count)}{@render paper(content, i, count, list.key)}{/snippet}
    </SheetPages>
  {/each}
{:else}
  <!-- Print only: head and foot of the outer table come back on every page -->
  <div class="klasemen-medali-sheet font-sans text-slate-900 bg-white">
    {#each lists as list, l (list.key)}
      <div class="print-page-sheet {l === 0 ? 'break-after-page' : ''}">
        <table class="w-full table-fixed border-collapse border-none">
          <thead class="print-table-header"><tr><th class="p-0 border-none font-normal text-left">{@render headOf(list)}</th></tr></thead>
          <tbody><tr><td class="p-0 border-none">{@render table(list, parts[l])}</td></tr></tbody>
          <tfoot class="print-table-footer"><tr><td class="p-0 border-none">{@render footOf(list)}</td></tr></tfoot>
        </table>
      </div>
    {/each}
  </div>
{/if}

<style>
  @media print {
    @page {
      size: A4 portrait;
      margin: 8mm;
    }
    .print-table-header {
      display: table-header-group !important;
    }
    .print-table-footer {
      display: table-footer-group !important;
    }
    .break-after-page {
      break-after: page !important;
      page-break-after: always !important;
    }
  }
</style>
