<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  /** "39 atlet ›" in a row: opens those athletes. */
  let { count, onclick }: { count: number; onclick: () => void } = $props();
</script>

{#if count > 0}
  <button type="button" {onclick} aria-label={t("Lihat {n} atlet", { n: count })} class="inline-flex items-center gap-1.5 h-9 px-2.5 -ml-2.5 rounded-lg text-zinc-200 hover:text-white hover:bg-white/[0.08] transition-colors cursor-pointer select-none focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/50">
    <span><b class="tabular-nums font-bold">{count}</b> {t("atlet", { n: count })}</span>
    <svg class="w-3.5 h-3.5 text-zinc-400" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M9 5l7 7-7 7" /></svg>
  </button>
{:else}
  <span class="text-zinc-400">{t("Belum ada atlet")}</span>
{/if}
