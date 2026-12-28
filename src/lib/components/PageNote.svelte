<script lang="ts">
  import type { Snippet } from "svelte";
  import { pop } from "$lib/motion";
  /** What a page shows when it has nothing to show: why, and the button that helps. */
  let { icon, title, text = "", failed = false, children }: { /** Icon path. */ icon?: string; title: string; text?: string; failed?: boolean; children?: Snippet } = $props();
  const WARNING = "M12 9v4m0 4h.01M10.3 3.9L1.8 18a2 2 0 001.7 3h17a2 2 0 001.7-3L13.7 3.9a2 2 0 00-3.4 0z";
</script>

<div in:pop role={failed ? "alert" : undefined} class="flex-1 min-h-0 flex flex-col items-center justify-center p-8 gap-4 text-center">
  <div class="w-14 h-14 rounded-2xl bg-white/[0.05] border border-white/[0.1] flex items-center justify-center {failed ? 'text-rose-300' : 'text-zinc-300'}" aria-hidden="true">
    <svg class="w-7 h-7" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="1.5"><path stroke-linecap="round" stroke-linejoin="round" d={failed ? WARNING : icon} /></svg>
  </div>
  <div>
    <p class="text-base font-bold text-white text-balance">{title}</p>
    {#if text}<p class="mt-1 text-sm text-zinc-300 max-w-md break-words select-text">{text}</p>{/if}
  </div>
  {#if children}<div class="flex flex-wrap items-center justify-center gap-2">{@render children()}</div>{/if}
</div>
