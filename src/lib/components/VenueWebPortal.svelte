<script lang="ts">
  import { onMount } from "svelte";
  import type { EventItem, TatamiItem } from "$lib/types";
  import { getHostBaseUrl, getVenuePin, setVenuePin, venueFetch } from "$lib/api_client";

  let events = $state<EventItem[]>([]);
  let selectedEventId = $state<number | null>(null);
  let tatamis = $state<number[]>([]);
  let selectedTatami = $state<number>(1);
  let selectedRole = $state<string>("wasit_vr");
  let isLoading = $state(true);
  let hostUrl = $state("");
  let loadError = $state("");
  let serverReachable = $state(false);

  // Venue PIN prompt state (shown when host returns HTTP 401 venue_pin_required)
  let pinRequired = $state(false);
  let pinInput = $state("");
  let pinError = $state("");
  let submittingPin = $state(false);

  let hostOnline = $derived(serverReachable && !loadError && !pinRequired);

  interface RoleOption {
    id: string;
    title: string;
    subtitle: string;
    badge?: string;
    iconAccent: string;
    icon: string;
    getUrl: (tatami: number, eventId: number | null) => string;
    /** one screen for every tatami (no tatami in its link) */
    allTatami?: boolean;
  }

  // Per-tatami arena roles (8 roles -> clean 4x2 grid on desktop, 2x4 on portrait phone)
  const perTatamiRoles: RoleOption[] = [
    {
      id: "wasit_vr",
      title: "Wasit VR",
      subtitle: "Meja Wasit Video Review",
      badge: "Meja VR",
      iconAccent: "bg-amber-500/15 text-amber-300 border-amber-500/25",
      icon: "video",
      getUrl: (t, e) => `/wasit-vr/${t}${e ? `?event=${e}` : ""}`,
    },
    {
      id: "coach_sup",
      title: "Coach Supervisor",
      subtitle: "Panel Challenge Pelatih VR",
      badge: "Challenge",
      iconAccent: "bg-rose-500/15 text-rose-300 border-rose-500/25",
      icon: "whistle",
      getUrl: (t, e) => `/coach-supervisor/${t}${e ? `?event=${e}` : ""}`,
    },
    {
      id: "admin_control",
      title: "Admin Control",
      subtitle: "Monitor Stick / Mouse Juri",
      badge: "Monitor",
      iconAccent: "bg-purple-500/15 text-purple-300 border-purple-500/25",
      icon: "sliders",
      getUrl: (t, e) => `/admin-control/${t}${e ? `?event=${e}` : ""}`,
    },
    {
      id: "tatami_manager",
      title: "Tatami Manager",
      subtitle: "Atur Wasit & Juri per Partai",
      badge: "Manajer",
      iconAccent: "bg-zinc-500/15 text-zinc-200 border-white/15",
      icon: "shield",
      getUrl: (t, e) => `/tatami-manager/${t}${e ? `?event=${e}` : ""}`,
    },
    {
      id: "lo_kata",
      title: "LO / Guide",
      subtitle: "Bagan Tatami & Input Kata",
      badge: "Bagan & Kata",
      iconAccent: "bg-cyan-500/15 text-cyan-300 border-cyan-500/25",
      icon: "clipboard",
      getUrl: (t, e) => `/lo-kata/${t}${e ? `?event=${e}` : ""}`,
    },
    {
      id: "juri",
      title: "Juri Tatami",
      subtitle: "Tablet Nilai Poin & Bendera",
      badge: "Tablet Juri",
      iconAccent: "bg-emerald-500/15 text-emerald-300 border-emerald-500/25",
      icon: "flag",
      getUrl: (t, e) => `/jury/${t}${e ? `?event=${e}` : ""}`,
    },
    {
      id: "admtatami",
      title: "Admin Tatami",
      subtitle: "Operator Scoring Lapangan",
      badge: "Operator",
      iconAccent: "bg-blue-500/15 text-blue-300 border-blue-500/25",
      icon: "monitor",
      getUrl: (t, e) => `/control-panel?tatami=${t}${e ? `&event=${e}` : ""}`,
    },
    {
      id: "scoreboard",
      title: "Scoreboard Arena",
      subtitle: "Layar TV / Proyektor Arena",
      badge: "Layar Arena",
      iconAccent: "bg-yellow-500/15 text-yellow-300 border-yellow-500/25",
      icon: "tv",
      getUrl: (t, e) => `/scoreboard?tatami=${t}${e ? `&event=${e}` : ""}`,
    },
  ];

  // Venue-wide roles (2 roles -> clean 2-col row below)
  const allTatamiRoles: RoleOption[] = [
    {
      id: "chief_referee",
      title: "Chief Referee",
      subtitle: "Persetujuan Wasit & Juri",
      badge: "Semua Tatami",
      iconAccent: "bg-violet-500/15 text-violet-300 border-violet-500/25",
      icon: "shield",
      allTatami: true,
      getUrl: (_t, e) => `/chief-referee${e ? `?event=${e}` : ""}`,
    },
    {
      id: "marshalling",
      title: "Marshalling / Call Room",
      subtitle: "Panggilan Atlet & Cek Ruang Tunggu",
      badge: "Semua Tatami",
      iconAccent: "bg-orange-500/15 text-orange-300 border-orange-500/25",
      icon: "megaphone",
      allTatami: true,
      getUrl: (_t, e) => `/marshalling${e ? `?event=${e}` : ""}`,
    },
  ];

  const roleOptions: RoleOption[] = [...perTatamiRoles, ...allTatamiRoles];

  let activeRoleInfo = $derived(
    roleOptions.find((r) => r.id === selectedRole) || roleOptions[0]
  );

  let canLaunch = $derived(
    hostOnline &&
      !!selectedEventId &&
      (activeRoleInfo.allTatami || tatamis.length > 0)
  );

  // Newest event first (the host lists them that way). Retries until the host answers,
  // so a tablet switched on before the host (or on a flaky LAN) still gets the list.
  let retryTimer: ReturnType<typeof setTimeout> | null = null;
  let portalUnmounted = false;
  async function loadEvents() {
    const controller = new AbortController();
    const timeout = setTimeout(() => controller.abort(), 5000);
    try {
      const res = await venueFetch("/api/events", { cache: "no-store", signal: controller.signal });
      if (res.status === 401) {
        serverReachable = true;
        pinRequired = true;
        loadError = "";
        if (getVenuePin()) {
          pinError = "PIN Venue tidak sesuai. Silakan masukkan ulang PIN dari meja utama.";
        }
        return;
      }
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      const json = await res.json();
      const rawList: EventItem[] = json.data || [];
      const evList = [...rawList].sort((a, b) => b.id - a.id);
      events = evList;
      serverReachable = true;
      pinRequired = false;
      pinError = "";
      loadError = "";
      if (evList.length > 0 && !evList.some((e) => e.id === selectedEventId)) {
        selectedEventId = evList[0].id;
        await loadTatamisForEvent(evList[0].id);
      } else if (evList.length === 0) {
        selectedEventId = null;
        tatamis = [];
      }
    } catch {
      serverReachable = false;
      loadError = "Meja utama belum terhubung, mencoba lagi…";
      if (!portalUnmounted) retryTimer = setTimeout(loadEvents, 4000);
    } finally {
      clearTimeout(timeout);
      isLoading = false;
    }
  }

  async function submitVenuePin(e: Event) {
    e.preventDefault();
    const clean = pinInput.trim();
    if (!clean) {
      pinError = "Masukkan PIN Venue terlebih dahulu.";
      return;
    }
    submittingPin = true;
    pinError = "";
    setVenuePin(clean);
    await loadEvents();
    submittingPin = false;
  }

  onMount(() => {
    if (typeof window !== "undefined") {
      // Captures `?pin=` from scanned QR URL into sessionStorage immediately
      getVenuePin();
      hostUrl = getHostBaseUrl() || window.location.origin;
    }
    loadEvents();
    return () => {
      portalUnmounted = true;
      if (retryTimer) clearTimeout(retryTimer);
    };
  });

  async function handleEventChange(e: Event) {
    const val = (e.target as HTMLSelectElement).value;
    const id = parseInt(val, 10);
    if (!isNaN(id)) {
      selectedEventId = id;
      await loadTatamisForEvent(id);
    }
  }

  async function loadTatamisForEvent(eventId: number) {
    const controller = new AbortController();
    const timeout = setTimeout(() => controller.abort(), 5000);
    try {
      const res = await venueFetch(`/api/tatamis/${eventId}`, { cache: "no-store", signal: controller.signal });
      if (res.status === 401) {
        pinRequired = true;
        return;
      }
      if (res.ok) {
        const json = await res.json();
        const list: TatamiItem[] = json.data || [];
        if (Array.isArray(list) && list.length > 0) {
          tatamis = list.map((t) => t.tatami_number || t.id).sort((a, b) => a - b);
          if (!tatamis.includes(selectedTatami)) {
            selectedTatami = tatamis[0];
          }
        } else {
          tatamis = [];
        }
      }
    } catch (_) {
    } finally {
      clearTimeout(timeout);
    }
  }

  function handleNavigate() {
    if (!canLaunch) return;
    const targetUrl = activeRoleInfo.getUrl(selectedTatami, selectedEventId);
    window.location.href = targetUrl;
  }
