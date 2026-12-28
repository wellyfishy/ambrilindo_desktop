<script lang="ts">
  import Dialog, { FIELD, LABEL } from "./Dialog.svelte";
  import { PRIMARY, SECONDARY } from "./ListPage.svelte";
  import { pop } from "$lib/motion";
  import { invoke, isClientMode } from "$lib/api_client";
  import {
    license,
    loadLicense,
    hasModule,
    errorText,
    MODULE_LABELS,
    type LicenseModule,
    type LicenseStatus,
  } from "$lib/license.svelte";

  interface Props {
    onShowToast?: (msg: string) => void;
  }
  let { onShowToast = () => {} }: Props = $props();

  let keyInput = $state("");
  let busy = $state<"" | "activate" | "refresh" | "deactivate">("");
  let error = $state<string | null>(null);
  let confirmRelease = $state(false);

  const clientMode = $derived(isClientMode());
  const st = $derived(license.status);
  const modules: LicenseModule[] = ["kata", "kumite", "drawing"];

  const expiryBanner = $derived.by(() => {
    if (!st?.expiresAt) return null;
    const nowSec = Math.floor(Date.now() / 1000);
    const diffSecs = st.expiresAt - nowSec;
    if (st.state === "active" && diffSecs > 0 && diffSecs <= 7 * 86_400) {
      const days = Math.ceil(diffSecs / 86_400);
      return {
        kind: days <= 3 ? "urgent" : "warn",
        text: `Lisensi habis ${days} hari lagi. Perpanjang sebelum ${fmtDate(st.expiresAt)}.`,
      };
    }
    if (st.state === "expired" && diffSecs <= 0 && -diffSecs <= 48 * 3600) {
      const hrsLeft = Math.max(1, Math.ceil((48 * 3600 + diffSecs) / 3600));
      return {
        kind: "grace",
        text: `Skor kata dan kumite masih bisa dipakai ${hrsLeft} jam lagi. Drawing dan kirim ke web sudah terkunci.`,
      };
    }
    return null;
  });

  const STATE: Record<string, { text: string; cls: string }> = {
    active: { text: "Aktif", cls: "bg-emerald-500/15 text-emerald-200" },
    expired: { text: "Habis", cls: "bg-amber-500/15 text-amber-200" },
    invalid: { text: "Tidak berlaku", cls: "bg-rose-500/15 text-rose-200" },
    clock_tampered: { text: "Jam laptop salah", cls: "bg-rose-500/15 text-rose-200" },
    none: { text: "Belum aktif", cls: "bg-white/[0.08] text-zinc-200" },
  };
  const badge = $derived(STATE[st?.state ?? "none"] ?? STATE.none);
  const hasSavedKey = $derived(!!st?.key);

  function fmtDate(epoch: number | null | undefined): string {
    if (!epoch) return "Selamanya";
    return new Date(epoch * 1000).toLocaleDateString("id-ID", { day: "2-digit", month: "short", year: "numeric" });
  }
  function daysLeft(epoch: number | null | undefined): string {
    if (!epoch) return "";
    const d = Math.ceil((epoch * 1000 - Date.now()) / 86_400_000);
    if (d < 0) return `lewat ${-d} hari`;
    if (d === 0) return "hari terakhir";
    return `${d} hari lagi`;
  }
  function fmtDateTime(epoch: number | null | undefined): string {
    if (!epoch) return "-";
    return new Date(epoch * 1000).toLocaleString("id-ID", { day: "2-digit", month: "short", year: "numeric", hour: "2-digit", minute: "2-digit" });
  }

  async function run(kind: "activate" | "refresh" | "deactivate") {
    if (busy) return;
    error = null;
    busy = kind;
    try {
      let res: LicenseStatus;
      if (kind === "activate") {
        res = await invoke<LicenseStatus>("activate_license", { key: keyInput });
        keyInput = "";
        onShowToast("Lisensi aktif di laptop ini");
      } else if (kind === "refresh") {
        res = await invoke<LicenseStatus>("refresh_license");
        onShowToast("Lisensi diperbarui");
      } else {
        res = await invoke<LicenseStatus>("deactivate_license");
        confirmRelease = false;
        onShowToast("Lisensi dilepas dari laptop ini");
      }
      license.status = res;
    } catch (err) {
      error = errorText(err);
      await loadLicense();
    } finally {
      busy = "";
    }
  }

  function close() {
    license.panelOpen = false;
    error = null;
    confirmRelease = false;
  }
</script>

