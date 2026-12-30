<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import { pop, popOut } from "$lib/motion";
  import type { BookletJumpItem } from "$lib/bookletPreview";

  /** Shows which page of the book is in view, and goes to another one. */
  let { items, current, onpick, disabled = false }: { items: BookletJumpItem[]; current: string; onpick: (id: string) => void; disabled?: boolean } = $props();

  let open = $state(false);
  let search = $state("");
  let button = $state<HTMLButtonElement>();
  let label = $derived(items.find((i) => i.id === current)?.label ?? t("Halaman"));
  let shown = $derived.by(() => {
    const q = search.trim().toLowerCase();
    return q ? items.filter((i) => !i.isGroup && i.label.toLowerCase().includes(q)) : items;
  });

  function close() {
    open = false;
    button?.focus({ preventScroll: true });
  }

  function pick(id: string) {
    close();
    onpick(id);
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Tab") open = false;
    if (e.key === "Escape") {
      e.preventDefault();
      close();
    }
    if (e.key === "Enter" && e.target instanceof HTMLInputElement && shown[0]) {
      e.preventDefault();
      pick(shown[0].id);
    }
    const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
    if (!step) return;
    e.preventDefault();
    const all = [...(e.currentTarget as HTMLElement).querySelectorAll<HTMLElement>("input, button")];
    all[(all.indexOf(document.activeElement as HTMLElement) + step + all.length) % all.length]?.focus();
  }

  /** Starts at the page that is in view. */
  function start(el: HTMLElement) {
    const now = el.querySelector<HTMLElement>("[aria-current]");
    now?.scrollIntoView({ block: "center" });
    (el.querySelector<HTMLElement>("input") ?? now ?? el.querySelector("button"))?.focus({ preventScroll: true });
  }
</script>

<div class="relative min-w-0">
  <button
    bind:this={button}
    type="button"
    {disabled}
    aria-expanded={open}
    aria-label={t("Halaman: {label}. Pindah ke halaman lain", { label })}
    onclick={() => {
      search = "";
      open = !open;
    }}
    class="h-10 w-60 pl-3.5 pr-3 rounded-xl border border-white/[0.1] bg-white/[0.04] hover:bg-white/[0.08] text-sm font-semibold text-white flex items-center gap-2 transition-colors cursor-pointer disabled:opacity-40 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/50"
  >
    <span class="flex-1 min-w-0 text-left truncate">{label}</span>
    <svg class="w-4 h-4 shrink-0 text-zinc-400 transition-transform {open ? 'rotate-180' : ''}" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M19 9l-7 7-7-7" /></svg>
  </button>
  {#if open}
    <button type="button" class="fixed inset-0 z-30 cursor-default" data-still tabindex="-1" aria-label={t("Tutup daftar halaman")} onclick={close}></button>
    <div
      role="dialog"
      tabindex="-1"
      aria-label={t("Halaman")}
      {onkeydown}
      in:pop
      out:popOut
      {@attach start}
      class="absolute left-0 top-full mt-1.5 z-40 w-[400px] max-w-[70vw] origin-top-left bg-[#1b1e25] border border-white/[0.16] rounded-xl shadow-2xl p-1.5 flex flex-col"
    >
      {#if items.length > 12}
        <input type="text" bind:value={search} placeholder={t("Cari bagan")} aria-label={t("Cari bagan")} class="h-10 mb-1.5 shrink-0 bg-[#111215] text-sm text-white px-3 rounded-lg border border-white/[0.1] focus:border-white outline-none placeholder:text-zinc-400 select-text" />
      {/if}
      <div class="max-h-[min(420px,60vh)] overflow-y-auto scrollbar-thin">
        {#each shown as item (item.id)}
          <button
            type="button"
            aria-current={item.id === current ? "page" : undefined}
            onclick={() => pick(item.id)}
            class="w-full min-h-10 px-3 py-2 rounded-lg text-left text-sm leading-snug transition-colors outline-none cursor-pointer hover:bg-white/[0.08] hover:text-white focus-visible:bg-white/[0.12] {item.isGroup
              ? 'mt-1.5 font-black text-white'
              : 'font-semibold text-zinc-200'} {item.id === current ? 'bg-white/[0.12] text-white' : ''}">{item.label}</button
          >
        {:else}
          <p class="px-3 py-4 text-center text-sm text-zinc-300">{t("\"{query}\" tidak ditemukan", { query: search.trim() })}</p>
        {/each}
      </div>
    </div>
  {/if}
</div>
