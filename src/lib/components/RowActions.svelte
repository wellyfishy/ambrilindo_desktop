<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  /** The two buttons at the end of a row of a list. */
  let { name, onedit, ondelete }: { name: string; onedit: () => void; ondelete: () => void } = $props();

  const BUTTON = "w-9 h-9 rounded-lg flex items-center justify-center transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2";
</script>

<div class="flex items-center justify-end gap-1 select-none">
  <button type="button" onclick={onedit} title={t("Ubah {name}", { name })} aria-label={t("Ubah {name}", { name })} class="{BUTTON} text-zinc-300 hover:text-white hover:bg-white/[0.1] focus-visible:ring-white/50">
    <svg class="w-[18px] h-[18px]" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M16.9 4.5l1.6-1.7a1.9 1.9 0 112.7 2.7L10.6 16.1a4.5 4.5 0 01-1.9 1.1L6 18l.8-2.7a4.5 4.5 0 011.1-1.9l9-8.9z" /></svg>
  </button>
  <button type="button" onclick={ondelete} title={t("Hapus {name}", { name })} aria-label={t("Hapus {name}", { name })} class="{BUTTON} text-zinc-300 hover:text-rose-300 hover:bg-rose-500/15 focus-visible:ring-rose-400/60">
    <svg class="w-[18px] h-[18px]" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M4 7h16M10 11v6M14 11v6M5 7l1 12a2 2 0 002 2h8a2 2 0 002-2l1-12M9 7V4a1 1 0 011-1h4a1 1 0 011 1v3" /></svg>
  </button>
</div>