{#if license.panelOpen && confirmRelease}
  <Dialog title="Lepas lisensi dari laptop ini?" submit="Lepas" submitting="Melepas…" danger busy={busy === "deactivate"} error={error ?? ""} onclose={close} oncancel={() => (confirmRelease = false)} onsubmit={() => run("deactivate")}>
    <p class="text-sm text-zinc-200 leading-relaxed">Kata, kumite, dan drawing terkunci di laptop ini sampai lisensi diaktifkan lagi. Data event tetap ada.</p>
  </Dialog>
{:else if license.panelOpen}
  <Dialog title="Lisensi" width="max-w-lg" error={error ?? ""} busy={busy !== ""} onclose={close} onsubmit={() => keyInput.trim() && !clientMode && st?.state !== "active" && run("activate")}>
    {#snippet aside()}
      {#key badge.text}<span in:pop class="mr-auto px-2.5 py-1 rounded-lg text-[13px] font-semibold whitespace-nowrap {badge.cls}">{badge.text}</span>{/key}
    {/snippet}

    <div class="space-y-4">
      <ul class="grid grid-cols-3 gap-2">
        {#each modules as m (m)}
          {@const on = hasModule(m, st)}
          <li class="rounded-xl border px-3.5 py-3 {on ? 'border-emerald-500/40 bg-emerald-500/10' : 'border-white/[0.1] bg-[#111215]'}">
            <span class="flex items-center gap-2 text-[15px] font-bold text-white">
              {#if on}
                <svg class="w-4 h-4 text-emerald-300" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M5 13l4 4L19 7" /></svg>
              {:else}
                <svg class="w-4 h-4 text-zinc-400" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><rect x="5" y="11" width="14" height="10" rx="2" /><path d="M8 11V7a4 4 0 018 0v4" /></svg>
              {/if}
              {MODULE_LABELS[m].replace("Ambrilindo ", "")}
            </span>
            <span class="block mt-0.5 text-[13px] {on ? 'text-emerald-200' : 'text-zinc-300'}">{on ? "Terbuka" : "Terkunci"}</span>
          </li>
        {/each}
      </ul>

      {#if expiryBanner}
        <p role="status" class="text-sm rounded-xl px-3.5 py-3 border {expiryBanner.kind === 'urgent' ? 'text-rose-200 bg-rose-500/10 border-rose-500/30' : 'text-amber-200 bg-amber-500/10 border-amber-500/30'}">{expiryBanner.text}</p>
      {/if}
      {#if st?.message && st.state !== "active"}
        <p role="status" class="text-sm text-amber-200 bg-amber-500/10 border border-amber-500/30 rounded-xl px-3.5 py-3 select-text">{st.message}</p>
      {/if}

      {#if st?.buyer}
        <dl class="grid grid-cols-[auto_1fr] gap-x-5 gap-y-1.5 text-sm select-text">
          <dt class="text-zinc-400">Atas nama</dt>
          <dd class="text-white font-semibold">{st.buyer}{st.org ? `, ${st.org}` : ""}</dd>
          <dt class="text-zinc-400">Berlaku sampai</dt>
          <dd>{fmtDate(st.expiresAt)}{st.expiresAt ? ` (${daysLeft(st.expiresAt)})` : ""}</dd>
        </dl>
      {/if}

      {#if clientMode}
        <p class="text-sm text-zinc-200">Lisensi diatur dari laptop utama.</p>
      {:else if st?.state !== "active"}
        <div>
          <label for="license-key" class={LABEL}>Kode lisensi (perlu internet)</label>
          <div class="flex gap-2">
            <input id="license-key" data-first type="text" bind:value={keyInput} placeholder="AMBR-XXXXX-XXXXX-XXXXX-XXXXX" autocomplete="off" spellcheck="false" class="{FIELD} min-w-0 flex-1 font-mono uppercase" />
            <button type="submit" disabled={!keyInput.trim() || busy !== ""} class="{PRIMARY} !h-11">{busy === "activate" ? "Mengaktifkan…" : "Aktifkan"}</button>
          </div>
        </div>
      {/if}

      {#if st?.buyer}
        <details class="rounded-xl border border-white/[0.1] bg-[#111215] text-sm text-zinc-300">
          <summary class="px-3.5 py-3 cursor-pointer font-semibold hover:text-white rounded-xl focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/40">Info untuk teknisi</summary>
          <dl class="px-3.5 pb-3.5 grid grid-cols-[auto_1fr] gap-x-5 gap-y-1.5 select-text">
            <dt class="text-zinc-400">Kode</dt>
            <dd class="font-mono break-all">{st.key ?? `…${st.keyHint}`}</dd>
            <dt class="text-zinc-400">Boleh dipakai di</dt>
            <dd>{st.maxDevices} laptop</dd>
            <dt class="text-zinc-400">Laptop ini</dt>
            <dd class="break-all">{st.deviceName}</dd>
            <dt class="text-zinc-400">Terakhir diperiksa</dt>
            <dd>{fmtDateTime(st.lastCheckedAt)}</dd>
          </dl>
        </details>
      {/if}

      <div class="flex flex-wrap items-center gap-2">
        {#if hasSavedKey && !clientMode}
          <button type="button" onclick={() => { error = null; confirmRelease = true; }} disabled={busy !== ""} class={SECONDARY}>Lepas dari laptop ini</button>
          <button type="button" onclick={() => run("refresh")} disabled={busy !== ""} class={SECONDARY}>{busy === "refresh" ? "Memperbarui…" : "Perbarui"}</button>
        {/if}
        <button type="button" data-cancel onclick={close} disabled={busy !== ""} class="{st?.state === 'active' ? PRIMARY : SECONDARY} ml-auto">Tutup</button>
      </div>
    </div>
  </Dialog>
{/if}
