<script lang="ts">
  import { tick, untrack } from "svelte";
  import { invoke } from "$lib/api_client";
  import { LANGUAGE_LABEL, LANGUAGES, language, setLanguage, t, type Language } from "$lib/i18n.svelte";
  import { license, openLicensePanel } from "$lib/license.svelte";
  import { hostIpOf, hostUrlFrom, lastHostEvent, readHostIp, readLastSession, saveHostIp } from "$lib/lastSession";
  import { eventStatus } from "$lib/eventStatus";
  import { dim, growIn, growOut, morphPage } from "$lib/motion";
  import Dialog from "$lib/components/Dialog.svelte";
  import Segmented from "$lib/components/Segmented.svelte";
  import type { DatabaseSummary, EventItem, EventOverview, FoundHost, NetworkInterfaceInfo, TatamiItem } from "$lib/types";

  interface Props {
    currentDb: DatabaseSummary | null;
    /** The database lookup at startup (or after leaving another laptop) has finished. */
    ready: boolean;
    isServerRunning: boolean;
    isStarting: boolean;
    /** The event that is open while the server runs. */
    currentEvent: EventItem | null;
    onOpenHere: (eventId?: number) => Promise<void>;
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
  const noName = () => t("Event tanpa nama", "Unnamed event");

  function chooseLanguage(next: Language) {
    if (next === language()) return;
    returning = false;
    void morphPage(() => {
      setLanguage(next);
      joinError = null;
    });
  }

  type View = "home" | "open" | "join";
  let view = $state<View>("home");
  let heading = $state<HTMLHeadingElement | null>(null);

  // Coming back from a tournament, the workspace shrinks into the card it was opened from.
  let returning = $state(document.documentElement.dataset.screen === "closing");

  /** The pressed card grows into its page (view transition); without support it just switches. */
  async function show(next: View, message: string | null = null) {
    returning = false;
    await tick();
    await morphPage(() => {
      view = next;
      joinError = message;
    });
    heading?.focus({ preventScroll: true });
  }

  // While a card opens, the page keeps what it showed: the card that was pressed has to stay
  // where it is until it grows into the workspace.
  let db = $state.raw<DatabaseSummary | null>(untrack(() => currentDb));
  let running = $state(untrack(() => isServerRunning));
  let shownEvent = $state.raw<EventItem | null>(untrack(() => currentEvent));

  // ---------------------------------------------------------------------------
  // Real numbers of the events on this laptop
  // ---------------------------------------------------------------------------
  let overviews = $state<Map<number, EventOverview>>(new Map());
  let liveTatamis = $state<TatamiItem[]>([]);

  $effect(() => {
    const path = db?.db_path;
    void db?.events.length;
    overviews = new Map();
    if (path) untrack(() => void loadOverviews(path));
  });

  async function loadOverviews(path: string) {
    try {
      const list = await invoke<EventOverview[]>("get_event_overviews");
      if (db?.db_path === path) overviews = new Map(list.map((o) => [o.event_id, o] as const));
    } catch (e) {
      // The list still works without its numbers.
      console.warn("Ringkasan event gagal dimuat:", e);
    }
  }

  // While the event runs, follow the tatami.
  $effect(() => {
    const path = db?.db_path;
    const eventId = running ? shownEvent?.id : undefined;
    liveTatamis = [];
    if (!path || !eventId || view !== "home") return;
    let stopped = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    async function follow() {
      try {
        const list = await invoke<TatamiItem[]>("get_tatamis", { eventId });
        if (stopped) return;
        liveTatamis = list;
      } catch (e) {
        console.warn("Keadaan tatami gagal dimuat:", e);
      }
      if (!stopped) timer = setTimeout(follow, 5000);
    }
    untrack(() => void follow());
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  });

  // ---------------------------------------------------------------------------
  // Card 1: open on this laptop
  // ---------------------------------------------------------------------------
  type Host = { kind: "event" | "create" | "missing"; title: string; action: string; eventId?: number };
  let lastEvent = $derived(lastHostEvent(lastSession, db));
  let host = $derived.by((): Host | null => {
    if (running) {
      return { kind: "event", title: shownEvent ? shownEvent.nama_event || noName() : "Event", action: t("Kembali ke event", "Back to the event"), eventId: shownEvent?.id };
    }
    if (lastEvent) return { kind: "event", title: lastEvent.nama_event || noName(), action: t("Buka event", "Open event"), eventId: lastEvent.id };
    // Keep the card in place while the database is still being opened.
    if (!ready) {
      return lastSession?.mode === "host" && lastSession.eventName ? { kind: "event", title: lastSession.eventName, action: t("Buka event", "Open event") } : null;
    }
    if (!db) return { kind: "missing", title: t("Data event tidak ditemukan", "Event data not found"), action: t("Cari file data", "Find the data file") };
    const newest = db.events[0];
    if (newest) return { kind: "event", title: newest.nama_event || noName(), action: t("Buka event", "Open event"), eventId: newest.id };
    return { kind: "create", title: t("Belum ada event", "No events yet"), action: t("Buat event baru", "Create a new event") };
  });

  /** "card", or the id of the event pressed in the list. */
  let opening = $state<"card" | number | null>(null);

  async function openEvent(eventId: number | undefined, from: "card" | number) {
    if (busy) return;
    opening = from;
    try {
      await onOpenHere(eventId);
    } finally {
      opening = null;
    }
  }

  async function handleHost() {
    if (!host || busy) return;
    if (host.kind === "missing") return onPickDatabase();
    if (host.kind === "create") return onCreateEvent();
    await openEvent(host.eventId, "card");
  }

  /** The main laptop may have a new address today, so a failed join leads to the list. */
  async function joinFromHome(url: string, last?: { eventId?: number; eventName?: string }) {
    await join(url, last);
    if (joinError) await show("join", joinError);
  }

  // ---------------------------------------------------------------------------
  // Card 2: join another laptop
  // ---------------------------------------------------------------------------
  let hosts = $state<FoundHost[]>([]);
  let hasSearched = $state(false);
  let joiningUrl = $state<string | null>(null);
  let joinError = $state<string | null>(null);
  let typing = $state(false);
  let typedAddress = $state("");
  let addressInput = $state<HTMLInputElement | null>(null);
  let busy = $derived(isStarting || joiningUrl !== null || opening !== null);
  $effect.pre(() => {
    if (busy) return;
    db = currentDb;
    running = isServerRunning;
    shownEvent = currentEvent;
  });

  // Home shows what was found too, but looks less often.
  const SEARCH_AGAIN_MS = { home: 10_000, join: 4_000 };
  $effect(() => {
    // The main laptop does not scan the network from home while its event runs.
    if (view === "open" || !ready || (view === "home" && running)) return;
    const again = SEARCH_AGAIN_MS[view];
    let stopped = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let missedOnce = new Set<string>();
    const hints = lastSession?.hostUrl ? [hostIpOf(lastSession.hostUrl)] : [];

    async function search() {
      // While joining, commands already go to the other laptop: keep the list as it is.
      if (joiningUrl) {
        timer = setTimeout(search, again);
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
        timer = setTimeout(search, again);
        return;
      }
      // One missed answer on busy Wi-Fi must not make a laptop vanish from the list.
      const missing = hosts.filter((h) => !found.some((f) => f.ip === h.ip));
      hosts = [...found, ...missing.filter((h) => !missedOnce.has(h.ip))];
      missedOnce = new Set(missing.map((h) => h.ip));
      hasSearched = true;
      timer = setTimeout(search, again);
    }
    // Only `view` and `ready` start a new search; joining changes the connection state that invoke reads.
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

  /** Two laptops can show the same event: the computer name tells them apart. */
  function hostLabel(host: FoundHost): string {
    const computer = host.device_name || host.ip;
    if (!host.event_name) return host.device_name || t(`Laptop utama (${host.ip})`, `Main laptop (${host.ip})`);
    return hosts.some((h) => h.ip !== host.ip && h.event_name === host.event_name) ? `${host.event_name} (${computer})` : host.event_name;
  }

  type Join = { title: string; note?: string; action: string; url?: string; last?: { eventId?: number; eventName?: string } };
  let joinChoice = $derived.by((): Join => {
    const last = lastSession?.mode === "client" && lastSession.hostUrl && lastSession.eventName ? lastSession : null;
    const again = last && { eventId: last.eventId, eventName: last.eventName };
    // Results from before the event was opened here are of no use now.
    const found = running ? [] : hosts;
    const known = found.find((h) => h.url === last?.hostUrl) ?? (found.length === 1 ? found[0] : undefined);
    if (known) {
      return {
        title: known.event_name || t("Laptop utama", "Main laptop"),
        note: known.device_name || known.ip,
        action: t("Gabung", "Join"),
        url: known.url,
        last: (known.url === last?.hostUrl && again) || undefined,
      };
    }
    if (found.length > 1) return { title: t(`Ada ${found.length} laptop utama`, `${found.length} main laptops found`), action: t("Pilih laptop utama", "Choose the main laptop") };
    if (last && again) return { title: last.eventName!, action: t("Gabung", "Join"), url: last.hostUrl, last: again };
    return {
      title: running || hasSearched ? t("Belum ada laptop utama", "No main laptop yet") : t("Mencari laptop utama…", "Looking for the main laptop…"),
      action: t("Cari laptop utama", "Find the main laptop"),
    };
  });

  async function handleJoin() {
    if (busy) return;
    if (joinChoice.url) await joinFromHome(joinChoice.url, joinChoice.last);
    else await show("join");
  }

  // The element that turns into the workspace is called "tournament"; otherwise a card turns into its page.
  let hostCardName = $derived(opening === "card" || (returning && lastSession?.mode !== "client") ? "tournament" : "landing-open");
  let joinCardName = $derived(joiningUrl !== null || (returning && lastSession?.mode === "client") ? "tournament" : "landing-join");
  const grows = (key: string | number) => (opening === key || joiningUrl === key ? "tournament" : undefined);

  function joinTyped(e: SubmitEvent) {
    e.preventDefault();
    const url = hostUrlFrom(typedAddress);
    if (!url) {
      joinError = t("Ketik dulu alamat laptop utama.", "Type the address of the main laptop first.");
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

{#snippet plus(size: string)}
  <svg class="plus {size} shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" d="M12 5v14M5 12h14" /></svg>
{/snippet}

<!-- The main laptop and this one; the dots move only while searching -->
{#snippet laptops(size: string, searching = false)}
  <svg viewBox="0 0 220 84" class={size} fill="none" aria-hidden="true">
    <rect x="14" y="10" width="68" height="46" rx="5" fill="#2258e0" />
    <path d="M4 62h88l-6 9H10z" fill="#cbd5e1" />
    <rect x="146" y="22" width="52" height="35" rx="4" fill="#d6213c" />
    <path d="M138 62h68l-5 8h-58z" fill="#cbd5e1" />
    {#each [0, 1, 2] as i (i)}<circle class={searching ? "signal" : ""} style:--i={i} cx={101 + i * 13} cy="40" r="3.5" fill="#e4e4e7" />{/each}
  </svg>
{/snippet}

<!-- This laptop as the main one: blue, with a bracket on its screen -->
{#snippet mainLaptop(size: string)}
  <svg viewBox="0 0 120 84" class={size} fill="none" aria-hidden="true">
    <rect x="19" y="4" width="82" height="56" rx="6" fill="#2258e0" />
    <path d="M34 18h14v10h14M34 38h14V28M86 18H72v10H62M86 38H72V28M34 46h14M72 46h14" stroke="#fff" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" />
    <path d="M7 66h106l-7 10H14z" fill="#cbd5e1" />
  </svg>
{/snippet}

{#snippet choice(title: string, name: string, note: string, action: string, work: string | null, press: () => void, more: string | null, showMore: () => void)}
  <div class="p-5 flex flex-col">
    <h2 class="text-2xl font-black text-white tracking-tight leading-tight">{title}</h2>
    <div class="mt-3 flex-1 min-h-16 pl-4 pr-2.5 py-2.5 rounded-xl bg-black/25 flex items-center justify-between gap-3">
      <div class="min-w-0 text-base font-bold leading-snug">
        <p class="text-white line-clamp-2 break-words" title={name}>{name}</p>
        {#if note}<p class="truncate text-zinc-300 tabular-nums">{note}</p>{/if}
      </div>
      {#if more}
        <button type="button" onclick={showMore} disabled={!ready || busy} class="tool relative z-10 shrink-0 h-11 px-3.5 rounded-lg bg-[#33363f] hover:bg-[#41454f] text-white text-sm font-bold transition cursor-pointer disabled:opacity-50 disabled:cursor-default {FOCUS}">{more}</button>
      {/if}
    </div>
    <!-- The whole card is the target; the smaller buttons sit above it -->
    <button type="button" onclick={press} disabled={!ready || busy} aria-label="{title}: {action}" data-own-hover class="card-action mt-3 cursor-pointer disabled:cursor-default">
      <span class="pill h-14 px-5 rounded-xl bg-white text-black text-lg font-black tracking-tight flex items-center justify-between gap-6" class:working={work !== null}>
        {#if work !== null}{work}{:else}{action}{@render arrow()}{/if}
      </span>
    </button>
  </div>
{/snippet}

{#snippet joinSteps()}
  <ol class="mt-4 space-y-2 text-base text-zinc-200 list-decimal list-inside">
    <li>{t("Nyalakan laptop utama dan buka event-nya.", "Turn on the main laptop and open the event there.")}</li>
    <li>{t("Sambungkan kedua laptop ke Wi-Fi yang sama.", "Connect both laptops to the same Wi-Fi.")}</li>
  </ol>
{/snippet}

{#snippet stepHeader(title: string)}
  <button
    type="button"
    onclick={() => show("home")}
    disabled={busy}
    class="h-11 -ml-3 px-3 rounded-xl text-sm font-semibold text-zinc-300 hover:text-white hover:bg-white/[0.06] transition cursor-pointer disabled:opacity-50 inline-flex items-center gap-2 {FOCUS}"
  >
    <svg class="w-5 h-5" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M11 17l-5-5m0 0l5-5m-5 5h12" /></svg>
    {t("Kembali", "Back")}
  </button>
  <h2 bind:this={heading} tabindex="-1" class="mt-3 mb-5 text-2xl font-black text-white tracking-tight outline-none">{title}</h2>
{/snippet}

<div class="landing h-full w-full min-h-screen flex flex-col select-none bg-[#14161b] text-zinc-200 overflow-y-auto font-sans">
  <header class="w-full max-w-5xl mx-auto px-6 pt-5 short:pt-4 flex flex-wrap items-center justify-between gap-4">
    <div class="flex items-center gap-3">
      <img src="/img/ambrilindo-mark.png" alt="" class="w-10 h-10 object-contain shrink-0" />
      <h1 class="text-lg font-black text-white tracking-tight">AMBRILINDO KARATE SYSTEM</h1>
    </div>

    <div class="flex flex-wrap items-center gap-2">
      <div lang="en" class="mr-1 flex items-center gap-2.5">
        <span class="text-sm font-semibold text-zinc-300" aria-hidden="true">{LANGUAGE_LABEL}</span>
        <Segmented label={LANGUAGE_LABEL} options={LANGUAGES} value={language()} onpick={chooseLanguage} />
      </div>
      <button
        type="button"
        onclick={openLicensePanel}
        class="tool h-11 px-3.5 rounded-xl border flex items-center gap-2 text-sm font-semibold transition cursor-pointer {FOCUS} {licenseActive
          ? 'bg-emerald-500/[0.08] border-emerald-500/30 text-emerald-200 hover:bg-emerald-500/[0.14]'
          : 'bg-amber-500/[0.08] border-amber-500/30 text-amber-200 hover:bg-amber-500/[0.14]'}"
      >
        {#if licenseActive}
          <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path class="tick" pathLength="1" stroke-linecap="round" stroke-linejoin="round" d="M5 13l4 4L19 7" /></svg>
          {t("Lisensi aktif", "Licence active")}
        {:else}
          <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><rect x="5" y="11" width="14" height="10" rx="2" /><path d="M8 11V7a4 4 0 018 0v4" /></svg>
          {t("Aktivasi lisensi", "Activate licence")}
        {/if}
      </button>
      <button
        type="button"
        bind:this={settingsOpener}
        onclick={openSettings}
        class="tool knobs h-11 px-3.5 rounded-xl border border-white/[0.1] bg-white/[0.04] hover:bg-white/[0.08] text-zinc-200 flex items-center gap-2 text-sm font-semibold transition cursor-pointer {FOCUS}"
      >
        <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" d="M4 7h16M4 17h16" /><circle class="knob right" cx="16" cy="7" r="2.5" fill="#22242b" /><circle class="knob left" cx="8" cy="17" r="2.5" fill="#22242b" /></svg>
        {t("Pengaturan", "Settings")}
      </button>
    </div>
  </header>

  <main class="w-full {view === 'home' ? 'max-w-4xl justify-center' : 'max-w-5xl'} mx-auto px-6 py-6 short:py-4 flex-1 flex flex-col">
    {#if view === "home"}
      <!-- Shared rows: both cards keep the same heights, however long the event name is -->
      <div class="choices grid grid-cols-2 grid-rows-[auto_auto] gap-x-5">
        <section class="card host relative rounded-2xl bg-[#1b1e26] border border-white/[0.12] row-span-2 grid grid-rows-subgrid" style:view-transition-name={hostCardName} aria-busy={!host}>
          <div class="min-h-44 flex items-center justify-center">
            {#if running}
              <div class="w-full h-full p-5 pb-0 flex flex-col gap-3">
                <div class="flex items-center justify-between gap-3">
                  <p class="h-9 px-3 rounded-lg bg-emerald-500/15 text-emerald-300 text-sm font-bold flex items-center" role="status">{t("Sedang berjalan", "Running")}</p>
                  <button type="button" onclick={() => (confirmStop = true)} disabled={busy} class="tool relative z-10 h-9 px-3 rounded-lg bg-white/[0.06] hover:bg-white/[0.12] text-rose-200 text-sm font-bold transition cursor-pointer {FOCUS}">
                    {t("Putuskan semua", "Disconnect all")}
                  </button>
                </div>
                <ul class="flex-1 grid grid-cols-2 auto-rows-fr gap-2" aria-label="Tatami">
                  {#each liveTatamis as tatami (tatami.id)}
                    <li class="min-h-12 px-3 py-1.5 rounded-xl bg-black/25 flex items-center gap-3">
                      <span class="text-xl font-black text-white tabular-nums" aria-label="Tatami {tatami.tatami_number}">T{tatami.tatami_number}</span>
                      {#if tatami.detail_bagan_id}
                        <span class="min-w-0 text-sm font-bold leading-snug">
                          <span class="{liveTatamis.length > 4 ? 'block truncate' : 'line-clamp-2'} text-blue-300">{tatami.atlet2_nama || "-"}</span>
                          <span class="{liveTatamis.length > 4 ? 'block truncate' : 'line-clamp-2'} text-rose-300">{tatami.atlet1_nama || "-"}</span>
                        </span>
                      {:else}
                        <span class="text-sm font-semibold text-zinc-400">{t("Kosong", "Empty")}</span>
                      {/if}
                    </li>
                  {/each}
                </ul>
              </div>
            {:else}
              {@render mainLaptop("drawing w-32")}
            {/if}
          </div>
          {#if host}
            {@render choice(
              t("Buka di laptop ini", "Open on this laptop"),
              host.title,
              "",
              host.action,
              opening === "card" ? t("Membuka…", "Opening…") : null,
              handleHost,
              host.kind === "event" ? t("Event lain", "Other events") : null,
              () => show("open"),
            )}
          {:else}
            <div class="p-5 space-y-3" aria-hidden="true"><span class="bone h-8 w-3/4"></span><span class="bone h-16"></span><span class="bone h-14"></span></div>
          {/if}
        </section>

        <section class="card join relative rounded-2xl bg-[#1b1e26] border border-white/[0.12] row-span-2 grid grid-rows-subgrid" style:view-transition-name={joinCardName}>
          <div class="min-h-44 flex items-center justify-center">
            {@render laptops("drawing w-56", ready && !running && hosts.length === 0)}
          </div>
          {@render choice(
            t("Gabung ke laptop lain", "Join another laptop"),
            joinChoice.title,
            joinChoice.note ?? "",
            joinChoice.action,
            joiningUrl !== null ? t("Menyambung…", "Connecting…") : null,
            handleJoin,
            joinChoice.url ? t("Laptop lain", "Other laptops") : null,
            () => show("join"),
          )}
        </section>
      </div>
    {:else if view === "open"}
      <div class="page-open p-6 rounded-3xl bg-[#181a20] border border-white/[0.1]">
        {@render stepHeader(t("Pilih event", "Choose an event"))}
        <ul class="grid grid-cols-2 gap-3">
          <li>
            <button type="button" onclick={onCreateEvent} disabled={busy} class="tool w-full h-full min-h-20 px-5 py-4 rounded-2xl bg-[#2a2c33] hover:bg-[#363942] text-left text-lg font-bold text-white flex items-center gap-4 transition cursor-pointer disabled:opacity-50 {FOCUS}">
              {@render plus("w-7 h-7")}
              {t("Buat event baru", "Create a new event")}
            </button>
          </li>
          {#each db?.events ?? [] as event (event.id)}
            {@const o = overviews.get(event.id)}
            <li>
              <button type="button" onclick={() => openEvent(event.id, event.id)} disabled={busy} style:view-transition-name={grows(event.id)} class="row w-full h-full min-h-20 px-5 py-4 rounded-2xl bg-white/[0.04] hover:bg-white/[0.08] text-left flex items-center gap-4 transition cursor-pointer disabled:cursor-default {FOCUS}">
                <span class="flex-1 min-w-0 text-lg font-bold text-white leading-snug line-clamp-2 break-words" title={event.nama_event}>{event.nama_event || noName()}</span>
                {#if opening === event.id}
                  {@render spinner("w-6 h-6")}
                {:else if o}
                  <span class="shrink-0 text-base font-semibold text-zinc-300 tabular-nums">{eventStatus(o)}</span>
                {/if}
              </button>
            </li>
          {/each}
        </ul>
      </div>
    {:else}
      <div class="page-join p-6 rounded-3xl bg-[#181a20] border border-white/[0.1] flex flex-col">
      {@render stepHeader(t("Pilih laptop utama", "Choose the main laptop"))}

      {#if joinError}
        <p role="alert" class="mb-4 text-base text-rose-200 bg-rose-500/10 border border-rose-500/30 rounded-2xl px-5 py-3.5">{joinError}</p>
      {/if}

      <ul class="space-y-3" aria-label={t("Laptop utama yang ditemukan", "Main laptops found")}>
        {#each hosts as host (host.ip)}
          <li>
            <button type="button" onclick={() => join(host.url)} disabled={busy} style:view-transition-name={grows(host.url)} class="found row {ROW}">
              <span class="min-w-0 break-words">{hostLabel(host)}</span>
              <span class="h-11 px-6 rounded-xl bg-white text-black text-base font-bold flex items-center shrink-0" class:working={joiningUrl === host.url}>{t("Gabung", "Join")}</span>
            </button>
          </li>
        {/each}
      </ul>

      {#if hosts.length === 0}
        <div class="flex items-center gap-10">
          <div class="shrink-0">{@render laptops("w-56", true)}</div>
          <div>
            <p class="text-lg font-bold text-white flex items-center gap-3" role="status">
              {@render spinner("w-5 h-5")}
              {hasSearched ? t("Belum ketemu, masih mencari…", "Not found yet, still looking…") : t("Mencari laptop utama…", "Looking for the main laptop…")}
            </p>
            {@render joinSteps()}
          </div>
        </div>
      {/if}

      {#if typing}
        <form class="mt-8" onsubmit={joinTyped}>
          <label for="host-address" class="block text-base font-bold text-white mb-2">{t("Alamat laptop utama", "Address of the main laptop")}</label>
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
              {joiningUrl ? t("Menyambung…", "Connecting…") : t("Gabung", "Join")}
            </button>
          </div>
          <p id="host-address-hint" class="mt-3 text-sm text-zinc-300">
            {t("Di laptop utama, tekan tombol QR di kiri bawah. Alamatnya tertulis di bawah gambar QR.", "On the main laptop, press the QR button at the bottom left. The address is written below the QR code.")}
          </p>
        </form>
      {:else if hasSearched}
        <button
          type="button"
          onclick={showTyping}
          class="mt-6 self-start h-11 -ml-3 px-3 rounded-xl text-sm font-semibold text-zinc-300 hover:text-white hover:bg-white/[0.06] underline underline-offset-4 transition cursor-pointer {FOCUS}"
        >
          {t("Ketik alamat sendiri", "Type the address yourself")}
        </button>
      {/if}
      </div>
    {/if}
  </main>
</div>

{#if confirmStop}
  <Dialog title={t("Putuskan semua perangkat?", "Disconnect all devices?")} submit={t("Putuskan", "Disconnect")} submitting={t("Memutuskan…", "Disconnecting…")} danger busy={isStopping} onclose={() => (confirmStop = false)} onsubmit={stopServer}>
    <p class="text-sm text-zinc-200 leading-relaxed">{t("Laptop lain, tablet juri, dan layar yang tersambung akan terputus. Data event tetap aman.", "Other laptops, judges' tablets and connected screens will be disconnected. The event data stays safe.")}</p>
  </Dialog>
{/if}

{#if settingsOpen}
  <div
    in:dim|global
    out:dim|global
    class="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/70 backdrop-blur-xs select-none font-sans"
    role="presentation"
    onclick={(e) => e.target === e.currentTarget && closeSettings()}
  >
    <div in:growIn|global out:growOut|global class="grows w-full max-w-lg max-h-full overflow-y-auto bg-[#181a20] border border-white/10 rounded-2xl p-6 shadow-2xl" role="dialog" aria-modal="true" aria-labelledby="settings-title">
      <div class="flex items-center justify-between gap-3">
        <h2 id="settings-title" class="text-lg font-black text-white tracking-tight">{t("Pengaturan", "Settings")}</h2>
        <button
          type="button"
          bind:this={settingsClose}
          onclick={closeSettings}
          aria-label={t("Tutup pengaturan", "Close settings")}
          class="w-11 h-11 -mr-2 rounded-xl text-zinc-400 hover:text-white hover:bg-white/[0.06] flex items-center justify-center transition cursor-pointer {FOCUS}"
        >
          <svg class="w-5 h-5" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" d="M6 6l12 12M18 6L6 18" /></svg>
        </button>
      </div>

      <h3 class="mt-4 text-sm font-bold text-white">{t("File data event", "Event data file")}</h3>
      <div class="mt-2 flex items-center gap-3">
        <p class="flex-1 min-w-0 text-sm font-mono text-zinc-300 break-all select-text">
          {db ? db.db_path.replace(/^\\\\\?\\/, "") : t("Belum ada file yang dibuka", "No file is open")}
        </p>
        <button
          type="button"
          onclick={onPickDatabase}
          class="h-11 px-4 bg-white/[0.04] hover:bg-white/[0.08] text-zinc-200 border border-white/[0.1] font-semibold text-sm rounded-xl transition cursor-pointer shrink-0 {FOCUS}"
        >
          {db ? t("Ganti file", "Change file") : t("Pilih file", "Choose file")}
        </button>
      </div>

      <h3 id="qr-address" class="mt-6 text-sm font-bold text-white">{t("Alamat di kode QR", "Address in the QR code")}</h3>
      <div role="radiogroup" aria-labelledby="qr-address" class="mt-2 space-y-2">
        {#each [null, ...addresses] as item (item?.ip ?? "auto")}
          {@const selected = hostIp === (item?.ip ?? null)}
          <label class="w-full min-h-11 px-4 py-2 rounded-xl border flex items-center gap-3 text-sm cursor-pointer transition has-[:focus-visible]:ring-2 has-[:focus-visible]:ring-white/50 {selected ? 'bg-white/[0.08] border-white/40' : 'bg-[#14161b] hover:bg-white/[0.04] border-white/[0.08]'}">
            <input type="radio" name="host-ip" checked={selected} onchange={() => chooseHostIp(item?.ip ?? null)} class="w-4 h-4 accent-white shrink-0" />
            {#if item}
              <span class="font-mono font-semibold text-zinc-100">{item.ip}</span>
              <span class="ml-auto min-w-0 truncate text-zinc-400">{item.name}</span>
            {:else}
              <span class="font-semibold text-zinc-100">{t("Otomatis", "Automatic")}</span>
            {/if}
          </label>
        {/each}
      </div>

      <p class="mt-6 text-sm text-zinc-400">Ambrilindo Desktop v3.0</p>
    </div>
  </div>
{/if}

<style>
  .page-open {
    view-transition-name: landing-open;
  }
  .page-join {
    view-transition-name: landing-join;
  }
  /* The card under the pointer steps forward, the other one steps back. */
  .card {
    transition:
      scale 260ms cubic-bezier(0.3, 1.7, 0.5, 1),
      opacity 160ms,
      background-color 160ms,
      border-color 160ms;
  }
  .card:hover {
    scale: 1.025;
    background-color: #232733;
    border-color: rgb(255 255 255 / 0.5);
  }
  .choices:has(.card:hover) .card:not(:hover) {
    opacity: 0.6;
  }
  /* The button covers the whole card, so only its white part may move: moving the button itself
     would move the target away from under the pointer. */
  .card-action::after {
    content: "";
    position: absolute;
    inset: 0;
    border-radius: 1.5rem;
  }
  .card-action:focus-visible {
    outline: none;
  }
  .card-action:focus-visible .pill {
    outline: 2px solid #fff;
    outline-offset: 4px;
  }
  .pill,
  .pill :global(svg) {
    transition: transform 200ms cubic-bezier(0.34, 1.56, 0.64, 1);
  }
  .card:hover .pill :global(svg) {
    transform: translateX(8px) scale(1.2);
  }
  .card-action:active:not(:disabled) .pill {
    transform: scale(0.94);
  }
  .card :global(.drawing) {
    transition: transform 320ms cubic-bezier(0.34, 1.56, 0.64, 1);
  }
  .card:hover :global(.drawing) {
    transform: scale(1.14);
  }
  /* Every other button: src/lib/punch.ts */
  .knob {
    transition: transform 260ms cubic-bezier(0.34, 1.56, 0.64, 1);
  }
  .tool:hover:not(:disabled) :global(svg.plus) {
    transform: rotate(90deg);
  }
  .knobs:hover .knob.right {
    transform: translateX(-7px);
  }
  .knobs:hover .knob.left {
    transform: translateX(7px);
  }
  .bone {
    display: block;
    border-radius: 0.75rem;
    background: rgb(255 255 255 / 0.08);
  }
  :global(::view-transition) {
    pointer-events: none;
  }
  :global(::view-transition-group(*)) {
    animation-duration: 300ms;
    animation-timing-function: cubic-bezier(0.22, 1, 0.36, 1);
  }
  @media (prefers-reduced-motion: no-preference) {
    .bone {
      animation: breathe 1.4s ease-in-out infinite;
    }
    .signal {
      animation: signal 1.5s ease-in-out infinite;
      animation-delay: calc(var(--i) * 180ms);
    }
    .found {
      animation: arrive 260ms cubic-bezier(0.22, 1, 0.36, 1);
    }
    .tick {
      stroke-dasharray: 1;
      animation: draw 420ms cubic-bezier(0.22, 1, 0.36, 1) 150ms backwards;
    }
  }
  @keyframes breathe {
    50% {
      opacity: 0.5;
    }
  }
  @keyframes signal {
    0%,
    70%,
    100% {
      opacity: 0.2;
    }
    25% {
      opacity: 1;
    }
  }
  @keyframes arrive {
    from {
      opacity: 0;
      transform: translateY(8px);
    }
  }
  @keyframes draw {
    from {
      stroke-dashoffset: 1;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .landing :global(.animate-spin) {
      animation: none;
    }
    .landing :global(*) {
      transition-duration: 0s !important;
    }
  }
</style>
