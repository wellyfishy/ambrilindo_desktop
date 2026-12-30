<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import type { DrawingCategoryInfo, DrawingSummary } from "$lib/types";
  import { knockoutBouts } from "$lib/bagan_helpers";
  import { dealChildren } from "$lib/motion";
  import { PRIMARY, SECONDARY } from "./ListPage.svelte";

  interface Props {
    summary: DrawingSummary;
    /** In the order they were drawn. */
    drawn: DrawingCategoryInfo[];
    shuffleType: "both" | "kontingen" | "perguruan";
    onopen: (categoryId: number) => void;
    /** Categories of the stopped live drawing that still wait. */
    left?: number;
    onresume?: () => void;
    /** What was drawn, and its number of bouts when that is not a knockout. */
    what?: string;
    bouts?: number;
  }
  let { summary, drawn, shuffleType, onopen, left = 0, onresume, what, bouts }: Props = $props();

  const SAME = $derived({ both: t("sekontingen atau seperguruan"), kontingen: "sekontingen", perguruan: "seperguruan" });
</script>

<div class="flex flex-col items-center pt-2 pb-1">
  <svg class="w-20 h-20" viewBox="0 0 80 80" fill="none" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
    <circle class="ring" cx="40" cy="40" r="36" stroke="#34d399" stroke-width="5" pathLength="1" />
    <path class="check" d="M25 41l11 11 20-23" stroke="#34d399" stroke-width="7" pathLength="1" />
  </svg>
  <p class="pt-4 text-3xl font-black text-white tracking-tight tabular-nums text-center" role="status">{t("{n} bagan siap", { n: summary.bagans_created })}</p>
  <p class="pt-1.5 text-base text-zinc-300 tabular-nums">{t("{a} {what}, {b} partai", { a: summary.categories_processed, what: what ?? t("nomor tanding"), b: bouts ?? knockoutBouts(drawn) })}</p>
</div>

{#if summary.total_collisions > 0}
  <p class="mt-4 mx-auto max-w-xl px-4 py-3 rounded-xl bg-amber-500/10 border border-amber-400/35 text-sm text-amber-100">
    {t("{n} partai babak pertama mempertemukan atlet {same}.", { n: summary.total_collisions, same: SAME[shuffleType] })}
  </p>
{/if}

<div class="pt-5 flex flex-col items-center gap-5">
  {#if drawn.length > 0}
    <div class="flex flex-wrap justify-center gap-2.5">
      {#if left > 0}<button type="button" onclick={onresume} class="{SECONDARY} !h-12 !px-5 !text-base">{t("Teruskan live, {n} nomor tanding lagi", { n: left })}</button>{/if}
      <button type="button" onclick={() => onopen(drawn[0].id)} class="{PRIMARY} !h-12 !px-7 !text-base">{t("Lihat bagan")}</button>
    </div>
  {/if}
  {#if drawn.length > 1}
    <ul use:dealChildren={drawn} class="w-full max-h-[min(30vh,260px)] overflow-y-auto rounded-xl border border-white/[0.08] bg-[#111215] divide-y divide-white/[0.05]">
      {#each drawn as c (c.id)}
        <li>
          <button type="button" onclick={() => onopen(c.id)} class="w-full h-11 px-4 flex items-center gap-3 text-sm text-left hover:bg-white/[0.05] cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-white/60">
            <span class="flex-1 min-w-0 truncate font-semibold text-white">{c.nama_nomor_tanding}</span>
            <span class="text-zinc-400 tabular-nums">{c.athlete_count} {c.is_beregu ? t("tim", { n: c.athlete_count }) : t("atlet", { n: c.athlete_count })}</span>
            <svg class="w-4 h-4 text-zinc-400 shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M9 5l7 7-7 7" /></svg>
          </button>
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .ring,
  .check {
    stroke-dasharray: 1;
    stroke-dashoffset: 0;
  }
  @media (prefers-reduced-motion: no-preference) {
    .ring {
      animation: draw 420ms 120ms cubic-bezier(0.4, 0, 0.2, 1) backwards;
    }
    .check {
      animation: draw 300ms 480ms cubic-bezier(0.2, 0.9, 0.3, 1) backwards;
    }
    svg:first-child {
      animation: beat 420ms 700ms cubic-bezier(0.3, 1.8, 0.5, 1);
    }
  }
  @keyframes draw {
    from {
      stroke-dashoffset: 1;
      opacity: 0;
    }
  }
  @keyframes beat {
    40% {
      scale: 1.14;
    }
  }
</style>
