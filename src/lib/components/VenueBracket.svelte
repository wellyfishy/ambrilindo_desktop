<!--
  The bracket on an arena tablet or phone (LO, tatami manager). A narrow screen starts with the
  bouts as a list, because the tree is unreadable there; "Bagan" shows the tree to pan around in.
  Round robin has no tree, so it is always the list.
-->
<script lang="ts" module>
  import type { BaganItem, DetailBaganItem } from "$lib/types";
  import { deriveBracketMeta, elimRoundsOf, getRoundTitle } from "$lib/bracket_layout";

  type Bagan = Pick<BaganItem, "nama_bagan" | "pool"> & { round_robin?: boolean | null };

  /** "Perempat final": the round of a bout, named as in the tree of its bracket. */
  export function roundName(m: DetailBaganItem | null, bagan: Bagan | null, matches: DetailBaganItem[]): string {
    const round = Number(m?.round) || 1;
    if (!bagan || bagan.round_robin || round > 4) return t("Babak {r}", { r: round });
    const title = getRoundTitle(deriveBracketMeta(bagan.nama_bagan || "", bagan.pool), round, elimRoundsOf(matches).length);
    return title.charAt(0) + title.slice(1).toLowerCase();
  }
</script>

<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import BracketTree from "./BracketTree.svelte";
  import { forfeitLabel } from "$lib/kumiteRules";
  import { computePodium, TREE_COL_GAP, TREE_COL_WIDTH, TREE_HEIGHT, treeWidthFor } from "$lib/bracket_layout";

  interface Props {
    bagan: Bagan | null;
    matches: DetailBaganItem[];
    /** the bout open on the control panel */
    liveId?: number | null;
    /** shown while there is no bagan */
    emptyText: string;
    showKata?: boolean;
    hideScores?: boolean;
    clickHint: string;
    /** state of a bout: short for the tree, `long` for the list */
    badge?: (m: DetailBaganItem) => { text: string; long?: string; cls: string } | null;
    onOpen: (m: DetailBaganItem) => void;
  }
  let { bagan, matches, liveId = null, emptyText, showKata = false, hideScores = false, clickHint, badge, onOpen }: Props = $props();

  const NARROW = 640;
  let width = $state(800);
  let treeOnPhone = $state(false);

  let meta = $derived(bagan ? deriveBracketMeta(bagan.nama_bagan || "", bagan.pool) : null);
  let isElimination = $derived(!!bagan && !bagan.round_robin && matches.some((m) => Number(m.round) >= 1 && Number(m.round) <= 4));
  let narrow = $derived(width < NARROW);
  let asList = $derived(!isElimination || (narrow && !treeOnPhone));

  let filled = $derived(matches.filter((m) => m.atlet1_id || m.atlet2_id));
  let skipRounds = $derived(filled.length === 0 ? 0 : Math.max(0, Math.min(2, Math.min(...filled.map((m) => Number(m.round) || 1)) - 1)));

  // Fill the width, scroll down if taller; on a phone big enough to read, panned both ways
  let fit = $derived.by(() => {
    const columns = 4 - skipRounds;
    const avail = Math.max(320, width - 16);
    let colWidth = (avail - (columns - 1) * TREE_COL_GAP) / columns;
    let scale = 1;
    if (colWidth < TREE_COL_WIDTH) {
      colWidth = TREE_COL_WIDTH;
      scale = narrow ? 1.5 : Math.max(0.55, avail / treeWidthFor(colWidth, columns));
    }
    const cardScale = Math.max(1, Math.min(1.8, colWidth / 170));
    return { columns, colWidth: Math.floor(colWidth), scale, cardScale };
  });

  let rounds = $derived.by(() => {
    const by = new Map<number, DetailBaganItem[]>();
    for (const m of filled) {
      const r = Number(m.round) || 1;
      by.set(r, [...(by.get(r) ?? []), m]);
    }
    return [...by.entries()]
      .sort(([a], [b]) => a - b)
      .map(([r, ms]) => ({ round: r, name: roundName(ms[0], bagan, matches), bouts: ms.sort((a, b) => (Number(a.urutan) || 1) - (Number(b.urutan) || 1)) }));
  });

  /** An empty corner: the winner of a bout still to come, or nobody at all. */
  function nobody(m: DetailBaganItem, corner: 1 | 2): string {
    if (!isElimination) return "-";
    const feeder = 2 * (Number(m.urutan) || 1) - (corner === 1 ? 1 : 0);
    const before = matches.find((x) => Number(x.round) === Number(m.round) - 1 && Number(x.urutan) === feeder);
    return before && (before.atlet1_id || before.atlet2_id) ? t("Menunggu pemenang") : t("BYE");
  }

  const corners = (m: DetailBaganItem) =>
    [
      { side: 1 as const, label: "AKA", id: m.atlet1_id, name: m.atlet1_nama, club: m.atlet1_kontingen, kata: m.kata1, score: m.score1, cls: "bg-red-600" },
      { side: 2 as const, label: "AO", id: m.atlet2_id, name: m.atlet2_nama, club: m.atlet2_kontingen, kata: m.kata2, score: m.score2, cls: "bg-blue-600" },
    ];
</script>

