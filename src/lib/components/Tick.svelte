<script lang="ts">
  import { pop } from "$lib/motion";
  /** The box of a checkbox row; the row itself is the button. `some`: only a part is chosen. */
  let { on, some = false }: { on: boolean; some?: boolean } = $props();
</script>

<span class="w-5 h-5 shrink-0 rounded-md border flex items-center justify-center transition-colors {on || some ? 'bg-white border-white text-black' : 'border-white/30'}" aria-hidden="true">
  {#if on}
    <svg in:pop class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="3.5"><path stroke-linecap="round" stroke-linejoin="round" d="M5 13l4 4L19 7" /></svg>
  {:else if some}
    <svg in:pop class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="3.5"><path stroke-linecap="round" d="M6 12h12" /></svg>
  {/if}
</span>
