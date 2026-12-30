<script lang="ts">
  import { LANGUAGE_LABEL, LANGUAGES, language, setLanguage, t } from "$lib/i18n.svelte";
  import Segmented from "$lib/components/Segmented.svelte";
  import { onMount } from "svelte";
  import type { EventItem, TatamiItem } from "$lib/types";
  import { getVenuePin, setVenuePin, venueFetch } from "$lib/api_client";
  import { openEvent } from "$lib/openEvent";

  let events = $state<EventItem[]>([]);
  let selectedEventId = $state<number | null>(null);
  let tatamis = $state<number[]>([]);
  let selectedTatami = $state<number>(1);
  let isLoading = $state(true);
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
    iconAccent: string;
    icon: string;
    getUrl: (tatami: number, eventId: number | null) => string;
    /** one screen for every tatami (no tatami in its link) */
    allTatami?: boolean;
  }

  // Per-tatami arena roles (8 roles -> clean 4x2 grid on desktop, 2x4 on portrait phone)
  const perTatamiRoles: RoleOption[] = $derived([
    {
      id: "wasit_vr",
      title: t("Wasit VR"),
      iconAccent: "bg-amber-500/15 text-amber-300 border-amber-500/25",
      icon: "video",
      getUrl: (t, e) => `/wasit-vr/${t}${e ? `?event=${e}` : ""}`,
    },
    {
      id: "coach_sup",
      title: t("Coach supervisor"),
      iconAccent: "bg-rose-500/15 text-rose-300 border-rose-500/25",
      icon: "card",
      getUrl: (t, e) => `/coach-supervisor/${t}${e ? `?event=${e}` : ""}`,
    },
    {
      id: "admin_control",
      title: t("Monitor stick juri"),
      iconAccent: "bg-purple-500/15 text-purple-300 border-purple-500/25",
      icon: "sliders",
      getUrl: (t, e) => `/admin-control/${t}${e ? `?event=${e}` : ""}`,
    },
    {
      id: "tatami_manager",
      title: t("Tatami manager"),
      iconAccent: "bg-zinc-500/15 text-zinc-200 border-white/15",
      icon: "shield",
      getUrl: (t, e) => `/tatami-manager/${t}${e ? `?event=${e}` : ""}`,
    },
    {
      id: "lo_kata",
      title: "LO",
      iconAccent: "bg-cyan-500/15 text-cyan-300 border-cyan-500/25",
      icon: "clipboard",
      getUrl: (t, e) => `/lo-kata/${t}${e ? `?event=${e}` : ""}`,
    },
    {
      id: "juri",
      title: t("Juri kata"),
      iconAccent: "bg-emerald-500/15 text-emerald-300 border-emerald-500/25",
      icon: "flag",
      getUrl: (t, e) => `/jury/${t}${e ? `?event=${e}` : ""}`,
    },
    {
      id: "admtatami",
      title: t("Panel skor"),
      iconAccent: "bg-blue-500/15 text-blue-300 border-blue-500/25",
      icon: "monitor",
      getUrl: (t, e) => `/control-panel?tatami=${t}${e ? `&event=${e}` : ""}`,
    },
    {
      id: "scoreboard",
      title: t("Scoreboard"),
      iconAccent: "bg-yellow-500/15 text-yellow-300 border-yellow-500/25",
      icon: "tv",
      getUrl: (t, e) => `/scoreboard?tatami=${t}${e ? `&event=${e}` : ""}`,
    },
  ]);

  // Venue-wide roles (2 roles -> clean 2-col row below)
  const allTatamiRoles: RoleOption[] = $derived([
    {
      id: "chief_referee",
      title: t("Chief referee"),
      iconAccent: "bg-violet-500/15 text-violet-300 border-violet-500/25",
      icon: "shield",
      allTatami: true,
      getUrl: (_t, e) => `/chief-referee${e ? `?event=${e}` : ""}`,
    },
    {
      id: "marshalling",
      title: t("Panggilan atlet"),
      iconAccent: "bg-orange-500/15 text-orange-300 border-orange-500/25",
      icon: "megaphone",
      allTatami: true,
      getUrl: (_t, e) => `/marshalling${e ? `?event=${e}` : ""}`,
    },
  ]);


  /** A screen of one tatami needs a tatami; the ones for every tatami only need the event. */
  const canOpen = (role: RoleOption) => hostOnline && !!selectedEventId && (role.allTatami || tatamis.length > 0);

  function open(role: RoleOption) {
    if (canOpen(role)) window.location.href = role.getUrl(selectedTatami, selectedEventId);
  }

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
          pinError = t("PIN salah. Lihat lagi PIN di laptop utama.");
        }
        return;
      }
      if (!res.ok) throw new Error(t("HTTP {status}", { status: res.status }));
      const json = await res.json();
      const rawList: EventItem[] = json.data || [];
      const evList = [...rawList].sort((a, b) => b.id - a.id);
      events = evList;
      serverReachable = true;
      pinRequired = false;
      pinError = "";
      loadError = "";
      if (evList.length > 0 && !evList.some((e) => e.id === selectedEventId)) {
        const first = openEvent(evList)!;
        selectedEventId = first.id;
        await loadTatamisForEvent(first.id);
      } else if (evList.length === 0) {
        selectedEventId = null;
        tatamis = [];
      }
    } catch {
      serverReachable = false;
      loadError = t("Belum tersambung ke laptop utama");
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
      pinError = t("Isi dulu PIN-nya.");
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
</script>

<svelte:head>
  <title>Ambrilindo</title>
  <meta name="viewport" content="width=device-width, initial-scale=1.0, maximum-scale=1.0, user-scalable=no" />
</svelte:head>

{#snippet roleIcon(icon: string)}
  {#if icon === "video"}
    <svg class="w-6 h-6" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
      <polygon points="23 7 16 12 23 17 23 7"/>
      <rect x="1" y="5" width="15" height="14" rx="2" ry="2"/>
    </svg>
  {:else if icon === "monitor"}
    <svg class="w-6 h-6" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
      <rect x="2" y="3" width="20" height="14" rx="2" ry="2"/>
      <line x1="8" y1="21" x2="16" y2="21"/>
      <line x1="12" y1="17" x2="12" y2="21"/>
    </svg>
  {:else if icon === "clipboard"}
    <svg class="w-6 h-6" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
      <path d="M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2"/>
      <rect x="8" y="2" width="8" height="4" rx="1" ry="1"/>
    </svg>
  {:else if icon === "card"}
    <svg class="w-6 h-6" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
      <rect x="6" y="3" width="12" height="18" rx="2"/>
      <path d="M9.5 12.5l2 2 3.5-4.5"/>
    </svg>
  {:else if icon === "flag"}
    <svg class="w-6 h-6" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
      <path d="M4 15s1-1 4-1 5 2 8 2 4-1 4-1V3s-1 1-4 1-5-2-8-2-4 1-4 1z"/>
      <line x1="4" y1="22" x2="4" y2="15"/>
    </svg>
  {:else if icon === "sliders"}
    <svg class="w-6 h-6" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
      <line x1="4" y1="21" x2="4" y2="14"/>
      <line x1="4" y1="10" x2="4" y2="3"/>
      <line x1="12" y1="21" x2="12" y2="12"/>
      <line x1="12" y1="8" x2="12" y2="3"/>
      <line x1="20" y1="21" x2="20" y2="16"/>
      <line x1="20" y1="12" x2="20" y2="3"/>
    </svg>
  {:else if icon === "tv"}
    <svg class="w-6 h-6" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
      <rect x="2" y="7" width="20" height="15" rx="2" ry="2"/>
      <polyline points="17 2 12 7 7 2"/>
    </svg>
  {:else if icon === "megaphone"}
    <svg class="w-6 h-6" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
      <path d="M3 11l18-5v12L3 13v-2z"/>
      <path d="M11.6 16.8a3 3 0 1 1-5.8-1.6"/>
    </svg>
  {:else}
    <svg class="w-6 h-6" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
      <path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"/>
    </svg>
  {/if}
{/snippet}

<!-- Scrolls on its own: the page shell around it is fixed to the screen height -->
<div class="flex-1 h-full w-full overflow-y-auto overscroll-contain bg-[#0c0e12] text-zinc-100 font-sans select-none touch-manipulation">
  <div class="min-h-full max-w-3xl mx-auto flex flex-col gap-6 p-4 sm:p-6">
    <!-- Always in English: who cannot read the page has to find it -->
    <div lang="en" class="flex items-center justify-end gap-2.5 [&_button]:h-11">
      <span class="text-sm font-semibold text-zinc-300" aria-hidden="true">{LANGUAGE_LABEL}</span>
      <Segmented label={LANGUAGE_LABEL} options={LANGUAGES} value={language()} onpick={setLanguage} />
    </div>
    <header class="flex items-center gap-3">
      <img src="/img/ambrilindo-mark.png" alt="" class="w-11 h-11 object-contain shrink-0" />
      <h1 class="flex-1 min-w-0 text-xl font-black text-white">Ambrilindo</h1>
      <div class="flex items-center gap-2 text-sm font-bold {hostOnline ? 'text-emerald-300' : 'text-amber-300'}" role="status">
        <span class="w-2.5 h-2.5 rounded-full {hostOnline ? 'bg-emerald-400' : 'bg-amber-300 animate-pulse'}"></span>
        {pinRequired ? t("Perlu PIN") : hostOnline ? t("Tersambung") : t("Menyambung…")}
      </div>
    </header>

    {#if pinRequired}
      <form onsubmit={submitVenuePin} class="w-full max-w-md mx-auto my-auto bg-[#13151b] border border-white/10 rounded-2xl p-5 flex flex-col gap-4">
        <label for="venue-pin-input" class="text-lg font-black text-white">{t("Masukkan PIN dari laptop utama")}</label>
        <input
          id="venue-pin-input"
          type="text"
          inputmode="numeric"
          autocomplete="one-time-code"
          bind:value={pinInput}
          aria-invalid={!!pinError}
          aria-describedby="venue-pin-error"
          class="w-full h-14 px-4 rounded-xl bg-[#181a22] border border-white/20 focus:border-white text-white text-2xl font-black tabular-nums tracking-[0.2em] outline-none select-text"
        />
        <div id="venue-pin-error" role="alert" class="text-sm font-semibold text-rose-300 empty:hidden">{pinError}</div>
        <button type="submit" disabled={submittingPin} class="h-12 rounded-xl bg-white hover:bg-zinc-200 active:scale-[0.98] disabled:opacity-40 text-black font-black text-base transition cursor-pointer">
          {submittingPin ? t("Memeriksa…") : t("Masuk")}
        </button>
      </form>
    {:else}
      <main class="flex flex-col gap-6">
        {#if events.length > 1}
          <section>
            <label for="event-select" class="block text-base font-black text-white mb-2">{t("Event")}</label>
            <select
              id="event-select"
              value={selectedEventId ?? ""}
              onchange={handleEventChange}
              class="w-full h-12 bg-[#181a22] border border-white/15 focus:border-white text-white text-base font-semibold px-3 rounded-xl outline-none cursor-pointer"
            >
              {#each events as ev (ev.id)}
                <option value={ev.id}>{ev.nama_event || t("Event {id}", { id: ev.id })}</option>
              {/each}
            </select>
          </section>
        {:else if events.length === 1}
          <div class="text-lg font-black text-white">{events[0].nama_event}</div>
        {:else}
          <div class="rounded-2xl bg-[#13151b] border border-white/10 p-6 text-center text-base font-bold text-zinc-200">
            {loadError || (serverReachable ? t("Belum ada event di laptop utama") : t("Mencari laptop utama…"))}
          </div>
        {/if}

        <section>
          <h2 class="text-base font-black text-white mb-2">{t("Tatami berapa?")}</h2>
          {#if tatamis.length === 0}
            <div class="h-14 flex items-center text-base font-semibold text-zinc-400">{serverReachable ? t("Event ini belum punya tatami") : t("Menunggu laptop utama")}</div>
          {:else}
            <div class="grid gap-2" style="grid-template-columns: repeat(auto-fit, minmax(64px, 1fr));">
              {#each tatamis as tNum (tNum)}
                <button
                  type="button"
                  aria-pressed={selectedTatami === tNum}
                  aria-label={t("Tatami {number}", { number: tNum })}
                  onclick={() => (selectedTatami = tNum)}
                  class="h-14 rounded-xl text-2xl font-black tabular-nums active:scale-95 transition cursor-pointer border-2 {selectedTatami === tNum
                    ? 'bg-white text-black border-white'
                    : 'bg-[#181a22] text-zinc-200 border-white/10 hover:border-white/40'}">{tNum}</button
                >
              {/each}
            </div>
          {/if}
        </section>

        {#each [[t("Mau buka apa?"), perTatamiRoles], [t("Untuk semua tatami"), allTatamiRoles]] as const as [title, roles] (title)}
          <section>
            <h2 class="text-base font-black text-white mb-2">{title}</h2>
            <div class="grid grid-cols-2 {roles.length > 2 ? 'sm:grid-cols-4' : ''} gap-2.5">
              {#each roles as role (role.id)}
                <button
                  type="button"
                  disabled={!canOpen(role)}
                  onclick={() => open(role)}
                  class="group min-h-[104px] p-3 rounded-2xl border-2 border-white/10 bg-[#13151b] text-left flex flex-col justify-between gap-3 cursor-pointer transition duration-150 hover:border-white/50 hover:-translate-y-0.5 active:scale-95 motion-reduce:transform-none disabled:opacity-40 disabled:pointer-events-none focus-visible:outline-none focus-visible:border-white"
                >
                  <span class="w-11 h-11 rounded-xl border flex items-center justify-center transition-transform duration-150 group-hover:scale-110 motion-reduce:transform-none {role.iconAccent}">{@render roleIcon(role.icon)}</span>
                  <span class="text-[15px] leading-5 font-black text-white">{role.title}</span>
                </button>
              {/each}
            </div>
          </section>
        {/each}
      </main>
    {/if}
  </div>
</div>
