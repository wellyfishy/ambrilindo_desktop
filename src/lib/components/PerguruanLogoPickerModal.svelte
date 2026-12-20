<script lang="ts">
  import { PERGURUAN_LOGOS, type PerguruanLogoItem } from "$lib/perguruan_logos";

  interface Props {
    selectedPath?: string | null;
    onSelect: (item: PerguruanLogoItem) => void;
    onClose: () => void;
  }

  let { selectedPath = null, onSelect, onClose }: Props = $props();

  let searchQuery = $state("");

  let filteredLogos = $derived.by(() => {
    const q = searchQuery.trim().toLowerCase();
    if (!q) return PERGURUAN_LOGOS;
    return PERGURUAN_LOGOS.filter(
      (item) =>
        item.name.toLowerCase().includes(q) ||
        item.fullName.toLowerCase().includes(q) ||
        item.slug.toLowerCase().includes(q) ||
        item.aliases.some((a) => a.toLowerCase().includes(q))
    );
  });

  function handleKeydown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.stopPropagation();
      onClose();
    }
  }
</script>

<svelte:window onkeydown={handleKeydown} />

<div
  class="fixed inset-0 z-[60] flex items-center justify-center p-4 bg-black/75 backdrop-blur-xs select-none font-sans"
  role="dialog"
  aria-modal="true"
  aria-label="Pilih Logo Perguruan Indonesia"
>
  <div class="bg-[#181a20] border border-white/10 rounded-2xl w-full max-w-2xl max-h-[82vh] flex flex-col shadow-2xl overflow-hidden">
    <!-- Header -->
    <div class="px-5 py-4 border-b border-white/[0.08] flex items-center justify-between gap-3 shrink-0">
      <div class="flex items-center gap-2">
        <h3 class="text-sm font-black text-white uppercase tracking-wider">Logo Perguruan Indonesia</h3>
        <span class="px-2 py-0.5 rounded text-[11px] font-mono font-bold bg-white/[0.06] text-zinc-300 border border-white/[0.1]">
          {filteredLogos.length}
        </span>
      </div>
      <button
        type="button"
        onclick={onClose}
        aria-label="Tutup"
        class="w-8 h-8 rounded-lg text-zinc-400 hover:text-white hover:bg-white/[0.08] flex items-center justify-center transition-colors cursor-pointer"
      >
        ✕
      </button>
    </div>

    <!-- Search -->
    <div class="px-5 py-3 border-b border-white/[0.08] bg-[#111215] shrink-0">
      <div class="relative">
        <svg
          class="w-3.5 h-3.5 text-zinc-500 absolute left-3 top-1/2 -translate-y-1/2 pointer-events-none"
          fill="none"
          viewBox="0 0 24 24"
          stroke="currentColor"
          stroke-width="2"
        >
          <path stroke-linecap="round" stroke-linejoin="round" d="M21 21l-4.35-4.35m0 0A7.5 7.5 0 104.5 4.5a7.5 7.5 0 0012.15 12.15z" />
        </svg>
        <input
          type="text"
          bind:value={searchQuery}
          placeholder="Cari nama perguruan (INKAI, INKANAS, ASKI, AMURA, BKC, ...)"
          class="w-full bg-[#181a20] text-xs text-white pl-8 pr-8 py-2 rounded-xl border border-white/[0.1] focus:border-white outline-none select-text"
        />
        {#if searchQuery}
          <button
            type="button"
            onclick={() => (searchQuery = "")}
            aria-label="Hapus pencarian"
            class="absolute right-2.5 top-1/2 -translate-y-1/2 text-zinc-400 hover:text-white text-xs cursor-pointer"
          >
            ✕
          </button>
        {/if}
      </div>
    </div>

    <!-- Grid -->
    <div class="flex-1 overflow-y-auto p-4 min-h-0">
      {#if filteredLogos.length === 0}
        <div class="py-12 text-center text-xs text-zinc-500">
          Tidak ada perguruan yang cocok dengan "{searchQuery}".
        </div>
      {:else}
        <div class="grid grid-cols-3 sm:grid-cols-4 md:grid-cols-5 gap-2.5">
          {#each filteredLogos as item (item.slug)}
            {@const isSelected = selectedPath === item.path}
            <button
              type="button"
              onclick={() => onSelect(item)}
              title={item.fullName}
              class="group flex flex-col items-center p-2.5 rounded-xl border transition cursor-pointer {isSelected
                ? 'bg-white/[0.08] border-white/50 ring-1 ring-white/30'
                : 'bg-[#111215] border-white/[0.08] hover:border-white/25 hover:bg-white/[0.04]'}"
            >
              <div class="w-16 h-16 rounded-lg bg-white p-1.5 flex items-center justify-center shrink-0 overflow-hidden">
                <img
                  src={item.path}
                  alt={item.name}
                  loading="lazy"
                  class="w-full h-full object-contain group-hover:scale-105 transition-transform"
                />
              </div>
              <span class="mt-2 text-[11px] font-bold text-white text-center leading-tight line-clamp-1">
                {item.name}
              </span>
              <span class="text-[9px] text-zinc-500 text-center leading-tight line-clamp-1 mt-0.5">
                {item.fullName}
              </span>
            </button>
          {/each}
        </div>
      {/if}
    </div>

    <!-- Footer -->
    <div class="px-5 py-3 bg-[#111215] border-t border-white/[0.08] flex items-center justify-end shrink-0">
      <button
        type="button"
        onclick={onClose}
        class="h-9 px-3.5 bg-white/[0.04] hover:bg-white/[0.08] text-zinc-200 border border-white/[0.1] font-semibold text-xs rounded-xl transition cursor-pointer"
      >
        Tutup
      </button>
    </div>
  </div>
</div>
