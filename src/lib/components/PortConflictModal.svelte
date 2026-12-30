<script lang="ts">
  import { hostWords } from "$lib/host_words";
  import { t } from "$lib/i18n.svelte";
  import { dim, growIn, growOut } from "$lib/motion";
  interface Props {
    /** Ambrilindo itself already runs on this laptop (instead of some other program). */
    alreadyOpen: boolean;
    errorMessage: string;
    isRetrying: boolean;
    onRetry: () => void;
    /** Work on this laptop only: other laptops, tablets and phones cannot connect. */
    onContinueAlone: () => void;
    onClose: () => void;
  }

  let { alreadyOpen, errorMessage, isRetrying, onRetry, onContinueAlone, onClose }: Props = $props();

  let retryButton = $state<HTMLButtonElement | null>(null);
  $effect(() => {
    retryButton?.focus();
  });
</script>

<svelte:window onkeydown={(e) => { if (e.key === "Escape" && !isRetrying) onClose(); }} />

<div in:dim|global out:dim|global class="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/70 backdrop-blur-xs select-none font-sans">
  <div in:growIn|global out:growOut|global class="grows w-full max-w-lg bg-[#181a20] border border-white/10 rounded-2xl p-6 shadow-2xl" role="alertdialog" aria-modal="true" aria-labelledby="port-title" aria-describedby="port-steps">
    <h2 id="port-title" class="text-lg font-black text-white tracking-tight">
      {alreadyOpen ? t("Ambrilindo sudah terbuka di laptop ini", "Ambrilindo is already open on this laptop") : t("Event belum bisa dibuka", "The event cannot be opened yet")}
    </h2>

    <ol id="port-steps" class="mt-4 space-y-2 text-base text-zinc-200 list-decimal list-inside">
      <li>{alreadyOpen ? t("Tutup jendela Ambrilindo yang satunya.", "Close the other Ambrilindo window.") : t("Tutup semua program lain di laptop ini.", "Close all other programs on this laptop.")}</li>
      <li>{t("Tekan", "Press")} <strong class="text-white">{t("Coba lagi", "Try again")}</strong>.</li>
      <li>{t("Kalau masih sama, nyalakan ulang laptop.", "If that does not help, restart the laptop.")}</li>
    </ol>

    <details class="mt-4 text-sm text-zinc-400">
      <summary class="cursor-pointer hover:text-white rounded focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/40">{t("Info untuk teknisi", "Info for technicians")}</summary>
      <p class="mt-2 font-mono text-xs text-zinc-300 bg-black/40 rounded-xl px-3 py-2 break-words select-text">{hostWords(errorMessage)}</p>
    </details>

    <div class="mt-6 flex flex-wrap items-center justify-end gap-2">
      <button
        type="button"
        onclick={alreadyOpen ? onClose : onContinueAlone}
        disabled={isRetrying}
        class="h-11 px-4 bg-white/[0.04] hover:bg-white/[0.08] text-zinc-200 border border-white/[0.1] font-semibold text-sm rounded-xl transition cursor-pointer disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/40"
      >
        {alreadyOpen ? t("Kembali", "Back") : t("Pakai laptop ini saja", "Use only this laptop")}
      </button>
      <button
        type="button"
        bind:this={retryButton}
        onclick={onRetry}
        disabled={isRetrying}
        class="h-11 px-5 bg-white text-black hover:bg-zinc-200 font-bold text-sm rounded-xl shadow-md transition cursor-pointer disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/60 focus-visible:ring-offset-2 focus-visible:ring-offset-[#181a20]"
      >
        {isRetrying ? t("Mencoba…", "Trying…") : t("Coba lagi", "Try again")}
      </button>
    </div>
  </div>
</div>
