<script lang="ts">
  import { t, withLanguage } from "$lib/i18n.svelte";
  import { onMount } from "svelte";
  import { invoke, isHostUi, withVenuePin } from "$lib/api_client";
  import { reason } from "$lib/eventData.svelte";
  import { startHost } from "$lib/startHost";
  import { bonesOut, pop } from "$lib/motion";
  import type { NetworkInfo } from "$lib/types";
  import Dialog from "./Dialog.svelte";
  import { PRIMARY, SECONDARY } from "./ListPage.svelte";
  import PageNote from "./PageNote.svelte";
  import Switch from "./Switch.svelte";

  interface Props {
    onclose: () => void;
    /** Tablets and other laptops can no longer connect, or can again. */
    onchange?: (running: boolean, info: NetworkInfo | null) => void;
  }

  let { onclose, onchange }: Props = $props();

  /** Only the main computer lets others in or out. */
  const host = isHostUi();

  let phase = $state<"loading" | "on" | "off" | "failed">("loading");
  let info = $state.raw<NetworkInfo | null>(null);
  let pin = $state<string | null>(null);
  let picture = $state("");
  let busy = $state<"" | "start" | "stop" | "pin">("");
  let asking = $state(false);
  let error = $state("");
  /** What the computer said about it, for the technician. */
  let technical = $state("");
  let copied = $state(false);

  // the PIN goes along in the address, so whoever scans does not have to type it
  const address = $derived(info?.server_url ? withVenuePin(info.server_url, pin) : "");

  async function show(network: NetworkInfo) {
    const code = host ? await invoke<string | null>("get_venue_pin") : null;
    const url = withLanguage(withVenuePin(network.server_url, code));
    const svg = url === network.server_url ? network.qr_svg : await invoke<string>("generate_qr_svg", { url });
    info = network;
    pin = code;
    picture = svg;
    phase = "on";
  }

  async function load() {
    phase = "loading";
    error = "";
    try {
      if (await invoke<boolean>("get_server_status")) await show(host ? await startHost() : await invoke<NetworkInfo>("get_network_info"));
      else phase = "off";
    } catch (err) {
      error = reason(err);
      phase = "failed";
    }
  }
  onMount(load);

  async function work(what: typeof busy, run: () => Promise<void>) {
    if (busy) return;
    busy = what;
    error = "";
    try {
      await run();
    } catch (err) {
      error = reason(err);
    } finally {
      busy = "";
    }
  }

  const start = () =>
    work("start", async () => {
      let network: NetworkInfo;
      try {
        network = await startHost();
      } catch (err) {
        technical = reason(err);
        throw t("Perangkat lain belum bisa diizinkan. Tutup program lain di laptop ini, lalu coba lagi. Kalau masih sama, nyalakan ulang laptop.");
      }
      onchange?.(true, network);
      await show(network);
    });

  const stop = () =>
    work("stop", async () => {
      await invoke("stop_arena_server");
      onchange?.(false, null);
      onclose();
    });

  const setPin = (enabled: boolean) =>
    work("pin", async () => {
      await invoke<string | null>("set_venue_pin", { enabled, customPin: null });
      if (info) await show(info);
    });

  let copyTimer: ReturnType<typeof setTimeout> | undefined;
  async function copy() {
    try {
      await navigator.clipboard.writeText(address);
      copied = true;
      clearTimeout(copyTimer);
      copyTimer = setTimeout(() => (copied = false), 2000);
    } catch {
      error = t("Alamat belum tersalin. Ketik saja alamat di atas.");
    }
  }

  const STEPS = $derived([t("Sambungkan HP atau tablet ke Wi‑Fi yang sama"), t("Arahkan kameranya ke gambar ini"), t("Pilih tugasnya di layar yang terbuka")]);
</script>

