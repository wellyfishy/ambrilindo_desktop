<script lang="ts">
  import { tick, untrack } from "svelte";
  import { invoke } from "$lib/api_client";
  import { license, openLicensePanel } from "$lib/license.svelte";
  import { hostIpOf, hostUrlFrom, lastHostEvent, readHostIp, readLastSession, saveHostIp } from "$lib/lastSession";
  import ConfirmModal from "$lib/components/ConfirmModal.svelte";
  import type { DatabaseSummary, EventItem, FoundHost, NetworkInterfaceInfo } from "$lib/types";

  interface Props {
    currentDb: DatabaseSummary | null;
    /** The database lookup at startup (or after leaving another laptop) has finished. */
    ready: boolean;
    isServerRunning: boolean;
    isStarting: boolean;
    /** The event that is open while the server runs. */
    currentEvent: EventItem | null;
    onOpenHere: (eventId?: number) => void;
    /** Resolves to a message for the operator, or null once joined. */
    onJoin: (url: string, last?: { eventId?: number; eventName?: string }) => Promise<string | null>;
    onCreateEvent: () => void;
    onPickDatabase: () => void;
    onStopServer: () => Promise<void>;
    onHostIpChange: () => void;
  }

  let {
    currentDb,
    ready,
    isServerRunning,
    isStarting,
    currentEvent,
    onOpenHere,
    onJoin,
    onCreateEvent,
    onPickDatabase,
    onStopServer,
    onHostIpChange,
  }: Props = $props();

  const lastSession = readLastSession();
  const NO_NAME = "Turnamen tanpa nama";

  type View = "home" | "open" | "join";
  let view = $state<View>("home");
  let heading = $state<HTMLHeadingElement | null>(null);

  async function show(next: View) {
    view = next;
    joinError = null;
    await tick();
    heading?.focus();
  }

  // ---------------------------------------------------------------------------
  // Continue with one click
  // ---------------------------------------------------------------------------
  let lastEvent = $derived(lastHostEvent(lastSession, currentDb));
  let resume = $derived.by(() => {
    if (isServerRunning) {
      return { label: currentEvent ? `Kembali ke ${currentEvent.nama_event || NO_NAME}` : "Kembali ke turnamen", kind: "host" as const };
    }
    if (lastSession?.mode === "client" && lastSession.hostUrl && lastSession.eventName) {
      return { label: `Gabung lagi ke ${lastSession.eventName}`, kind: "client" as const };
    }
    if (lastEvent) return { label: `Lanjutkan ${lastEvent.nama_event || NO_NAME}`, kind: "host" as const };
    // Keep the button in place while the database is still being opened.
    if (!ready && lastSession?.mode === "host" && lastSession.eventName) {
      return { label: `Lanjutkan ${lastSession.eventName}`, kind: "host" as const };
    }
    return null;
  });

  async function handleResume() {
    if (!resume) return;
    if (resume.kind === "host") {
      onOpenHere(isServerRunning ? currentEvent?.id : lastEvent?.id);
      return;
    }
    await join(lastSession!.hostUrl!, { eventId: lastSession!.eventId, eventName: lastSession!.eventName });
    // The main laptop may have a new address today: look for it.
    if (joinError) {
      const message = joinError;
      await show("join");
      joinError = message;
    }
  }

  // ---------------------------------------------------------------------------
  // Join another laptop
  // ---------------------------------------------------------------------------
  let hosts = $state<FoundHost[]>([]);
  let hasSearched = $state(false);
  let joiningUrl = $state<string | null>(null);
  let joinError = $state<string | null>(null);
  let typing = $state(false);
  let typedAddress = $state("");
  let addressInput = $state<HTMLInputElement | null>(null);
  let busy = $derived(isStarting || joiningUrl !== null);

  const SEARCH_AGAIN_MS = 4000;
  $effect(() => {
    if (view !== "join") return;
    hosts = [];
    hasSearched = false;
    let stopped = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let missedOnce = new Set<string>();
    const hints = lastSession?.hostUrl ? [hostIpOf(lastSession.hostUrl)] : [];

    async function search() {
      // While joining, commands already go to the other laptop: keep the list as it is.
      if (joiningUrl) {
        timer = setTimeout(search, SEARCH_AGAIN_MS);
        return;
      }
      let found: FoundHost[] = [];
      try {
        found = await invoke<FoundHost[]>("find_arena_hosts", { hints });
      } catch (e) {
        console.warn("Pencarian laptop utama gagal:", e);
      }
      if (stopped) return;
      if (joiningUrl) {
        timer = setTimeout(search, SEARCH_AGAIN_MS);
        return;
      }
      // One missed answer on busy Wi-Fi must not make a laptop vanish from the list.
      const missing = hosts.filter((h) => !found.some((f) => f.ip === h.ip));
      hosts = [...found, ...missing.filter((h) => !missedOnce.has(h.ip))];
      missedOnce = new Set(missing.map((h) => h.ip));
      hasSearched = true;
      timer = setTimeout(search, SEARCH_AGAIN_MS);
    }
    // Only `view` starts a new search; joining changes the connection state that invoke reads.
    untrack(() => void search());
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  });

  async function join(url: string, last?: { eventId?: number; eventName?: string }) {
    if (busy) return;
    joiningUrl = url;
    joinError = null;
    try {
      joinError = await onJoin(url, last);
    } finally {
      joiningUrl = null;
    }
  }

  async function showTyping() {
    typing = true;
    await tick();
    addressInput?.focus();
  }

  function joinTyped(e: SubmitEvent) {
    e.preventDefault();
    const url = hostUrlFrom(typedAddress);
    if (!url) {
      joinError = "Ketik dulu alamat laptop utama.";
      addressInput?.focus();
      return;
    }
    void join(url);
  }

  // ---------------------------------------------------------------------------
  // Disconnect everyone
  // ---------------------------------------------------------------------------
  let confirmStop = $state(false);
  let isStopping = $state(false);
  async function stopServer() {
    isStopping = true;
    try {
      await onStopServer();
    } finally {
      isStopping = false;
      confirmStop = false;
    }
  }

  // ---------------------------------------------------------------------------
  // Settings (for technicians)
  // ---------------------------------------------------------------------------
  let settingsOpen = $state(false);
  let settingsClose = $state<HTMLButtonElement | null>(null);
  let settingsOpener = $state<HTMLButtonElement | null>(null);
  let addresses = $state<NetworkInterfaceInfo[]>([]);
  let hostIp = $state<string | null>(readHostIp());
  let licenseActive = $derived(license.status?.state === "active");

  async function openSettings() {
    settingsOpen = true;
    await tick();
    settingsClose?.focus();
    try {
      addresses = await invoke<NetworkInterfaceInfo[]>("get_available_ips");
    } catch {
      addresses = [];
    }
    if (hostIp && !addresses.some((a) => a.ip === hostIp)) hostIp = null;
  }

  function closeSettings() {
    settingsOpen = false;
    settingsOpener?.focus();
  }

  function chooseHostIp(ip: string | null) {
    hostIp = ip;
    saveHostIp(ip);
    onHostIpChange();
  }

  function onKeydown(e: KeyboardEvent) {
    if (e.key !== "Escape" || confirmStop || e.defaultPrevented) return;
    if (settingsOpen) closeSettings();
  }

  const FOCUS = "focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/50";
  const ROW = `w-full min-h-16 px-5 py-3 rounded-2xl bg-[#181a20] hover:bg-[#1f222a] border border-white/[0.12] hover:border-white/30 text-left text-base font-bold text-white transition cursor-pointer disabled:opacity-50 disabled:cursor-default flex items-center justify-between gap-4 ${FOCUS}`;
