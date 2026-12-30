<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import { PERGURUAN_LOGOS, type PerguruanLogoItem } from "$lib/perguruan_logos";
  import Dialog, { FIELD } from "./Dialog.svelte";

  interface Props {
    selectedPath?: string | null;
    onSelect: (item: PerguruanLogoItem) => void;
    onClose: () => void;
  }

  let { selectedPath = null, onSelect, onClose }: Props = $props();

  let search = $state("");
  let found = $derived.by(() => {
    const q = search.trim().toLowerCase();
    return PERGURUAN_LOGOS.filter((p) => [p.name, p.fullName, p.slug, ...p.aliases].some((text) => text.toLowerCase().includes(q)));
  });
</script>

<Dialog title={t("Pilih logo perguruan")} width="max-w-3xl" onclose={onClose}>
  <input data-first type="text" bind:value={search} placeholder={t("Cari nama perguruan")} aria-label={t("Cari nama perguruan")} autocomplete="off" class={FIELD} />
  <!-- As high as it can be, so the dialog does not shrink while typing -->
  <div class="mt-4 h-[52vh] overflow-y-auto -mx-1 px-1">
    {#if found.length === 0}
      <p class="py-16 text-center text-sm text-zinc-300">{t("\"{query}\" tidak ditemukan", { query: search.trim() })}</p>
    {:else}
      <div class="grid grid-cols-3 sm:grid-cols-4 md:grid-cols-5 gap-2.5 py-1">
        {#each found as item (item.slug)}
          {@const chosen = selectedPath === item.path}
          <button
            type="button"
            onclick={() => onSelect(item)}
            aria-pressed={chosen}
            title={item.fullName}
            class="flex flex-col items-center gap-2 p-3 rounded-xl border-2 transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/60 {chosen ? 'bg-white/[0.1] border-white/80' : 'bg-[#111215] border-transparent hover:border-white/30'}"
          >
            <span class="w-16 h-16 rounded-lg bg-white p-1.5 flex items-center justify-center">
              <img src={item.path} alt="" loading="lazy" class="max-w-full max-h-full object-contain" />
            </span>
            <span class="text-[13px] font-semibold text-white text-center leading-tight">{item.name}</span>
          </button>
        {/each}
      </div>
    {/if}
  </div>
</Dialog>