{#if asking}
  <Dialog title={t("Putuskan semua perangkat?")} submit={t("Putuskan")} submitting={t("Memutuskan…")} danger busy={busy === "stop"} {error} {onclose} oncancel={() => (asking = false)} onsubmit={stop}>
    <p class="text-sm text-zinc-200 leading-relaxed">{t("Laptop lain, tablet juri, dan layar yang tersambung akan terputus. Data event tetap aman.")}</p>
  </Dialog>
{:else}
  <Dialog title={t("Sambungkan perangkat")} width="max-w-xl" error={phase === "failed" ? "" : error} busy={busy === "start"} {onclose}>
    {#if phase === "failed"}
      <PageNote failed title={t("Alamat belum bisa dibaca")} text={error}>
        <button type="button" onclick={load} class={PRIMARY}>{t("Coba lagi")}</button>
      </PageNote>
    {:else if phase === "off"}
      <PageNote icon="M9 17h6m-3-4v4M5 4h14a1 1 0 011 1v7a1 1 0 01-1 1H5a1 1 0 01-1-1V5a1 1 0 011-1z" title={host ? t("Hanya laptop ini yang bisa dipakai") : t("Laptop utama tidak menjawab")}>
        {#if host}
          <button type="button" onclick={start} disabled={!!busy} aria-busy={busy === "start"} class="{PRIMARY} !h-12 !px-6 !text-base {busy === 'start' ? 'working' : ''}"><span class="relative">{busy === "start" ? t("Menyiapkan…") : t("Izinkan perangkat lain")}</span></button>
          {#if error && technical}
            <details class="mt-5 w-full text-sm text-zinc-300">
              <summary class="cursor-pointer hover:text-white rounded focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/40">{t("Info untuk teknisi")}</summary>
              <p class="mt-2 font-mono text-[13px] bg-black/40 rounded-xl px-3 py-2 break-words select-text text-left">{technical}</p>
            </details>
          {/if}
        {:else}
          <button type="button" onclick={load} class={PRIMARY}>{t("Coba lagi")}</button>
        {/if}
      </PageNote>
    {:else}
      <div class="relative">
        {#if phase === "loading"}
          <div out:bonesOut class="bones absolute inset-0 flex gap-6" aria-busy="true" aria-label={t("Menyiapkan alamat")}>
            <div class="bone w-56 h-56 rounded-2xl shrink-0"></div>
            <div class="flex-1 space-y-3 pt-2">{#each [1, 2, 3, 4] as n (n)}<div class="bone h-9 rounded-xl"></div>{/each}</div>
          </div>
        {/if}
        <div class="flex flex-wrap sm:flex-nowrap items-start gap-6 min-h-56 {phase === 'loading' ? 'invisible' : ''}">
          <div class="w-56 h-56 overflow-hidden rounded-2xl bg-white shrink-0 [&_svg]:w-full [&_svg]:h-full" role="img" aria-label={t("Kode QR untuk {address}", { address })}>{@html picture}</div>
          <div class="min-w-0 flex-1 min-h-56 flex flex-col gap-4">
            <ol class="space-y-2 text-[15px] text-zinc-200">
              {#each STEPS as step, i (step)}
                <li class="flex gap-3"><span class="w-6 h-6 rounded-lg bg-white/[0.1] text-sm font-bold text-white flex items-center justify-center shrink-0">{i + 1}</span>{step}</li>
              {/each}
            </ol>
            <div class="mt-auto">
              <p class="text-sm text-zinc-300">{t("Atau ketik di browser")}</p>
              <div class="mt-1.5 flex items-center gap-2">
                <p class="flex-1 min-w-0 font-mono text-[15px] font-bold text-white break-all select-text">{address}</p>
                <button type="button" onclick={copy} class={SECONDARY}>{#key copied}<span in:pop>{copied ? t("Disalin") : t("Salin")}</span>{/key}</button>
              </div>
            </div>
          </div>
        </div>
      </div>

      {#if host && phase === "on"}
        <details class="mt-5 rounded-xl border border-white/[0.1] bg-[#111215] text-sm text-zinc-300">
          <summary class="px-3.5 py-3 cursor-pointer font-semibold hover:text-white rounded-xl focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/40">{t("Info untuk teknisi")}</summary>
          <div class="px-3.5 pb-3.5 space-y-3">
            <ul class="space-y-1 select-text">
              {#each info?.available_ips ?? [] as net (net.ip)}
                <li class="flex gap-3"><span class="font-mono {net.is_default ? 'text-white font-bold' : ''}">{net.ip}:{info?.port}</span><span class="truncate text-zinc-400">{net.name}</span></li>
              {/each}
            </ul>
            <div class="flex flex-wrap items-center gap-2">
              <Switch label={pin ? t("PIN {pin}", { pin }) : t("Pakai PIN")} on={!!pin} busy={busy === "pin"} onflip={() => setPin(!pin)} />
              {#if pin}<button type="button" onclick={() => setPin(true)} disabled={!!busy} class="{SECONDARY} !h-11">{t("Ganti PIN")}</button>{/if}
              <button type="button" onclick={() => window.open(address, "_blank")} class="{SECONDARY} !h-11">{t("Buka di laptop ini")}</button>
            </div>
          </div>
        </details>
      {/if}

      <div class="mt-5 flex flex-wrap items-center gap-2">
        {#if host && phase === "on"}
          <button
            type="button"
            onclick={() => {
              error = "";
              asking = true;
            }}
            class="h-10 px-3.5 rounded-xl border border-rose-500/40 text-rose-200 hover:bg-rose-500/15 hover:text-white font-semibold text-sm transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/50">{t("Putuskan semua")}</button
          >
        {/if}
        <button type="button" data-cancel onclick={onclose} class="{PRIMARY} ml-auto">{t("Tutup")}</button>
      </div>
    {/if}
  </Dialog>
{/if}
