<script lang="ts">
  import { onMount } from "svelte";
  import type { NetworkInfo } from "$lib/types";
  import { invoke, isHostUi, withVenuePin } from "$lib/api_client";

  interface Props {
    networkInfo: NetworkInfo | null;
    onClose: () => void;
    onShowToast: (msg: string) => void;
  }

  let { networkInfo, onClose, onShowToast }: Props = $props();

  let activeVenuePin = $state<string | null>(null);
  let qrSvgWithPin = $state<string | null>(null);

  let effectiveUrl = $derived.by(() => {
    const base = networkInfo?.server_url || "";
    if (!base) return "";
    return withVenuePin(base, activeVenuePin);
  });

  let effectiveQrSvg = $derived(qrSvgWithPin || networkInfo?.qr_svg || "");

  onMount(async () => {
    if (!networkInfo?.server_url || !isHostUi()) return;
    try {
      const pin = await invoke<string | null>("get_venue_pin");
      if (pin && pin.trim()) {
        activeVenuePin = pin.trim();
        const urlWithPin = withVenuePin(networkInfo.server_url, activeVenuePin);
        const svg = await invoke<string>("generate_qr_svg", { url: urlWithPin });
        if (svg) qrSvgWithPin = svg;
      }
    } catch (_) {}
  });

  function copyUrl() {
    if (effectiveUrl) {
      navigator.clipboard.writeText(effectiveUrl);
      onShowToast("URL portal arena berhasil disalin!");
    }
  }
</script>

<svelte:window
  onkeydown={(e) => {
    if (e.key === "Escape") onClose();
  }}
/>

<div
  class="fixed inset-0 bg-black/85 backdrop-blur-sm z-50 flex items-center justify-center p-4 select-none font-sans"
  role="presentation"
  onclick={(e) => {
    if (e.target === e.currentTarget) onClose();
  }}
>
  <div
    class="bg-[#181a20] border border-white/[0.12] rounded-2xl max-w-sm w-full p-6 shadow-2xl space-y-4 animate-in fade-in zoom-in-95 duration-150 text-center"
    role="dialog"
    aria-modal="true"
    aria-label="Akses Portal Arena"
  >
    <div class="flex items-center justify-between border-b border-white/[0.08] pb-2">
      <h3 class="text-xs font-bold text-white uppercase tracking-wider">AKSES PORTAL ARENA</h3>
      <button
        type="button"
        onclick={onClose}
        aria-label="Tutup modal QR"
        class="text-zinc-500 hover:text-white p-1 rounded-lg transition cursor-pointer"
      >
        ✕
      </button>
    </div>

    {#if networkInfo}
      <div class="bg-white p-3 rounded-xl w-52 h-52 mx-auto flex items-center justify-center shadow-md">
        {@html effectiveQrSvg}
      </div>

      <div>
        <span class="text-[10px] font-mono font-bold text-zinc-500 uppercase tracking-wider block">ALAMAT PORTAL LAN HOST</span>
        <p class="text-sm font-mono font-bold text-white mt-0.5 break-all select-text">
          {effectiveUrl}
        </p>
        {#if activeVenuePin}
          <div class="mt-2 inline-flex items-center gap-1.5 px-2.5 py-1 rounded-full bg-amber-500/10 border border-amber-500/30 text-amber-300 text-[11px] font-mono font-bold">
            <span>PIN VENUE AKTIF:</span>
            <span>{activeVenuePin}</span>
          </div>
        {/if}
        <p class="text-xs text-zinc-400 mt-1.5">
          Pindai QR code ini pada browser HP atau tablet petugas arena (Juri, VR, LO, Marshalling, Scoreboard) di jaringan Wi-Fi yang sama.
        </p>
      </div>

      <div class="pt-2 flex items-center justify-center space-x-2">
        <button
          type="button"
          onclick={copyUrl}
          class="px-4 py-2 bg-white/[0.04] hover:bg-white/[0.08] text-zinc-300 font-medium text-xs rounded-xl transition cursor-pointer"
        >
          Salin URL
        </button>
        <button
          type="button"
          onclick={onClose}
          class="px-4 py-2 bg-white hover:bg-zinc-200 text-black font-bold text-xs rounded-xl shadow transition cursor-pointer"
        >
          Tutup
        </button>
      </div>
    {:else}
      <div class="py-8 text-xs text-zinc-500">
        Server LAN belum aktif.
      </div>
    {/if}
  </div>
</div>