</script>

<svelte:window onkeydown={onKeydown} />

{#snippet arrow()}
  <svg class="w-6 h-6 shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M13 7l5 5m0 0l-5 5m5-5H6" /></svg>
{/snippet}

{#snippet spinner(size: string)}
  <svg class="{size} shrink-0 animate-spin" viewBox="0 0 24 24" fill="none" aria-hidden="true"><circle class="opacity-25" cx="12" cy="12" r="10" stroke="currentColor" stroke-width="4" /><path class="opacity-75" fill="currentColor" d="M4 12a8 8 0 018-8v8H4z" /></svg>
{/snippet}

{#snippet stepHeader(title: string)}
  <button
    type="button"
    onclick={() => show("home")}
    disabled={busy}
    class="h-11 -ml-3 px-3 rounded-xl text-sm font-semibold text-zinc-300 hover:text-white hover:bg-white/[0.06] transition cursor-pointer disabled:opacity-50 inline-flex items-center gap-2 {FOCUS}"
  >
    <svg class="w-5 h-5" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M11 17l-5-5m0 0l5-5m-5 5h12" /></svg>
    Kembali
  </button>
  <h2 bind:this={heading} tabindex="-1" class="mt-3 mb-5 text-2xl font-black text-white tracking-tight outline-none">{title}</h2>
{/snippet}

<div class="landing h-full w-full min-h-screen flex flex-col select-none bg-[#14161b] text-zinc-200 overflow-y-auto font-sans">
  <header class="w-full max-w-5xl mx-auto px-6 pt-6 pb-5 flex flex-wrap items-center justify-between gap-4 border-b border-white/[0.08]">
    <div class="flex items-center gap-3">
      <img src="/img/ambrilindo-mark.png" alt="" class="w-10 h-10 object-contain shrink-0" />
      <h1 class="text-lg font-black text-white tracking-tight">AMBRILINDO KARATE SYSTEM</h1>
    </div>

    <div class="flex flex-wrap items-center gap-2">
      <button
        type="button"
        onclick={openLicensePanel}
        class="h-11 px-3.5 rounded-xl border flex items-center gap-2 text-sm font-semibold transition cursor-pointer {FOCUS} {licenseActive
          ? 'bg-emerald-500/[0.08] border-emerald-500/30 text-emerald-200 hover:bg-emerald-500/[0.14]'
          : 'bg-amber-500/[0.08] border-amber-500/30 text-amber-200 hover:bg-amber-500/[0.14]'}"
      >
        {#if licenseActive}
          <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M5 13l4 4L19 7" /></svg>
          Lisensi aktif
        {:else}
          <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><rect x="5" y="11" width="14" height="10" rx="2" /><path d="M8 11V7a4 4 0 018 0v4" /></svg>
          Aktivasi lisensi
        {/if}
      </button>
      <button
        type="button"
        bind:this={settingsOpener}
        onclick={openSettings}
        class="h-11 px-3.5 rounded-xl border border-white/[0.1] bg-white/[0.04] hover:bg-white/[0.08] text-zinc-200 flex items-center gap-2 text-sm font-semibold transition cursor-pointer {FOCUS}"
      >
        <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" d="M4 7h10M18 7h2M4 17h2M10 17h10" /><circle cx="16" cy="7" r="2" /><circle cx="8" cy="17" r="2" /></svg>
        Pengaturan
      </button>
    </div>
  </header>

  <main class="w-full max-w-3xl mx-auto px-6 py-10 flex-1 flex flex-col {view === 'home' ? 'justify-center' : ''}">
    {#if view === "home"}
      {#if resume}
        <button
          type="button"
          onclick={handleResume}
          disabled={!ready || busy}
          class="w-full min-h-24 px-7 py-5 rounded-2xl bg-white hover:bg-zinc-200 text-black text-left text-2xl font-black tracking-tight leading-snug shadow-lg transition active:scale-[0.995] cursor-pointer disabled:opacity-60 disabled:cursor-default flex items-center justify-between gap-5 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/70 focus-visible:ring-offset-4 focus-visible:ring-offset-[#14161b]"
        >
          <span class="min-w-0 line-clamp-3 break-words">{resume.label}</span>
          {#if busy}{@render spinner("w-6 h-6")}{:else}{@render arrow()}{/if}
        </button>
      {/if}

      {#if isServerRunning}
        <div class="mt-3 flex flex-wrap items-center justify-between gap-3">
          <p class="text-sm font-semibold text-emerald-300 flex items-center gap-2 pl-1" role="status">
            <span class="w-2 h-2 rounded-full bg-emerald-400" aria-hidden="true"></span>
            Turnamen sedang berjalan di laptop ini
          </p>
          <button
            type="button"
            onclick={() => (confirmStop = true)}
            class="h-11 px-4 rounded-xl text-sm font-semibold text-rose-300 hover:text-rose-200 hover:bg-rose-500/10 transition cursor-pointer {FOCUS}"
          >
            Putuskan semua perangkat
          </button>
        </div>
      {/if}

      <div class="grid grid-cols-1 sm:grid-cols-2 gap-4 {resume ? 'mt-6' : ''}">
        <button
          type="button"
          onclick={() => show("open")}
          disabled={!ready || busy}
          class="min-h-40 p-6 rounded-2xl bg-[#181a20] hover:bg-[#1f222a] border border-white/[0.12] hover:border-white/30 text-left transition cursor-pointer disabled:opacity-50 disabled:cursor-default flex flex-col justify-between gap-6 {FOCUS}"
        >
          <svg class="w-9 h-9 text-white" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="1.75" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M8 21h8M12 17v4M7 4h10v5a5 5 0 01-10 0V4zM7 6H4v1a3 3 0 003 3M17 6h3v1a3 3 0 01-3 3" /></svg>
          <span class="text-lg font-bold text-white leading-snug">Buka turnamen di laptop ini</span>
        </button>
        <button
          type="button"
          onclick={() => show("join")}
          disabled={busy}
          class="min-h-40 p-6 rounded-2xl bg-[#181a20] hover:bg-[#1f222a] border border-white/[0.12] hover:border-white/30 text-left transition cursor-pointer disabled:opacity-50 disabled:cursor-default flex flex-col justify-between gap-6 {FOCUS}"
        >
          <svg class="w-9 h-9 text-white" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="1.75" aria-hidden="true"><rect x="2" y="4" width="12" height="8" rx="1.5" /><path stroke-linecap="round" stroke-linejoin="round" d="M1 15h8M12 19h11M14 16.5V12.5A1.5 1.5 0 0115.5 11h5a1.5 1.5 0 011.5 1.5v4" /></svg>
          <span class="text-lg font-bold text-white leading-snug">Gabung ke laptop lain</span>
        </button>
      </div>
    {:else if view === "open"}
      {@render stepHeader("Pilih turnamen")}

      {#if currentDb}
        <button type="button" onclick={onCreateEvent} disabled={busy} class="{ROW} border-dashed">
          Buat turnamen baru
          <svg class="w-6 h-6 shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" d="M12 5v14M5 12h14" /></svg>
        </button>
        <ul class="mt-3 space-y-3">
          {#each currentDb.events as event (event.id)}
            <li>
              <button type="button" onclick={() => onOpenHere(event.id)} disabled={busy} class={ROW}>
                <span class="min-w-0 break-words">{event.nama_event || NO_NAME}</span>
                {@render arrow()}
              </button>
            </li>
          {/each}
        </ul>
      {:else}
        <p class="text-base text-zinc-200" role="alert">Data turnamen tidak ditemukan di laptop ini.</p>
        <button
          type="button"
          onclick={onPickDatabase}
          class="mt-5 self-start h-12 px-6 bg-white text-black hover:bg-zinc-200 font-bold text-base rounded-xl shadow-md transition cursor-pointer {FOCUS}"
        >
          Cari file data
        </button>
      {/if}
    {:else}
      {@render stepHeader("Pilih laptop utama")}

      {#if joinError}
        <p role="alert" class="mb-4 text-base text-rose-200 bg-rose-500/10 border border-rose-500/30 rounded-2xl px-5 py-3.5">{joinError}</p>
      {/if}

      <ul class="space-y-3" aria-label="Laptop utama yang ditemukan">
        {#each hosts as host (host.ip)}
          <li>
            <button type="button" onclick={() => join(host.url)} disabled={busy} class={ROW}>
              <span class="min-w-0 break-words">{host.event_name || host.device_name || `Laptop utama (${host.ip})`}</span>
              <span class="flex items-center gap-4 shrink-0">
                <!-- Two laptops can show the same event: the computer name tells them apart -->
                {#if hosts.length > 1 && host.event_name}
                  <span class="text-sm font-semibold text-zinc-400">{host.device_name || host.ip}</span>
                {/if}
                <span class="h-10 px-5 rounded-xl bg-white text-black text-sm font-bold flex items-center gap-2">
                  {#if joiningUrl === host.url}{@render spinner("w-4 h-4")}{/if}
                  Gabung
                </span>
              </span>
            </button>
          </li>
        {/each}
      </ul>

      {#if hosts.length === 0}
        <p class="text-base text-zinc-200 flex items-center gap-3" role="status">
          {@render spinner("w-5 h-5")}
          {hasSearched ? "Belum ketemu, masih mencari…" : "Mencari laptop utama…"}
        </p>
        {#if hasSearched}
          <ol class="mt-5 space-y-2 text-base text-zinc-200 list-decimal list-inside">
            <li>Nyalakan laptop utama dan buka turnamennya.</li>
            <li>Sambungkan kedua laptop ke Wi-Fi yang sama.</li>
          </ol>
        {/if}
      {/if}

      {#if typing}
        <form class="mt-8" onsubmit={joinTyped}>
          <label for="host-address" class="block text-base font-bold text-white mb-2">Alamat laptop utama</label>
          <div class="flex gap-3">
            <input
              id="host-address"
              type="text"
              inputmode="decimal"
              autocomplete="off"
              spellcheck="false"
              bind:this={addressInput}
              bind:value={typedAddress}
              oninput={() => (joinError = null)}
              placeholder="192.168.1.5"
              aria-describedby="host-address-hint"
              class="flex-1 min-w-0 h-12 bg-[#181a20] border border-white/[0.16] focus:border-white text-white text-base font-mono px-4 rounded-xl outline-none transition select-text"
            />
            <button
              type="submit"
              disabled={busy}
              class="h-12 px-6 bg-white text-black hover:bg-zinc-200 font-bold text-base rounded-xl shadow-md transition cursor-pointer disabled:opacity-50 shrink-0 {FOCUS}"
            >
              {joiningUrl ? "Menyambung…" : "Gabung"}
            </button>
          </div>
          <p id="host-address-hint" class="mt-3 text-sm text-zinc-300">
            Di laptop utama, tekan tombol QR di kiri bawah. Alamatnya tertulis di bawah gambar QR.
          </p>
        </form>
      {:else if hasSearched}
        <button
          type="button"
          onclick={showTyping}
          class="mt-6 self-start h-11 -ml-3 px-3 rounded-xl text-sm font-semibold text-zinc-300 hover:text-white hover:bg-white/[0.06] underline underline-offset-4 transition cursor-pointer {FOCUS}"
        >
          Ketik alamat sendiri
        </button>
      {/if}
    {/if}
  </main>
</div>

<ConfirmModal
  open={confirmStop}
  title="Putuskan semua perangkat?"
  message="Laptop lain, tablet juri, dan layar yang tersambung akan terputus. Data turnamen tetap aman."
  confirmText="Putuskan"
  isLoading={isStopping}
  onConfirm={stopServer}
  onCancel={() => (confirmStop = false)}
/>

{#if settingsOpen}
  <div
    class="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/70 backdrop-blur-xs select-none font-sans"
    role="presentation"
    onclick={(e) => e.target === e.currentTarget && closeSettings()}
  >
    <div class="w-full max-w-lg max-h-full overflow-y-auto bg-[#181a20] border border-white/10 rounded-2xl p-6 shadow-2xl" role="dialog" aria-modal="true" aria-labelledby="settings-title">
      <div class="flex items-center justify-between gap-3">
        <h2 id="settings-title" class="text-lg font-black text-white tracking-tight">Pengaturan</h2>
        <button
          type="button"
          bind:this={settingsClose}
          onclick={closeSettings}
          aria-label="Tutup pengaturan"
          class="w-11 h-11 -mr-2 rounded-xl text-zinc-400 hover:text-white hover:bg-white/[0.06] flex items-center justify-center transition cursor-pointer {FOCUS}"
        >
          <svg class="w-5 h-5" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" d="M6 6l12 12M18 6L6 18" /></svg>
        </button>
      </div>

      <h3 class="mt-4 text-sm font-bold text-white">File data turnamen</h3>
      <div class="mt-2 flex items-center gap-3">
        <p class="flex-1 min-w-0 text-sm font-mono text-zinc-300 break-all select-text">
          {currentDb ? currentDb.db_path.replace(/^\\\\\?\\/, "") : "Belum ada file yang dibuka"}
        </p>
        <button
          type="button"
          onclick={onPickDatabase}
          class="h-11 px-4 bg-white/[0.04] hover:bg-white/[0.08] text-zinc-200 border border-white/[0.1] font-semibold text-sm rounded-xl transition cursor-pointer shrink-0 {FOCUS}"
        >
          {currentDb ? "Ganti file" : "Pilih file"}
        </button>
      </div>

      <h3 id="qr-address" class="mt-6 text-sm font-bold text-white">Alamat di kode QR</h3>
      <div role="radiogroup" aria-labelledby="qr-address" class="mt-2 space-y-2">
        {#each [null, ...addresses] as item (item?.ip ?? "auto")}
          {@const selected = hostIp === (item?.ip ?? null)}
          <label class="w-full min-h-11 px-4 py-2 rounded-xl border flex items-center gap-3 text-sm cursor-pointer transition has-[:focus-visible]:ring-2 has-[:focus-visible]:ring-white/50 {selected ? 'bg-white/[0.08] border-white/40' : 'bg-[#14161b] hover:bg-white/[0.04] border-white/[0.08]'}">
            <input type="radio" name="host-ip" checked={selected} onchange={() => chooseHostIp(item?.ip ?? null)} class="w-4 h-4 accent-white shrink-0" />
            {#if item}
              <span class="font-mono font-semibold text-zinc-100">{item.ip}</span>
              <span class="ml-auto min-w-0 truncate text-zinc-400">{item.name}</span>
            {:else}
              <span class="font-semibold text-zinc-100">Otomatis</span>
            {/if}
          </label>
        {/each}
      </div>

      <p class="mt-6 text-sm text-zinc-400">Ambrilindo Desktop v3.0</p>
    </div>
  </div>
{/if}

<style>
  @media (prefers-reduced-motion: reduce) {
    .landing :global(.animate-spin) {
      animation: none;
    }
  }
</style>
