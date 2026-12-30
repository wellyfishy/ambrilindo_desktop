<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import { dayName } from "$lib/timetable_helpers";
  import type { BaganDaysResult, SummaryBaganItem, SummaryBaganWinner } from "$lib/types";
  import { groupJuaraByDay, type JuaraDayGroup } from "$lib/juaraDays";
  import { FORKI_LOGO_DATA_URL, AMBRILINDO_LOGO_DATA_URL } from "$lib/assets_base64";
  import type { SignatureInfo } from "$lib/cover_settings";
  import type { Snippet } from "svelte";
  import { piece } from "$lib/print_design/fields";
  import type { BlockStyle } from "$lib/print_design/types";
  import SheetPages from "./SheetPages.svelte";
  import SignatureBlock from "./SignatureBlock.svelte";

  interface Props {
    bagans: SummaryBaganItem[];
    eventName?: string;
    pageLabel?: string;
    customLogoForki?: string;
    customLogoAmbrilindo?: string;
    showBadge?: boolean;
    logoMap?: Record<string, string>;
    /** Jadwal days: when given, the list is split per day under a "DAY n" header */
    baganDays?: BaganDaysResult | null;
    /** Signature after the last category (results booklet) */
    signature?: SignatureInfo | null;
    /** Real A4 sheets, each in this paper. Without it the browser divides the list while printing. */
    frame?: Snippet<[Snippet, number, number]>;
    /** The sheets have a design of their own: only the list, for a box of this size. */
    box?: { w: number; h: number; scale: number } | null;
    look?: BlockStyle | null;
    /** How many sheets it takes. */
    oncount?: (n: number) => void;
  }

  let {
    bagans = [],
    eventName = "",
    pageLabel: givenPageLabel,
    customLogoForki = FORKI_LOGO_DATA_URL,
    customLogoAmbrilindo = AMBRILINDO_LOGO_DATA_URL,
    showBadge = true,
    logoMap = {},
    baganDays = null,
    signature = null,
    frame,
    box = null,
    look = null,
    oncount,
  }: Props = $props();
  let pageLabel = $derived(givenPageLabel ?? t("Daftar juara semua nomor tanding"));

  const hidden = (part: string) => !!look?.hide?.includes(part);
  let cols = $derived(look?.cols ?? 2);

  function getWinnerAffiliation(w?: SummaryBaganWinner): string {
    if (!w) return "-";
    const perguruan = w.perguruan_nama?.trim();
    const kontingen = w.utusan_nama?.trim();
    if (perguruan && kontingen && perguruan !== kontingen) {
      return `${perguruan} • ${kontingen}`;
    }
    return perguruan || kontingen || "-";
  }

  /** A team (beregu) category: one of its winners has a member list. */
  function isTeamCategory(cat: SummaryBaganItem): boolean {
    return cat.winners.some((w) => (w.members?.length ?? 0) > 0);
  }

  /** Member grid columns: 3 for short names, 2 when a name is long. */
  function memberCols(names: string[]): string {
    return names.some((n) => n.length > 24) ? "grid-cols-2" : "grid-cols-3";
  }

  type Part = { key: string; gap: number; keepNext?: boolean } & (
    | { kind: "day"; group: JuaraDayGroup }
    | { kind: "team"; cat: SummaryBaganItem }
    | { kind: "row"; cats: SummaryBaganItem[] }
    | { kind: "none" | "signature" }
  );

  // Per Jadwal day; within a day team (beregu) categories first, one full-width card each,
  // then individual ones, two per row. A part is never divided over two sheets.
  let parts = $derived.by(() => {
    const out: Part[] = [];
    const add = (p: Part) => out.push(out.length === 0 ? { ...p, gap: 0 } : p);
    if (bagans.length === 0) add({ kind: "none", key: "none", gap: 0 });
    else
      for (const group of groupJuaraByDay(bagans, baganDays)) {
        if (group.label) add({ kind: "day", key: `day-${group.key}`, gap: 16, keepNext: true, group });
        for (const cat of group.bagans.filter(isTeamCategory)) add({ kind: "team", key: `team-${cat.id}`, gap: 8, cat });
        const individuals = group.bagans.filter((b) => !isTeamCategory(b));
        for (let i = 0; i < individuals.length; i += cols) add({ kind: "row", key: `row-${individuals[i].id}`, gap: 8, cats: individuals.slice(i, i + cols) });
      }
    if (signature) add({ kind: "signature", key: "signature", gap: 0 });
    return out;
  });

  const PODIUM: { key: string; label: string; badge: string }[] = [
    { key: "1", label: "1", badge: "bg-amber-400 text-slate-950" },
    { key: "2", label: "2", badge: "bg-slate-300 text-slate-950" },
    { key: "3a", label: "3A", badge: "bg-amber-700 text-white" },
    { key: "3b", label: "3B", badge: "bg-amber-700 text-white" },
  ];

  function getCategoryNameClass(name: string): string {
    const len = (name || "").trim().length;
    if (len > 60) {
      return "text-[8.5px] leading-tight";
    } else if (len > 36) {
      return "text-[10px] leading-tight";
    } else {
      return "text-xs leading-snug";
    }
  }