</script>

<svelte:head>
  <title>Portal Lapangan &bull; Ambrilindo Karate System</title>
  <meta name="viewport" content="width=device-width, initial-scale=1.0, maximum-scale=1.0, user-scalable=no" />
</svelte:head>

{#snippet roleIcon(icon: string)}
  {#if icon === "video"}
    <svg class="w-3.5 h-3.5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
      <polygon points="23 7 16 12 23 17 23 7"/>
      <rect x="1" y="5" width="15" height="14" rx="2" ry="2"/>
    </svg>
  {:else if icon === "monitor"}
    <svg class="w-3.5 h-3.5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
      <rect x="2" y="3" width="20" height="14" rx="2" ry="2"/>
      <line x1="8" y1="21" x2="16" y2="21"/>
      <line x1="12" y1="17" x2="12" y2="21"/>
    </svg>
  {:else if icon === "clipboard"}
    <svg class="w-3.5 h-3.5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
      <path d="M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2"/>
      <rect x="8" y="2" width="8" height="4" rx="1" ry="1"/>
    </svg>
  {:else if icon === "whistle"}
    <svg class="w-3.5 h-3.5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
      <circle cx="12" cy="12" r="10"/>
      <polyline points="12 6 12 12 16 14"/>
    </svg>
  {:else if icon === "flag"}
    <svg class="w-3.5 h-3.5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
      <path d="M4 15s1-1 4-1 5 2 8 2 4-1 4-1V3s-1 1-4 1-5-2-8-2-4 1-4 1z"/>
      <line x1="4" y1="22" x2="4" y2="15"/>
    </svg>
  {:else if icon === "sliders"}
    <svg class="w-3.5 h-3.5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
      <line x1="4" y1="21" x2="4" y2="14"/>
      <line x1="4" y1="10" x2="4" y2="3"/>
      <line x1="12" y1="21" x2="12" y2="12"/>
      <line x1="12" y1="8" x2="12" y2="3"/>
      <line x1="20" y1="21" x2="20" y2="16"/>
      <line x1="20" y1="12" x2="20" y2="3"/>
    </svg>
  {:else if icon === "tv"}
    <svg class="w-3.5 h-3.5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
      <rect x="2" y="7" width="20" height="15" rx="2" ry="2"/>
      <polyline points="17 2 12 7 7 2"/>
    </svg>
  {:else if icon === "megaphone"}
    <svg class="w-3.5 h-3.5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
      <path d="M3 11l18-5v12L3 13v-2z"/>
      <path d="M11.6 16.8a3 3 0 1 1-5.8-1.6"/>
    </svg>
  {:else}
    <svg class="w-3.5 h-3.5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
      <path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"/>
    </svg>
  {/if}
{/snippet}

<!-- Scrolls on its own: the page shell around it is fixed to the screen height -->
<div class="flex-1 h-full w-full overflow-y-auto overscroll-contain bg-[#0c0e12]">
<div class="min-h-full bg-[#0c0e12] text-zinc-100 flex flex-col justify-between font-sans select-none p-4 sm:p-5 md:p-6">
  <!-- Brand & Live Host Header -->
  <header class="max-w-3xl mx-auto w-full flex flex-wrap items-center justify-between gap-3 border-b border-white/[0.08] pb-3.5 shrink-0">
    <div class="flex items-center space-x-3 min-w-0">
      <img src="/img/ambrilindo-mark.png" alt="" class="w-9 h-9 object-contain shrink-0" aria-hidden="true" />
      <div>
        <div class="flex items-center space-x-2">
          <h1 class="text-sm sm:text-base font-black text-white tracking-wider uppercase">AMBRILINDO KARATE SYSTEM</h1>
          <span class="px-1.5 py-0.2 rounded text-[10px] font-mono font-bold bg-white/[0.06] text-zinc-300 border border-white/[0.1]">
            v3.0
          </span>
        </div>
        <p class="text-[11px] text-zinc-400 font-normal">Portal Perangkat Arena &amp; Tablet Lapangan</p>
      </div>
    </div>

    <div class="flex items-center gap-2 px-2.5 py-1 rounded-full text-xs font-semibold border {hostOnline ? 'bg-emerald-500/10 border-emerald-500/25 text-emerald-400' : pinRequired ? 'bg-amber-500/10 border-amber-500/30 text-amber-300' : 'bg-amber-500/10 border-amber-500/25 text-amber-300'}">
      <span class="w-2 h-2 rounded-full {hostOnline ? 'bg-emerald-400 animate-pulse' : 'bg-amber-300 animate-pulse'}"></span>
      <span class="text-[11px] font-mono">
        {#if pinRequired}
          BUTUH PIN VENUE
        {:else if hostOnline}
          LAN HOST ONLINE
        {:else}
          MENYAMBUNG…
        {/if}
      </span>
    </div>
  </header>

  <!-- Main Selection Container -->
  <main class="max-w-3xl mx-auto w-full my-auto py-4 space-y-4 shrink-0">
    {#if pinRequired}
      <form
        onsubmit={submitVenuePin}
        class="max-w-md mx-auto bg-[#13151b] border border-amber-500/25 rounded-2xl p-5 shadow-xl space-y-4"
      >
        <div class="flex items-center gap-3">
          <div class="w-10 h-10 rounded-xl bg-amber-500/15 border border-amber-500/30 text-amber-300 flex items-center justify-center shrink-0">
            <svg class="w-5 h-5" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true">
              <path stroke-linecap="round" stroke-linejoin="round" d="M12 15v2m-6 4h12a2 2 0 002-2v-6a2 2 0 00-2-2H6a2 2 0 00-2 2v6a2 2 0 002 2zm10-10V7a4 4 0 00-8 0v4h8z" />
            </svg>
          </div>
          <div>
            <h2 class="text-sm font-black text-white">Masukkan PIN Venue</h2>
            <p class="text-xs text-zinc-400">Meja utama mengaktifkan keamanan PIN untuk perangkat arena.</p>
          </div>
        </div>

        <div>
          <label for="venue-pin-input" class="block text-[10px] font-bold text-zinc-400 uppercase tracking-wider mb-1.5">
            PIN Venue
          </label>
          <input
            id="venue-pin-input"
            type="text"
            inputmode="numeric"
            autocomplete="one-time-code"
            bind:value={pinInput}
            placeholder="Contoh: 123456"
            class="w-full h-11 px-3.5 rounded-xl bg-[#181a22] border border-white/15 focus:border-white text-white font-mono text-base tracking-[0.2em] outline-none select-text"
          />
          {#if pinError}
            <p class="text-xs text-rose-400 mt-1.5">{pinError}</p>
          {/if}
        </div>

        <button
          type="submit"
          disabled={submittingPin}
          class="w-full h-11 rounded-xl bg-white hover:bg-zinc-200 disabled:opacity-40 text-black font-black text-xs uppercase tracking-wider transition cursor-pointer"
        >
          {submittingPin ? "Memverifikasi…" : "Lanjutkan ke Portal"}
        </button>
      </form>
    {:else}
      <!-- Top Filter Bar: Event & Tatami -->
      <div class="grid grid-cols-1 sm:grid-cols-2 gap-3 bg-[#13151b] border border-white/[0.08] p-3.5 rounded-2xl shadow-sm">
        <!-- 1. Event Selector -->
        <div>
          <label for="event-select" class="block text-[10px] font-bold text-zinc-400 uppercase tracking-wider mb-1.5">
            Event Pertandingan
          </label>
          <select
            id="event-select"
            value={selectedEventId ?? ""}
            onchange={handleEventChange}
            class="w-full bg-[#181a22] border border-white/[0.12] focus:border-white text-white text-xs font-medium px-3 py-2 rounded-xl outline-none cursor-pointer"
          >
            {#if events.length === 0}
              <option disabled selected value="">{loadError || (serverReachable ? "Belum ada event di meja utama" : "Memuat event turnamen…")}</option>
            {:else}
              {#each events as ev}
                <option value={ev.id}>
                  {ev.nama_event || `Event #${ev.id}`}
                </option>
              {/each}
            {/if}
          </select>
        </div>

        <!-- 2. Tatami Selector -->
        <div class={activeRoleInfo.allTatami ? "opacity-55 transition-opacity" : "transition-opacity"}>
          <div class="flex items-center justify-between mb-1.5">
            <span class="block text-[10px] font-bold text-zinc-400 uppercase tracking-wider">
              Pilih Tatami / Matras
            </span>
            {#if activeRoleInfo.allTatami}
              <span class="text-[10px] text-zinc-400">Berlaku semua tatami</span>
            {/if}
          </div>
          <div class="flex items-center gap-1.5 overflow-x-auto pb-0.5">
            {#if tatamis.length === 0}
              <div class="py-2 text-xs text-zinc-500">{serverReachable ? "Belum ada tatami di event ini." : "Menunggu data tatami…"}</div>
            {:else}
              {#each tatamis as tNum}
                <button
                  type="button"
                  onclick={() => (selectedTatami = tNum)}
                  class="flex-1 min-w-[50px] py-2 rounded-xl text-xs font-bold font-mono transition-all cursor-pointer {selectedTatami === tNum && !activeRoleInfo.allTatami
                    ? 'bg-white text-black shadow-md scale-[1.02]'
                    : 'bg-[#181a22] hover:bg-white/[0.08] text-zinc-300 border border-white/[0.08]'}"
                >
                  T.{tNum}
                </button>
              {/each}
            {/if}
          </div>
        </div>
      </div>

      <!-- Role Selection Header -->
      <div class="flex items-end justify-between gap-2 px-1">
        <div>
          <h2 class="text-xs font-bold text-zinc-200 uppercase tracking-wider">PILIH PERAN / LAYAR ARENA</h2>
          <p class="text-[11px] text-zinc-400 mt-0.5">Ketuk peran yang akan dijalankan pada perangkat ini</p>
        </div>
        {#if !activeRoleInfo.allTatami && tatamis.length > 0}
          <span class="text-[10px] font-mono text-zinc-400">Tatami #{selectedTatami}</span>
        {:else if activeRoleInfo.allTatami}
          <span class="text-[10px] font-mono text-zinc-400">Semua Tatami</span>
        {/if}
      </div>

      <!-- Per-Tatami Role Cards (4x2 on desktop, 2x4 on phone) -->
      <div class="grid grid-cols-2 sm:grid-cols-4 gap-2 sm:gap-2.5">
        {#each perTatamiRoles as role}
          <button
            type="button"
            onclick={() => (selectedRole = role.id)}
            class="text-left p-2.5 sm:p-3 rounded-2xl border transition-all relative flex flex-col justify-between min-w-0 cursor-pointer {selectedRole === role.id
              ? 'bg-[#1a1c24] border-white/45 ring-1 ring-white/30 shadow-md'
              : 'bg-[#13151b] hover:bg-[#181a22] border-white/[0.06] text-zinc-300'}"
          >
            <div class="flex items-center justify-between gap-1.5 mb-2">
              <div class="w-7 h-7 rounded-lg border flex items-center justify-center shrink-0 {selectedRole === role.id ? 'bg-white text-black border-white' : role.iconAccent}">
                {@render roleIcon(role.icon)}
              </div>

              {#if role.badge}
                <span class="hidden min-[400px]:inline text-[9px] font-mono uppercase px-1.5 py-0.5 rounded bg-white/[0.04] text-zinc-400 border border-white/[0.06] truncate max-w-[65%]">
                  {role.badge}
                </span>
              {/if}
            </div>

            <div>
              <div class="text-xs font-bold text-white tracking-tight flex items-center justify-between gap-1">
                <span class="truncate">{role.title}</span>
                {#if selectedRole === role.id}
                  <span class="w-1.5 h-1.5 rounded-full bg-emerald-400 shrink-0"></span>
                {/if}
              </div>
              <p class="text-[10px] text-zinc-400 mt-0.5 leading-snug line-clamp-1">{role.subtitle}</p>
            </div>
          </button>
        {/each}
      </div>

      <!-- All-Tatami Roles (2 cards side-by-side) -->
      <div class="grid grid-cols-1 sm:grid-cols-2 gap-2 sm:gap-2.5">
        {#each allTatamiRoles as role}
          <button
            type="button"
            onclick={() => (selectedRole = role.id)}
            class="text-left p-2.5 sm:p-3 rounded-2xl border transition-all relative flex items-center gap-3 min-w-0 cursor-pointer {selectedRole === role.id
              ? 'bg-[#1a1c24] border-white/45 ring-1 ring-white/30 shadow-md'
              : 'bg-[#13151b] hover:bg-[#181a22] border-white/[0.06] text-zinc-300'}"
          >
            <div class="w-8 h-8 rounded-lg border flex items-center justify-center shrink-0 {selectedRole === role.id ? 'bg-white text-black border-white' : role.iconAccent}">
              {@render roleIcon(role.icon)}
            </div>
            <div class="min-w-0 flex-1">
              <div class="flex items-center justify-between gap-2">
                <span class="text-xs font-bold text-white tracking-tight truncate">{role.title}</span>
                <div class="flex items-center gap-1.5 shrink-0">
                  {#if role.badge}
                    <span class="text-[9px] font-mono uppercase px-1.5 py-0.5 rounded bg-white/[0.04] text-zinc-400 border border-white/[0.06]">
                      {role.badge}
                    </span>
                  {/if}
                  {#if selectedRole === role.id}
                    <span class="w-1.5 h-1.5 rounded-full bg-emerald-400"></span>
                  {/if}
                </div>
              </div>
              <p class="text-[10px] text-zinc-400 mt-0.5 leading-snug truncate">{role.subtitle}</p>
            </div>
          </button>
        {/each}
      </div>

      <!-- Primary Launch Button -->
      <div class="sticky bottom-0 z-10 -mx-4 px-4 pt-2 pb-[max(0.75rem,env(safe-area-inset-bottom))] bg-[#0c0e12]/95 backdrop-blur-sm border-t border-white/[0.06] sm:static sm:mx-0 sm:px-0 sm:pt-1 sm:pb-0 sm:bg-transparent sm:backdrop-blur-none sm:border-0">
        <button
          type="button"
          onclick={handleNavigate}
          disabled={!canLaunch}
          class="w-full h-12 bg-white hover:bg-zinc-200 disabled:opacity-40 disabled:cursor-not-allowed active:scale-[0.99] text-black font-black text-xs sm:text-sm rounded-2xl shadow-xl flex items-center justify-center gap-2 transition-all cursor-pointer outline-none focus-visible:ring-2 focus-visible:ring-white/50"
        >
          <span class="truncate">
            {#if !activeRoleInfo.allTatami && hostOnline && selectedEventId && tatamis.length === 0}
              Belum ada tatami tersedia untuk event ini
            {:else}
              Buka {activeRoleInfo.title}{activeRoleInfo.allTatami ? "" : ` • Tatami ${selectedTatami}`}
            {/if}
          </span>
          {#if canLaunch}
            <svg class="w-4 h-4 text-black shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true">
              <path stroke-linecap="round" stroke-linejoin="round" d="M14 5l7 7m0 0l-7 7m7-7H3"/>
            </svg>
          {/if}
        </button>
      </div>
    {/if}
  </main>

  <!-- Clean Minimal Footer -->
  <footer class="max-w-3xl mx-auto w-full pt-3.5 border-t border-white/[0.08] flex flex-wrap items-center justify-between gap-2 text-[11px] text-zinc-400 shrink-0">
    <div class="flex items-center gap-2">
      <span class="text-zinc-500">Host:</span>
      <span class="font-mono text-zinc-300 break-all">{hostUrl || "http://127.0.0.1:8000"}</span>
    </div>
    <span class="text-zinc-500">Ambrilindo Venue System</span>
  </footer>
</div>
</div>
