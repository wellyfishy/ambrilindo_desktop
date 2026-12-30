<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  /** Medal of a place ("1", "2", "3a", "3b"). `big`: for the ones that must stand out. `plain`: gold that does not count. */
  let { place, big = false, plain = false }: { place: string | number; big?: boolean; plain?: boolean } = $props();
  let n = $derived(String(place).charAt(0));
  const COLOR: Record<string, string> = {
    "1": "bg-gradient-to-br from-amber-200 to-amber-500 text-amber-950",
    "2": "bg-gradient-to-br from-slate-100 to-slate-400 text-slate-900",
    "3": "bg-gradient-to-br from-orange-300 to-orange-700 text-orange-950",
  };
</script>

<span
  role="img"
  aria-label={t("Juara {n}", { n })}
  class="shrink-0 rounded-full font-black tabular-nums flex items-center justify-center {big ? 'w-9 h-9 text-lg' : 'w-7 h-7 text-sm'} {plain
    ? 'border-2 border-dashed border-amber-400/70 text-amber-300'
    : `${COLOR[n] ?? 'bg-white/10 text-white'} shadow-[inset_0_1px_0_rgb(255_255_255/0.5)]`}">{n}</span
>
