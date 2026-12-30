<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import type { Snippet } from "svelte";
  import { slide } from "svelte/transition";
  import { isCalm } from "$lib/motion";

  interface Props {
    title: string;
    /** What it is now, on the closed row. */
    now?: string;
    /** `now` is something that still has to be done. */
    warn?: boolean;
    /** Part of the document that can be left out. */
    on?: boolean;
    onswitch?: (on: boolean) => void;
    open: boolean;
    ontoggle: () => void;
    children: Snippet;
  }
  let { title, now = "", warn = false, on, onswitch, open, ontoggle, children }: Props = $props();
  let off = $derived(on === false);
</script>

<section class="border-b border-white/[0.08]">
  <div class="flex items-center">
    <button
      type="button"
      aria-expanded={open && !off}
      disabled={off}
      onclick={ontoggle}
      class="flex-1 min-w-0 min-h-14 pl-5 {onswitch ? 'pr-2' : 'pr-5'} py-2.5 flex items-center gap-2.5 text-left cursor-pointer transition-colors hover:bg-white/[0.04] disabled:cursor-default disabled:hover:bg-transparent focus-visible:outline-none focus-visible:bg-white/[0.08]"
    >
      <span class="flex-1 min-w-0">
        <span class="block text-[15px] font-bold {off ? 'text-zinc-400' : 'text-white'}">{title}</span>
        {#if now && !off}<span class="block text-[13px] truncate {warn ? 'text-amber-300' : 'text-zinc-300'}">{now}</span>{/if}
      </span>
      {#if !off}
        <svg class="w-4 h-4 shrink-0 transition-transform duration-200 {open ? 'rotate-180 text-white' : 'text-zinc-400'}" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M19 9l-7 7-7-7" /></svg>
      {/if}
    </button>
    {#if onswitch}
      <button type="button" role="switch" aria-checked={!!on} aria-label={t("Sertakan {what}", { what: title.toLowerCase() })} onclick={() => onswitch(!on)} class="h-11 pl-2 pr-5 flex items-center cursor-pointer rounded-lg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/50">
        <span class="relative w-9 h-5 rounded-full transition-colors {on ? 'bg-emerald-500' : 'bg-zinc-600'}">
          <span class="absolute top-0.5 left-0.5 w-4 h-4 rounded-full bg-white transition-transform {on ? 'translate-x-4' : ''}"></span>
        </span>
      </button>
    {/if}
  </div>
  {#if open && !off}
    <div transition:slide={{ duration: isCalm() ? 0 : 220 }}>
      <div class="px-5 pt-1 pb-5 space-y-3.5">{@render children()}</div>
    </div>
  {/if}
</section>
