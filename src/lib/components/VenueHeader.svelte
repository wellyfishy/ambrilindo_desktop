<!--
  Top bar of every arena screen (jury, VR, coach, LO, tatami manager, chief referee, call room):
  leave, whose screen it is, the connection in words when it is not fine, then the buttons.
-->
<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import type { Snippet } from "svelte";
  import PortalExitButton from "./PortalExitButton.svelte";

  interface Props {
    role: string;
    tatami?: number | null;
    /** "backup": the live line is down, the page asks the host every few seconds */
    status: "live" | "backup" | "connecting" | "offline";
    /** question of "Keluar", with an optional warning */
    exitTitle?: string;
    exitWarning?: string | null;
    /** the bout on the control panel, in one line below the bar */
    match?: string;
    onRefresh?: () => void;
    refreshing?: boolean;
    fullscreen?: boolean;
    /** buttons of this screen, before refresh */
    children?: Snippet;
  }
  let {
    role,
    tatami = null,
    status,
    exitTitle,
    exitWarning = null,
    match = "",
    onRefresh,
    refreshing = false,
    fullscreen = false,
    children,
  }: Props = $props();

  let online = $derived(status === "live" || status === "backup");
  let word = $derived(online ? t("Tersambung") : status === "connecting" ? t("Menyambung…") : t("Terputus"));

  function toggleFullscreen() {
    if (!document.fullscreenElement) document.documentElement.requestFullscreen?.().catch(() => {});
    else document.exitFullscreen?.().catch(() => {});
  }
</script>

<header class="sticky top-0 z-30 shrink-0 bg-[#14161b] border-b border-white/10">
  <div class="px-3 sm:px-4 py-2 flex items-center gap-2 sm:gap-3">
    <PortalExitButton title={exitTitle ?? t("Keluar dari {role}?", { role })} warning={exitWarning} compact={!!children} />
    <div class="min-w-0 flex-1">
      <div class="text-[15px] leading-5 font-black text-white truncate">{role}</div>
      <div class="flex items-center gap-1.5 text-[13px] leading-4 font-semibold min-w-0" role="status">
        <span class="w-2 h-2 rounded-full shrink-0 {online ? 'bg-emerald-400' : status === 'connecting' ? 'bg-amber-300 animate-pulse' : 'bg-rose-400'}"></span>
        <span class="truncate {online ? 'text-zinc-300' : status === 'connecting' ? 'text-amber-300' : 'text-rose-300'}">
          {tatami ? t("Tatami {number}", { number: tatami }) : ""}{tatami && !online ? " · " : ""}{tatami && online ? "" : word}
        </span>
      </div>
    </div>
    {@render children?.()}
    {#if onRefresh}
      <button
        type="button"
        onclick={onRefresh}
        aria-label={t("Muat ulang")}
        title={t("Muat ulang")}
        class="w-11 h-11 shrink-0 rounded-xl bg-white/[0.06] hover:bg-white/[0.12] active:scale-95 border border-white/10 text-zinc-300 hover:text-white flex items-center justify-center transition cursor-pointer"
      >
        <svg class="w-5 h-5 {refreshing ? 'animate-spin motion-reduce:animate-none' : ''}" fill="none" stroke="currentColor" viewBox="0 0 24 24" aria-hidden="true">
          <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M4 4v5h.582m15.356 2A8.001 8.001 0 004.582 9m0 0H9m11 11v-5h-.581m0 0a8.003 8.003 0 01-15.357-2m15.357 2H15" />
        </svg>
      </button>
    {/if}
    {#if fullscreen}
      <button
        type="button"
        onclick={toggleFullscreen}
        aria-label={t("Layar penuh")}
        title={t("Layar penuh")}
        class="hidden sm:flex w-11 h-11 shrink-0 rounded-xl bg-white/[0.06] hover:bg-white/[0.12] active:scale-95 border border-white/10 text-zinc-300 hover:text-white items-center justify-center transition cursor-pointer"
      >
        <svg class="w-5 h-5" fill="none" stroke="currentColor" viewBox="0 0 24 24" aria-hidden="true">
          <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M4 8V4h4M20 8V4h-4M4 16v4h4M20 16v4h-4" />
        </svg>
      </button>
    {/if}
  </div>
  {#if match}
    <div class="px-3 sm:px-4 py-1.5 bg-[#111317] border-t border-white/[0.06] text-[13px] leading-5 font-bold text-zinc-200 truncate">{match}</div>
  {/if}
</header>
