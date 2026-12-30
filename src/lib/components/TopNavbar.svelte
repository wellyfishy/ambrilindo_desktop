<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import type { ActiveChannel, NetworkInfo } from "$lib/types";
  import ServerStatusBadge from "$lib/components/ServerStatusBadge.svelte";
  import { isClientMode } from "$lib/api_client";
  import { backup, fileName, makeBackup } from "$lib/backup.svelte";
  import { reason } from "$lib/eventData.svelte";
  import { pop } from "$lib/motion";
  import { license, openLicensePanel } from "$lib/license.svelte";

  interface Props {
    activeChannel: ActiveChannel;
    /** Other devices may connect, or not any more. */
    onServerChange?: (running: boolean, info: NetworkInfo | null) => void;
    onShowToast?: (msg: string) => void;
  }

  let { activeChannel, onServerChange, onShowToast = () => {} }: Props = $props();

  const clientMode = isClientMode();

  /** Only surface the license pill in the top bar when it needs attention (unlicensed, invalid, or expiring soon). */
  const licenseAttention = $derived.by(() => {
    if (!license.loaded && !license.status) return null;
    const st = license.status;
    if (!st || st.state !== "active") {
      return { expired: t("Lisensi habis"), clock_tampered: t("Jam laptop salah"), invalid: t("Lisensi tidak berlaku") }[st?.state ?? ""] ?? t("Belum ada lisensi");
    }
    if (st.expiresAt) {
      const daysLeft = Math.ceil((st.expiresAt - Date.now() / 1000) / 86400);
      if (daysLeft <= 7) return daysLeft <= 0 ? t("Lisensi habis hari ini") : t("Lisensi habis {n} hari lagi", { n: daysLeft });
    }
    return null;
  });

  async function save() {
    try {
      if (await makeBackup()) onShowToast(t("Cadangan tersimpan: {path}", { path: fileName(backup.path) }));
    } catch (err) {
      onShowToast(t("Cadangan belum bisa dibuat: {err}", { err: reason(err) }));
    }
  }

  const TOOL = "h-10 px-3.5 rounded-xl border flex items-center gap-2 text-sm font-semibold whitespace-nowrap transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/50";
</script>

<header class="no-print h-14 bg-[#111216] border-b border-white/[0.08] px-5 flex items-center justify-between shadow-sm select-none shrink-0 relative z-40 font-sans">
  <!-- Left: the only title of the page (and the code of an open bagan) -->
  <div class="flex items-center space-x-3 truncate">
    {#key activeChannel.name}
      <h1 in:pop class="text-xl font-black text-white tracking-tight truncate origin-left">{activeChannel.name}</h1>
    {/key}

    {#if activeChannel.subtitle}
      <div class="hidden sm:flex items-center space-x-3 text-xs text-zinc-400 truncate border-l border-white/[0.08] pl-3 font-normal">
        <span class="truncate">{activeChannel.subtitle}</span>
      </div>
    {/if}
  </div>

  <!-- Right: Top-Right Actions (License attention, Backup & Server Status) -->
  <div class="flex items-center space-x-2 shrink-0">
    <!-- License status: only shown when unlicensed, invalid, or expiring soon -->
    {#if licenseAttention}
      <button type="button" onclick={openLicensePanel} aria-label={licenseAttention} class="{TOOL} bg-amber-500/10 hover:bg-amber-500/20 text-amber-200 border-amber-500/40">
        <svg class="w-4 h-4 shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M15 7a2 2 0 012 2m4 0a6 6 0 01-7.743 5.743L11 17H9v2H7v2H4a1 1 0 01-1-1v-2.586a1 1 0 01.293-.707l5.964-5.964A6 6 0 1121 9z" /></svg>
        <span class="hidden lg:inline">{licenseAttention}</span>
      </button>
    {/if}

    <!-- The database is on the main computer, so only that one can copy it -->
    {#if !clientMode}
      <button type="button" onclick={save} disabled={!!backup.busy} aria-busy={backup.busy === "here"} aria-label={t("Cadangkan")} class="{TOOL} bg-white/[0.04] hover:bg-white/[0.08] text-zinc-200 hover:text-white border-white/[0.1] disabled:opacity-60">
        <svg class="w-4 h-4 shrink-0 text-emerald-300" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M9 12l2 2 4-4m6 1c0 5-3.6 8.7-9 10-5.4-1.3-9-5-9-10V6l9-3 9 3v5z" /></svg>
        <span class="hidden md:inline">{backup.busy === "here" ? t("Mencadangkan…") : t("Cadangkan")}</span>
      </button>
    {/if}

    <ServerStatusBadge onchange={onServerChange} />
  </div>
</header>
