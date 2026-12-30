<script lang="ts" module>
  export interface MenuItem {
    label: string;
    run: () => void;
    danger?: boolean;
    /** Why it cannot be done now. */
    off?: string;
  }
</script>

<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import { pop, popOut } from "$lib/motion";

  /** A button with the things that are not needed often. Grows out of its button. */
  let { items, label: given, disabled = false, small = false }: { items: MenuItem[]; label?: string; disabled?: boolean; /** Only the three dots: for a menu that is on every row. */ small?: boolean } = $props();

  let label = $derived(given ?? t("Lainnya"));
  let open = $state(false);
  let button = $state<HTMLButtonElement>();

  function close() {
    open = false;
    button?.focus({ preventScroll: true });
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Tab") open = false;
    if (e.key === "Escape") {
      e.preventDefault();
      close();
    }
    const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
    if (!step) return;
    e.preventDefault();
    const all = [...(e.currentTarget as HTMLElement).querySelectorAll<HTMLButtonElement>("button")];
    all[(all.indexOf(document.activeElement as HTMLButtonElement) + step + all.length) % all.length]?.focus();
  }
</script>

<div class="relative shrink-0">
  <button
    bind:this={button}
    type="button"
    {disabled}
    aria-haspopup="menu"
    aria-expanded={open}
    onclick={() => (open = !open)}
    aria-label={small ? label : undefined}
    class="{small ? 'w-9 h-9 justify-center' : 'h-10 pl-3.5 pr-3'} rounded-xl border text-sm font-semibold flex items-center gap-2 transition-colors cursor-pointer disabled:opacity-40 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/50 {open ? 'bg-white/[0.12] border-white/30 text-white' : 'bg-white/[0.04] border-white/[0.1] text-zinc-200 hover:bg-white/[0.08] hover:text-white'}"
  >
    {#if small}
      <svg class="w-[18px] h-[18px]" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><circle cx="5" cy="12" r="1.8" /><circle cx="12" cy="12" r="1.8" /><circle cx="19" cy="12" r="1.8" /></svg>
    {:else}
      {label}
      <svg class="w-4 h-4 transition-transform {open ? 'rotate-180' : ''}" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M19 9l-7 7-7-7" /></svg>
    {/if}
  </button>
  {#if open}
    <button type="button" class="fixed inset-0 z-30 cursor-default" data-still tabindex="-1" aria-label={t("Tutup menu")} onclick={close}></button>
    <div
      role="menu"
      tabindex="-1"
      aria-label={label}
      {onkeydown}
      in:pop
      out:popOut
      {@attach (el) => el.querySelector("button")?.focus()}
      class="absolute right-0 top-full mt-1.5 z-40 w-72 origin-top-right bg-[#1b1e25] border border-white/[0.16] rounded-xl shadow-2xl p-1.5"
    >
      {#each items as item (item.label)}
        <button
          type="button"
          role="menuitem"
          aria-disabled={!!item.off}
          onclick={() => {
            if (item.off) return;
            close();
            item.run();
          }}
          class="w-full min-h-10 px-3 py-2 rounded-lg text-left text-sm font-semibold transition-colors outline-none {item.off
            ? 'text-zinc-400 cursor-default focus-visible:bg-white/[0.05]'
            : item.danger
              ? 'text-rose-300 hover:bg-rose-500/15 focus-visible:bg-rose-500/15 cursor-pointer'
              : 'text-zinc-200 hover:bg-white/[0.08] hover:text-white focus-visible:bg-white/[0.08] cursor-pointer'}"
        >
          {item.label}
          {#if item.off}<span class="block mt-0.5 text-xs font-normal text-zinc-400 leading-snug">{item.off}</span>{/if}
        </button>
      {/each}
    </div>
  {/if}
</div>
