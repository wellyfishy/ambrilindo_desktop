<script lang="ts">
  /** A setting that is on or off and counts at once. */
  let { label, on, busy = false, disabled = false, onflip }: { label: string; on: boolean; busy?: boolean; disabled?: boolean; onflip: () => void } = $props();
</script>

<button
  type="button"
  role="switch"
  aria-checked={on}
  aria-busy={busy}
  {disabled}
  onclick={() => !busy && onflip()}
  class="min-h-11 px-3.5 py-2 rounded-xl border flex items-center gap-3 text-sm font-semibold text-left transition-colors cursor-pointer disabled:opacity-40 disabled:cursor-not-allowed focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/50 {on ? 'bg-emerald-500/10 border-emerald-500/40 text-emerald-100' : 'bg-white/[0.04] border-white/[0.12] text-zinc-200 hover:border-white/30'}"
>
  <span class="relative inline-block w-9 h-5 rounded-full transition-colors shrink-0 {on ? 'bg-emerald-500' : 'bg-zinc-600'}" aria-hidden="true">
    <span class="absolute top-0.5 left-0.5 w-4 h-4 rounded-full bg-white transition-transform {on ? 'translate-x-4' : ''}"></span>
  </span>
  {label}
</button>
