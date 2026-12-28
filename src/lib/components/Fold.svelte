<script lang="ts">
  import type { Snippet } from "svelte";
  import { slide } from "svelte/transition";
  import { isCalm } from "$lib/motion";
  /** Settings that are right for most: folded, with what they are now on the closed row. */
  let { title, now, children }: { title: string; now: string[]; children: Snippet } = $props();
  let open = $state(false);
</script>

<div class="rounded-xl border border-white/[0.1] bg-[#111215]">
  <button
    type="button"
    aria-expanded={open}
    onclick={() => (open = !open)}
    class="w-full min-h-12 px-3.5 py-2.5 rounded-xl flex items-center gap-3 text-left cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/50"
  >
    <svg class="w-5 h-5 text-zinc-400 shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" d="M4 7h10m4 0h2M4 17h2m4 0h10" /><circle cx="16" cy="7" r="2.2" /><circle cx="8" cy="17" r="2.2" /></svg>
    <span class="text-sm font-semibold text-white shrink-0">{title}</span>
    <span class="flex-1 min-w-0 flex flex-wrap justify-end gap-1.5">
      {#each now as chip (chip)}<span class="px-2.5 py-1 rounded-lg bg-white/[0.07] text-[13px] text-zinc-200">{chip}</span>{/each}
    </span>
    <svg class="w-4 h-4 text-zinc-400 shrink-0 transition-transform duration-200 {open ? 'rotate-180' : ''}" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M19 9l-7 7-7-7" /></svg>
  </button>
  {#if open}
    <div transition:slide={{ duration: isCalm() ? 0 : 220 }}>
      <div class="px-3.5 pb-4 pt-1 space-y-4">{@render children()}</div>
    </div>
  {/if}
</div>