</script>

<!-- Team (beregu) card: one band per podium place - medal, team and kontingen on the left,
     the members in a grid on the right. A name too long for its cell ends in "…". -->
{#snippet teamCard(cat: SummaryBaganItem)}
  <div class="border border-slate-300 rounded p-2 bg-white break-inside-avoid" class:blk-soft={look?.soft} style="break-inside: avoid; page-break-inside: avoid;">
    <div class="border-b border-slate-300 pb-1 mb-1 flex items-start gap-2">
      <span class="text-[10px] font-mono font-black px-1.5 py-0.5 rounded blk-head shrink-0 mt-0.5">{cat.kode}</span>
      <span class="font-black blk-ink uppercase flex-1 break-words whitespace-normal {getCategoryNameClass(cat.nama_bagan)}">{cat.nama_bagan}</span>
    </div>
    <div class="divide-y divide-slate-200">
      {#each PODIUM as place}
        {@const w = cat.winners.find((x) => x.juara === place.key)}
        <div class="flex items-start gap-2 py-1">
          <span class="w-5 h-4 rounded-full {place.badge} font-black text-[8.5px] flex items-center justify-center shrink-0 mt-px">{place.label}</span>
          <div class="w-[42%] min-w-0 shrink-0 flex items-start gap-1.5">
            {#if w?.logo && logoMap[w.logo] && !hidden("logo")}
              <img src={logoMap[w.logo]} alt="" class="object-contain shrink-0 mt-px" style="width: 14px; height: 14px; max-width: 14px; max-height: 14px;" width="14" height="14"
                onerror={(e) => { (e.currentTarget as HTMLElement).style.display = 'none'; }} />
            {/if}
            <div class="min-w-0">
              <div class="text-[10.5px] font-black leading-tight {w ? 'blk-ink' : 'text-slate-400'} truncate">{w?.nama_atlet || "-"}</div>
              {#if w}
                <div class="text-[9px] font-semibold text-slate-600 leading-tight truncate">{getWinnerAffiliation(w)}</div>
              {/if}
            </div>
          </div>
          {#if w?.members?.length}
            <div class="flex-1 min-w-0 grid {memberCols(w.members)} gap-x-3 gap-y-px text-[9.5px] leading-tight text-black">
              {#each w.members as m, i}
                <span class="truncate" title={m}><span class="text-slate-500 font-mono">{i + 1}.</span> {m}</span>
              {/each}
            </div>
          {/if}
        </div>
      {/each}
    </div>
  </div>
{/snippet}

{#snippet categoryCard(cat: SummaryBaganItem)}
  <div class="border border-slate-300 rounded p-2 bg-slate-50/60 print:bg-white break-inside-avoid" class:blk-soft={look?.soft} style="break-inside: avoid; page-break-inside: avoid;">
    <!-- Header Kategori -->
    <div class="border-b border-slate-300 pb-1 mb-1.5 flex items-start gap-2 min-h-[22px]">
      <span class="text-[10px] font-mono font-black px-1.5 py-0.5 rounded blk-head shrink-0 mt-0.5">
        {cat.kode}
      </span>
      <span class="font-black blk-ink uppercase flex-1 break-words whitespace-normal {getCategoryNameClass(cat.nama_bagan)}">
        {cat.nama_bagan}
      </span>
    </div>

    <!-- 4 Podium Rows -->
    <div class="space-y-1 text-[10.5px]">
      {#each PODIUM as place (place.key)}
        {@const w = cat.winners.find((x) => x.juara === place.key)}
        <div class="flex items-center space-x-1">
          <span class="w-4 h-4 rounded-full {place.badge} font-black {place.label.length > 1 ? 'text-[8px]' : 'text-[9px]'} flex items-center justify-center shrink-0">{place.label}</span>
          {#if w?.logo && logoMap[w.logo] && !hidden("logo")}
            <img
              src={logoMap[w.logo]}
              alt=""
              class="object-contain shrink-0 rounded-xs" style="width: 14px; height: 14px; max-width: 14px; max-height: 14px;" width="14" height="14"
              onerror={(e) => { (e.currentTarget as HTMLElement).style.display = 'none'; }}
            />
          {/if}
          <span class="font-bold {w?.nama_atlet ? 'blk-ink' : 'text-slate-400'} truncate flex-1">{w?.nama_atlet || "-"}</span>
          <span class="text-[10px] font-bold {w?.nama_atlet ? 'blk-ink' : 'text-slate-400'} truncate max-w-[155px] text-right" class:hidden={hidden("asal")} title={getWinnerAffiliation(w)}>{getWinnerAffiliation(w)}</span>
        </div>
      {/each}
    </div>
  </div>
{/snippet}

{#snippet head()}
  <div class="border-b-2 border-slate-900 pb-2 mb-2.5 flex items-center justify-between gap-4" {...piece("garis-atas", t("Garis atas"))} data-line="bottom">
    <div class="flex items-center space-x-3.5 min-w-0">
      <!-- Top-Left Official Logo Cluster: FORKI & Ambrilindo -->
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
          {t("DAFTAR JUARA SETIAP NOMOR TANDING")}
        </h3>
        {#if eventName}
          <p class="text-[11px] text-slate-700 font-bold uppercase tracking-wide truncate mt-0.5" {...piece("event", t("Nama event"), "{nama_event}")}>
            {eventName}
          </p>
        {/if}
      </div>
    </div>

    <!-- Right Header Badge -->
    {#if showBadge}
      <div class="shrink-0 flex items-center">
        <span class="px-2.5 py-1 rounded text-[10px] font-black uppercase bg-blue-600 text-white tracking-wider shadow-xs" {...piece("label", t("Label"))}>
          {t("PODIUM KATEGORI")}
        </span>
      </div>
    {/if}
  </div>
{/snippet}

{#snippet foot(at = 0, count = 1)}
  <div {...piece("garis-bawah", t("Garis bawah"))} data-line="top" class="mt-2 pt-1.5 border-t border-slate-200 flex items-center justify-between text-[9px] text-slate-500 font-mono">
    <span {...piece("kaki", t("Tulisan bawah"))}>{t("Official Match Result Book • Ambrilindo Tournament Engine")}</span>
    <span {...piece("nomor", t("Nomor lembar"), `${pageLabel}{urutan_lembar}`)}>{pageLabel}{count > 1 ? ` (${at + 1}/${count})` : ""}</span>
  </div>
{/snippet}

{#snippet dayHeader(group: { label: string; bagans: SummaryBaganItem[] })}
  <!-- Day header: kept with the first card below it -->
  <div class="flex items-center gap-2" style="break-after: avoid; page-break-after: avoid;">
    <span class="px-2 py-0.5 rounded blk-head text-[11px] font-black uppercase tracking-wider shrink-0">{dayName(group.label).split(",")[0]}</span>
    {#if group.label.includes(",")}
      <span class="text-[11px] font-bold text-slate-700 uppercase tracking-wide">{dayName(group.label).split(",").slice(1).join(",").trim()}</span>
    {/if}
    <span class="flex-1 border-t-2 blk-line"></span>
    <span class="text-[10px] font-mono font-bold text-slate-500 shrink-0">{t("{n} nomor tanding", { n: group.bagans.length })}</span>
  </div>
{/snippet}

{#snippet part(p: Part)}
  <div data-part={p.key} class="flow-root" style:margin-top={p.gap ? `${p.gap}px` : undefined} style:break-after={p.keepNext ? "avoid" : undefined}>
    {#if p.kind === "day"}{@render dayHeader(p.group)}
    {:else if p.kind === "team"}{@render teamCard(p.cat)}
    {:else if p.kind === "row"}
      <div class="grid gap-2 break-inside-avoid" style="grid-template-columns: repeat({cols}, minmax(0, 1fr));">
        {#each p.cats as cat (cat.id)}{@render categoryCard(cat)}{/each}
      </div>
    {:else if p.kind === "none"}
      <div class="p-8 text-center text-slate-400 italic">{t("Belum ada nomor tanding yang selesai")}</div>
    {:else if signature}<SignatureBlock {signature} />{/if}
  </div>
{/snippet}

{#if frame}
  <SheetPages {parts} {head} {foot} {frame} {box} {oncount}>
    {#snippet body(sheet)}{#each sheet as p (p.key)}{@render part(p)}{/each}{/snippet}
  </SheetPages>
{:else}
  <!-- Print only: head and foot of the table come back on every page -->
  <div class="daftar-juara-sheet font-sans text-slate-900 bg-white">
    <table class="w-full table-fixed border-collapse border-none">
      <thead class="print-table-header"><tr><th class="p-0 border-none font-normal text-left">{@render head()}</th></tr></thead>
      <tbody>
        <tr>
          <td class="p-0 border-none">{#each parts as p (p.key)}{@render part(p)}{/each}</td>
        </tr>
      </tbody>
      <tfoot class="print-table-footer"><tr><td class="p-0 border-none">{@render foot()}</td></tr></tfoot>
    </table>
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
    .break-inside-avoid {
      break-inside: avoid !important;
      page-break-inside: avoid !important;
    }
  }
</style>