<div class="flex-1 min-h-0 flex flex-col" bind:clientWidth={width}>
  {#if isElimination && narrow}
    <div class="shrink-0 px-3 pt-3">
      <div class="grid grid-cols-2 gap-1 p-1 rounded-xl bg-[#111317] border border-white/10" role="group" aria-label={t("Tampilan")}>
        {#each [[false, t("Daftar partai")], [true, t("Bagan", { ctx: "satu" })]] as const as [tree, label] (label)}
          <button
            type="button"
            aria-pressed={treeOnPhone === tree}
            onclick={() => (treeOnPhone = tree)}
            class="h-11 rounded-lg text-sm font-bold transition {treeOnPhone === tree ? 'bg-white text-black' : 'text-zinc-300'}">{label}</button
          >
        {/each}
      </div>
    </div>
  {/if}

  <main class="flex-1 min-h-0 overflow-auto {asList ? 'p-3' : 'p-2'}">
    {#if !bagan || !meta}
      <div class="h-full flex items-center justify-center text-base font-semibold text-zinc-400 text-center px-6">{emptyText}</div>
    {:else if asList}
      <div class="flex flex-col gap-5">
        {#each rounds as group (group.round)}
          <section>
            <h2 class="text-sm font-black text-zinc-300 mb-2">{group.name}</h2>
            <div class="grid gap-2" style="grid-template-columns: repeat(auto-fill, minmax(min(100%, 300px), 1fr));">
              {#each group.bouts as m (m.id)}
                {@const live = m.id === liveId}
                {@const b = badge?.(m) ?? null}
                <button
                  type="button"
                  onclick={() => onOpen(m)}
                  title={clickHint}
                  class="text-left rounded-xl border-2 p-3 bg-[#16181f] transition active:scale-[0.98] hover:border-white/30 {live ? 'border-emerald-400' : 'border-white/10'}"
                >
                  <div class="flex items-center flex-wrap gap-x-2 gap-y-1 mb-2 text-[13px] leading-5 font-bold">
                    <span class="text-zinc-300">{t("Partai {no}", { no: m.urutan || 1 })}</span>
                    {#if live}<span class="px-1.5 rounded bg-emerald-500/20 text-emerald-300">{t("Di panel skor")}</span>{/if}
                    <span class="flex-1"></span>
                    {#if m.selesai}
                      <span class="px-1.5 rounded bg-white/10 text-zinc-300">{t("Selesai")}</span>
                    {:else if b}
                      <span class="px-1.5 rounded border {b.cls}">{b.long ?? b.text}</span>
                    {/if}
                  </div>
                  {#each corners(m) as c (c.side)}
                    {@const won = !!m.selesai && m.pemenang === String(c.side)}
                    <div class="flex items-center gap-2.5 min-w-0 {c.side === 2 ? 'mt-2' : ''}">
                      <span class="w-10 shrink-0 py-0.5 rounded text-center text-[13px] leading-4 font-black text-white {c.cls}">{c.label}</span>
                      <div class="min-w-0 flex-1">
                        <div class="text-[15px] leading-5 font-black truncate {!c.id ? 'text-zinc-400' : won ? 'text-amber-300' : 'text-white'}">{c.id ? c.name : nobody(m, c.side)}</div>
                        {#if c.club}<div class="text-[13px] leading-4 text-zinc-400 truncate">{c.club}</div>{/if}
                        {#if showKata && c.kata}<div class="text-[13px] leading-5 font-bold text-purple-200 truncate">{c.kata}</div>{/if}
                      </div>
                      {#if forfeitLabel(m, c.side === 1 ? "1" : "2")}<span class="shrink-0 px-1.5 rounded bg-red-500/20 border border-red-400/60 text-[13px] leading-5 font-black text-red-200">{forfeitLabel(m, c.side === 1 ? "1" : "2") === "KIKEN" ? "Kiken" : "Shikkaku"}</span>{/if}
                      {#if m.selesai && !hideScores && c.id}<span class="shrink-0 text-lg font-black tabular-nums {won ? 'text-amber-300' : 'text-zinc-300'}">{c.score || 0}</span>{/if}
                    </div>
                  {/each}
                </button>
              {/each}
            </div>
          </section>
        {:else}
          <div class="py-16 text-base font-semibold text-zinc-400 text-center">{t("Bagan ini belum ada atletnya")}</div>
        {/each}
      </div>
    {:else}
      {@const treeW = treeWidthFor(fit.colWidth, fit.columns)}
      <div style="width: {treeW * fit.scale}px; height: {TREE_HEIGHT * fit.scale}px;">
        <div style="transform: scale({fit.scale}); transform-origin: top left; width: {treeW}px; height: {TREE_HEIGHT}px;">
          <BracketTree
            {matches}
            {meta}
            podium={computePodium(matches, meta)}
            theme="dark"
            interactive
            {showKata}
            showPodium={false}
            {hideScores}
            colWidth={fit.colWidth}
            cardScale={fit.cardScale}
            {skipRounds}
            highlightMatchId={liveId}
            {clickHint}
            onMatchClick={onOpen}
            matchBadge={badge}
          />
        </div>
      </div>
    {/if}
  </main>
</div>
