<script lang="ts">
  import { locale, t } from "$lib/i18n.svelte";
  import { onMount, onDestroy } from "svelte";
  import { page } from "$app/state";
  import VenueHeader from "$lib/components/VenueHeader.svelte";
  import { apiCall } from "$lib/api_client";
  import { getSharedAudioContext } from "$lib/sounds";
  import { connectTatamiSocket, type TatamiSocket } from "$lib/liveSync";
  import type { MarshallingOverview, TatamiQueue, UrgentCall, SubmitUrgentCallPayload } from "$lib/types";
  import { openEvent, type ListedEvent } from "$lib/openEvent";

  let overview = $state<MarshallingOverview | null>(null);
  let isLoading = $state(true);
  let httpOk = $state(false);
  let isSendingCall = $state(false);
  let currentTime = $state(new Date().toLocaleTimeString(locale(), { hour: "2-digit", minute: "2-digit", second: "2-digit" }));
  let timerInterval: any = null;
  let refreshInterval: any = null;
  let socket: TatamiSocket | null = null;
  let isLive = $state(false);

  // Active announcement state
  let activeUrgentCall = $state<UrgentCall | null>(null);
  let announcementDismissTimer: any = null;

  const CALL_TYPE_PRESETS = $derived([
    t("Masuk ke area tatami"),
    t("Bersiap, pemanasan"),
    t("Panggilan terakhir, 1 menit lagi"),
    t("Periksa perlengkapan dan timbang badan"),
    t("Segera lapor ke meja panggilan"),
  ]);

  // Marshall Call Modal
  let isCallModalOpen = $state(false);
  let modalTatamiNumber = $state(1);
  let modalAthleteName = $state("");
  let modalContingent = $state("");
  let modalCallType = $state("");
  let modalError = $state("");

  // Event from the portal link (?event= / ?event_id=); without it, the event open on the main laptop.
  let eventId = $state<number>(
    parseInt(page.url.searchParams.get("event") || page.url.searchParams.get("event_id") || "0") || 0
  );

  async function resolveEvent() {
    if (eventId) return;
    try {
      eventId = openEvent((await apiCall<ListedEvent[]>("get_events", {})) ?? [])?.id ?? eventId;
    } catch (_) {}
  }

  // Live state arrives several times a second while timers run on every tatami. The queue
  // only changes when a tatami opens another match or a bracket changes, so refresh then
  // (coalesced), not on every message.
  const lastMatchByTatami: Record<number, number | null> = {};
  let refreshTimer: ReturnType<typeof setTimeout> | null = null;
  function scheduleRefresh(delay = 800) {
    if (refreshTimer) return;
    refreshTimer = setTimeout(() => {
      refreshTimer = null;
      loadData(false);
    }, delay);
  }

  onMount(async () => {
    // Clock
    timerInterval = setInterval(() => {
      currentTime = new Date().toLocaleTimeString(locale(), { hour: "2-digit", minute: "2-digit", second: "2-digit" });
    }, 1000);

    // Initial Load
    await resolveEvent();
    await loadData();

    // Fallback polling (also covers a link that dropped without notice)
    refreshInterval = setInterval(() => {
      loadData(false);
    }, 15000);

    // WebSocket Connection
    setupWebSocket();
  });

  onDestroy(() => {
    if (timerInterval) clearInterval(timerInterval);
    if (refreshInterval) clearInterval(refreshInterval);
    if (announcementDismissTimer) clearTimeout(announcementDismissTimer);
    if (refreshTimer) clearTimeout(refreshTimer);
    socket?.close();
    socket = null;
  });

  async function loadData(showSpinner = true) {
    if (showSpinner) isLoading = true;
    try {
      if (!eventId) {
        await resolveEvent();
        if (!eventId) {
          httpOk = false;
          return;
        }
      }
      overview = await apiCall<MarshallingOverview>("get_marshalling_overview", {
        eventId,
        event_id: eventId,
      });
      httpOk = true;
    } catch (e) {
      httpOk = false;
      console.warn("Failed to load marshalling overview:", e);
    } finally {
      if (showSpinner) isLoading = false;
    }
  }

  function setupWebSocket() {
    socket = connectTatamiSocket(
      "marshalling",
      0,
      (msg) => {
        isLive = true;
        if (!msg || typeof msg !== "object") return;
        const type = msg.type || msg.payload?.type;
        if (type === "urgent_call") {
          triggerUrgentCallAnnouncement(msg.type ? msg : msg.payload);
        } else if (type === "bracket_updated") {
          scheduleRefresh();
        } else if (type === "tatami_live_state") {
          const d = msg.payload || msg.data || {};
          const t = Number(d.tatami);
          const m = d.matchId ? Number(d.matchId) : null;
          if (t && lastMatchByTatami[t] !== m) {
            lastMatchByTatami[t] = m;
            scheduleRefresh();
          }
        }
      },
      () => {
        isLive = true;
        loadData(false); // catch up on what changed while offline
      },
      () => (isLive = false),
      { staleMs: 15000, onStale: () => loadData(false) }
    );
  }

  // Web Audio Synth Stadium Chime (C5 -> E5 -> G5 ramp)
  function playStadiumChime() {
    try {
      const ctx = getSharedAudioContext();
      if (!ctx) return;

      const notes = [523.25, 659.25, 783.99, 1046.50]; // C5, E5, G5, C6
      notes.forEach((freq, idx) => {
        const osc = ctx.createOscillator();
        const gain = ctx.createGain();

        osc.type = "sine";
        osc.frequency.setValueAtTime(freq, ctx.currentTime + idx * 0.22);

        gain.gain.setValueAtTime(0.001, ctx.currentTime + idx * 0.22);
        gain.gain.exponentialRampToValueAtTime(0.28, ctx.currentTime + idx * 0.22 + 0.05);
        gain.gain.exponentialRampToValueAtTime(0.001, ctx.currentTime + idx * 0.22 + 0.55);

        osc.connect(gain);
        gain.connect(ctx.destination);
        osc.onended = () => {
          try {
            osc.disconnect();
            gain.disconnect();
          } catch {}
        };

        osc.start(ctx.currentTime + idx * 0.22);
        osc.stop(ctx.currentTime + idx * 0.22 + 0.6);
      });
    } catch (e) {
      console.warn("Audio chime error:", e);
    }
  }

  function triggerUrgentCallAnnouncement(call: any) {
    activeUrgentCall = {
      id: String(Date.now()),
      tatami_number: call.tatami_number,
      athlete_name: call.athlete_name,
      contingent: call.contingent,
      message: call.message,
      timestamp: call.timestamp || new Date().toISOString(),
    };

    playStadiumChime();

    if (announcementDismissTimer) clearTimeout(announcementDismissTimer);
    announcementDismissTimer = setTimeout(() => {
      activeUrgentCall = null;
    }, 16000);
  }

  function openManualCallModal() {
    modalTatamiNumber = overview?.tatamis?.[0]?.tatami_number ?? 1;
    modalAthleteName = "";
    modalContingent = "";
    modalCallType = CALL_TYPE_PRESETS[0];
    modalError = "";
    isCallModalOpen = true;
  }

  function openTatamiCallModal(tQueue: TatamiQueue) {
    modalTatamiNumber = tQueue.tatami_number;
    modalCallType = CALL_TYPE_PRESETS[0];
    modalError = "";
    if (tQueue.next_match) {
      modalAthleteName = `${tQueue.next_match.atlet1_nama} & ${tQueue.next_match.atlet2_nama}`;
      modalContingent = `${tQueue.next_match.atlet1_kontingen} / ${tQueue.next_match.atlet2_kontingen}`;
    } else {
      modalAthleteName = "";
      modalContingent = "";
    }
    isCallModalOpen = true;
  }

  async function handleSendUrgentCall() {
    if (isSendingCall) return;
    if (!modalAthleteName.trim()) {
      modalError = t("Isi dulu nama atlet atau nomor partainya.");
      return;
    }

    const payload: SubmitUrgentCallPayload = {
      tatami_number: modalTatamiNumber,
      athlete_name: modalAthleteName.trim(),
      contingent: modalContingent.trim() || "-",
      message: modalCallType || CALL_TYPE_PRESETS[0],
    };

    modalError = "";
    isSendingCall = true;
    try {
      await apiCall("broadcast_urgent_call", { input: payload });
      isCallModalOpen = false;
      modalAthleteName = "";
      modalContingent = "";
    } catch (e: any) {
      modalError = t("Panggilan belum terkirim. Coba lagi.");
    } finally {
      isSendingCall = false;
    }
  }

  let tatamiGridClass = $derived.by(() => {
    const n = overview?.tatamis?.length ?? 0;
    if (n <= 1) return "grid-cols-1 max-w-xl mx-auto";
    if (n === 2) return "grid-cols-1 md:grid-cols-2 max-w-5xl mx-auto";
    if (n === 3) return "grid-cols-1 md:grid-cols-2 lg:grid-cols-3";
    return "grid-cols-1 md:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4";
  });

</script>

<svelte:head>
  <title>{t("Panggilan atlet")}</title>
  <meta name="viewport" content="width=device-width, initial-scale=1.0, maximum-scale=1.0, user-scalable=no" />
</svelte:head>

<svelte:window
  onkeydown={(e) => {
    if (e.key === "Escape" && isCallModalOpen) isCallModalOpen = false;
  }}
/>

<div class="h-screen w-screen bg-[#0d0e12] text-zinc-100 flex flex-col overflow-hidden font-sans select-none touch-manipulation">
  <!-- Top Stadium Header -->
  <VenueHeader role={t("Panggilan atlet")} status={isLive ? "live" : typeof navigator !== "undefined" && navigator.onLine === false ? "offline" : httpOk ? "backup" : "connecting"}
    match={overview?.event_name ?? ""} onRefresh={() => loadData(true)} refreshing={isLoading} fullscreen>
    <span class="hidden md:block px-4 py-1.5 rounded-xl bg-[#0d0e12] border border-white/10 text-xl font-black text-amber-300 tabular-nums">{currentTime}</span>
    <button type="button" onclick={openManualCallModal} class="h-11 px-4 shrink-0 rounded-xl bg-red-600 hover:bg-red-500 text-white text-sm font-black flex items-center gap-2 active:scale-95 transition cursor-pointer">
      <svg class="w-5 h-5 shrink-0" fill="none" stroke="currentColor" viewBox="0 0 24 24" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M3 11l18-5v12L3 13v-2zm8.6 5.8a3 3 0 11-5.8-1.6" /></svg>
      <span>{t("Panggil", { ctx: "tombol" })}</span>
    </button>
  </VenueHeader>

  <!-- Urgent Announcement Callout Banner -->
  {#if activeUrgentCall}
    <div class="bg-gradient-to-r from-red-700 via-red-600 to-red-700 p-3.5 shadow-2xl flex items-center justify-between text-white animate-in slide-in-from-top duration-200 shrink-0">
      <div class="flex items-center space-x-3 max-w-5xl mx-auto">
        <svg class="w-8 h-8 shrink-0" fill="none" stroke="currentColor" viewBox="0 0 24 24" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M3 11l18-5v12L3 13v-2zm8.6 5.8a3 3 0 11-5.8-1.6" /></svg>
        <div>
          <div class="text-sm font-black text-white">
            {t("Panggilan ke Tatami {number}", { number: activeUrgentCall.tatami_number })}
          </div>
          <div class="text-base sm:text-lg font-black tracking-tight leading-tight">
            <span>{activeUrgentCall.athlete_name}</span>
            {#if activeUrgentCall.contingent && activeUrgentCall.contingent !== "-"}<span class="text-amber-100 font-normal text-sm">({activeUrgentCall.contingent})</span>{/if}
            </div>
          <div class="text-base font-bold">{activeUrgentCall.message}
          </div>
        </div>
      </div>
      <button
        type="button"
        onclick={() => (activeUrgentCall = null)}
        class="px-3 h-11 rounded-lg bg-black/30 hover:bg-black/50 text-white text-[13px] leading-4 font-bold"
      >
        {t("Tutup")}
      </button>
    </div>
  {/if}

  <!-- Multi-Tatami Live Board Columns -->
  <main class="flex-1 overflow-x-auto overflow-y-auto p-4 md:p-6">
    {#if isLoading && !overview}
      <div class="h-full flex items-center justify-center text-zinc-400 text-sm">
        {t("Membuka antrean…")}
      </div>
    {:else if !overview || overview.tatamis.length === 0}
      <div class="h-full flex items-center justify-center text-zinc-400 font-medium text-sm">
        {t("Event ini belum punya tatami")}
      </div>
    {:else}
      <div class="grid {tatamiGridClass} gap-4 md:gap-5">
        {#each overview.tatamis as tQueue}
          <div class="rounded-2xl bg-[#14161b] border border-white/[0.08] flex flex-col justify-between overflow-hidden shadow-2xl">
            <!-- Tatami Court Header -->
            <div class="px-5 py-3.5 bg-gradient-to-r from-[#1c1f26] to-[#14161b] border-b border-white/[0.08] flex items-center justify-between">
              <div class="flex items-center space-x-2.5">
                <span class="text-xl font-black text-white">
                  {t("Tatami {number}", { number: tQueue.tatami_number })}
                </span>
              </div>

              {#if tQueue.current_match}
                <span class="px-2.5 py-0.5 rounded-full bg-emerald-500/20 border border-emerald-500/40 text-[13px] leading-4 font-bold text-emerald-400 flex items-center space-x-1">
                  <span class="w-1.5 h-1.5 rounded-full bg-emerald-400 animate-pulse"></span>
                  <span>{t("Bertanding")}</span>
                </span>
              {:else}
                <span class="px-2 py-0.5 rounded text-[13px] leading-4 bg-white/[0.05] text-zinc-400">
                  {t("Kosong")}
                </span>
              {/if}
            </div>

            <!-- Body Stack: Current Match -> On-Deck -> In-Hole -->
            <div class="p-4 space-y-3.5 flex-1 overflow-y-auto">
              <!-- 1. LIVE / CURRENT MATCH -->
              <div class="rounded-xl border p-3.5 transition {tQueue.current_match ? 'bg-emerald-950/20 border-emerald-500/40 shadow-md' : 'bg-white/[0.02] border-white/[0.06]'}">
                <div class="flex items-center justify-between text-[13px] leading-4 font-bold mb-2">
                  <span class="text-emerald-400 flex items-center space-x-1">
                    <span>{t("Sedang bertanding")}</span>
                  </span>
                  {#if tQueue.current_match?.kode}
                    <span class="text-zinc-400">{tQueue.current_match.kode}</span>
                  {/if}
                </div>

                {#if tQueue.current_match}
                  <div class="text-[13px] leading-4 font-bold text-white mb-2 truncate">
                    {tQueue.current_match.category_name}
                  </div>

                  <!-- Combatants Capsule -->
                  <div class="space-y-1.5 text-[13px] leading-4">
                    <!-- AKA -->
                    <div class="p-2 rounded-lg bg-red-950/40 border border-red-500/30 flex items-center justify-between">
                      <div class="min-w-0 flex-1">
                        <div class="font-bold text-red-200 truncate">{tQueue.current_match.atlet1_nama}</div>
                        <div class="text-[13px] leading-4 text-red-300/80 truncate">{tQueue.current_match.atlet1_kontingen}</div>
                      </div>
                      <span class="px-1.5 py-0.5 rounded bg-red-600 text-white text-[13px] leading-4 font-black">AKA</span>
                    </div>

                    <!-- AO -->
                    <div class="p-2 rounded-lg bg-blue-950/40 border border-blue-500/30 flex items-center justify-between">
                      <div class="min-w-0 flex-1">
                        <div class="font-bold text-blue-200 truncate">{tQueue.current_match.atlet2_nama}</div>
                        <div class="text-[13px] leading-4 text-blue-300/80 truncate">{tQueue.current_match.atlet2_kontingen}</div>
                      </div>
                      <span class="px-1.5 py-0.5 rounded bg-blue-600 text-white text-[13px] leading-4 font-black">AO</span>
                    </div>
                  </div>
                {:else}
                  <div class="py-3 text-center text-[13px] leading-4 text-zinc-400">
                    {t("Belum ada")}
                  </div>
                {/if}
              </div>

              <!-- 2. ON-DECK / PANGGILAN 1 -->
              <div class="rounded-xl border p-3.5 transition {tQueue.next_match ? 'bg-amber-950/20 border-amber-500/40 shadow-md' : 'bg-white/[0.02] border-white/[0.06]'}">
                <div class="flex items-center justify-between text-[13px] leading-4 font-bold mb-2">
                  <span class="text-amber-400 flex items-center space-x-1">
                    <span>{t("Berikutnya, siap di tatami")}</span>
                  </span>
                  {#if tQueue.next_match?.kode}
                    <span class="text-zinc-400">{tQueue.next_match.kode}</span>
                  {/if}
                </div>

                {#if tQueue.next_match}
                  <div class="text-[13px] leading-4 font-bold text-white mb-2 truncate">
                    {tQueue.next_match.category_name}
                  </div>

                  <!-- Combatants Capsule -->
                  <div class="space-y-1.5 text-[13px] leading-4">
                    <div class="p-1.5 rounded-lg bg-[#181a20] border border-white/[0.06] flex items-center justify-between">
                      <div class="min-w-0 flex-1">
                        <div class="font-bold text-zinc-200 truncate">{tQueue.next_match.atlet1_nama}</div>
                        <div class="text-[13px] leading-4 text-zinc-400 truncate">{tQueue.next_match.atlet1_kontingen}</div>
                      </div>
                      <span class="px-1 py-px rounded bg-red-600/30 text-red-300 border border-red-500/40 text-[13px] leading-4 font-bold">AKA</span>
                    </div>

                    <div class="p-1.5 rounded-lg bg-[#181a20] border border-white/[0.06] flex items-center justify-between">
                      <div class="min-w-0 flex-1">
                        <div class="font-bold text-zinc-200 truncate">{tQueue.next_match.atlet2_nama}</div>
                        <div class="text-[13px] leading-4 text-zinc-400 truncate">{tQueue.next_match.atlet2_kontingen}</div>
                      </div>
                      <span class="px-1 py-px rounded bg-blue-600/30 text-blue-300 border border-blue-500/40 text-[13px] leading-4 font-bold">AO</span>
                    </div>
                  </div>
                {:else}
                  <div class="py-2 text-center text-[13px] leading-4 text-zinc-400">
                    {t("Belum ada")}
                  </div>
                {/if}
              </div>

              <!-- 3. IN-HOLE / PANGGILAN 2 & PREPARATION QUEUE -->
              <div>
                <div class="text-[13px] leading-4 font-bold text-zinc-400 mb-2 flex items-center justify-between">
                  <span>{t("Antrean")}</span>
                  <span>{t("{n} partai", { n: tQueue.upcoming_matches.length })}</span>
                </div>

                {#if tQueue.upcoming_matches.length === 0}
                  <div class="py-2 text-center text-[13px] leading-4 text-zinc-400">
                    {t("Kosong")}
                  </div>
                {:else}
                  <div class="space-y-1.5 text-[13px] leading-4">
                    {#each tQueue.upcoming_matches as bout, bIdx}
                      <div class="p-2 rounded-lg bg-[#181a20] border border-white/[0.05] flex items-center justify-between">
                        <div class="min-w-0 flex-1 pr-2">
                          <div class="font-semibold text-zinc-300 truncate">
                            {bout.atlet1_nama} <span class="text-zinc-400 font-normal">{t("vs")}</span> {bout.atlet2_nama}
                          </div>
                          <div class="text-[13px] leading-4 text-zinc-400 truncate mt-0.5">
                            {bout.category_name}
                          </div>
                        </div>

                        <span class="px-1.5 py-0.5 rounded text-[13px] leading-4 font-bold {bIdx === 0 ? 'bg-blue-500/20 text-blue-300 border border-blue-500/30' : 'bg-white/[0.05] text-zinc-400'}">
                          {bIdx === 0 ? t("Bersiap") : t("Ke-{n}", { n: bIdx + 2 })}
                        </span>
                      </div>
                    {/each}
                  </div>
                {/if}
              </div>
            </div>

            <!-- Footer / Quick Tatami Summon Trigger -->
            <div class="p-3 bg-[#111214] border-t border-white/[0.06] text-center">
              <button
                type="button"
                disabled={!tQueue.next_match}
                onclick={() => openTatamiCallModal(tQueue)}
                class="w-full h-11 px-3 rounded-xl text-[13px] leading-4 font-bold transition flex items-center justify-center space-x-1.5 {tQueue.next_match
                  ? 'bg-white/[0.07] hover:bg-white/[0.14] text-zinc-200 hover:text-white cursor-pointer'
                  : 'bg-white/[0.02] text-zinc-400 cursor-not-allowed'}"
              >
                <span>{tQueue.next_match ? t("Panggil partai berikutnya") : t("Belum ada yang dipanggil")}</span>
              </button>
            </div>
          </div>
        {/each}
      </div>
    {/if}
  </main>

  <!-- MARSHALL CALL MODAL -->
  {#if isCallModalOpen}
    <div
      role="presentation"
      onclick={(e) => {
        if (e.target === e.currentTarget) isCallModalOpen = false;
      }}
      class="fixed inset-0 z-50 bg-black/80 backdrop-blur-xs flex items-center justify-center p-4 animate-in fade-in duration-100"
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-label={t("Panggil atlet")}
        class="bg-[#181a20] border border-[#2b2d31] rounded-2xl w-full max-w-md shadow-2xl overflow-hidden flex flex-col"
      >
        <!-- Header -->
        <div class="px-5 py-4 border-b border-[#2b2d31] flex items-center justify-between">
          <div class="flex items-center space-x-2">
            <svg class="w-5 h-5 shrink-0" fill="none" stroke="currentColor" viewBox="0 0 24 24" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M3 11l18-5v12L3 13v-2zm8.6 5.8a3 3 0 11-5.8-1.6" /></svg>
            <h3 class="text-lg font-black text-white">{t("Panggil atlet")}</h3>
          </div>
          <button
            type="button"
            onclick={() => (isCallModalOpen = false)}
            aria-label={t("Tutup")}
            class="w-11 h-11 rounded-lg bg-zinc-800 hover:bg-zinc-700 text-zinc-400 hover:text-white flex items-center justify-center text-sm font-bold cursor-pointer"
          >
            <svg class="w-5 h-5 mx-auto" fill="none" stroke="currentColor" viewBox="0 0 24 24" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2.2" d="M6 18L18 6M6 6l12 12" /></svg>
          </button>
        </div>

        <!-- Form -->
        <div class="p-5 space-y-4 text-sm">
          {#if modalError}
            <div class="rounded-xl px-3 py-2 bg-rose-500/15 border border-rose-500/40 text-rose-200 text-[13px] leading-4 font-semibold">
              {modalError}
            </div>
          {/if}
          <div>
            <label for="call-tatami" class="block font-bold text-zinc-300 mb-1">{t("Ke tatami")}</label>
            <select
              id="call-tatami"
              bind:value={modalTatamiNumber}
              class="w-full bg-[#111214] border border-[#2b2d31] rounded-xl px-3 h-11 text-zinc-200 focus:outline-none focus:border-red-500"
            >
              {#each (overview?.tatamis || [{ tatami_number: 1 }, { tatami_number: 2 }, { tatami_number: 3 }, { tatami_number: 4 }]) as it}
                <option value={it.tatami_number}>{t("Tatami {number}", { number: it.tatami_number })}</option>
              {/each}
            </select>
          </div>

          <div>
            <label for="call-athlete" class="block font-bold text-zinc-300 mb-1">{t("Nama atlet atau nomor partai")}</label>
            <input
              id="call-athlete"
              type="text"
              bind:value={modalAthleteName}
              placeholder={t("Contoh: Ahmad Fauzi")}
              class="w-full bg-[#111214] border border-[#2b2d31] rounded-xl px-3 h-11 text-zinc-200 placeholder-zinc-500 focus:outline-none focus:border-red-500 select-text"
            />
          </div>

          <div>
            <label for="call-contingent" class="block font-bold text-zinc-300 mb-1">{t("Kontingen (boleh kosong)")}</label>
            <input
              id="call-contingent"
              type="text"
              bind:value={modalContingent}
              placeholder={t("Contoh: Jawa Timur")}
              class="w-full bg-[#111214] border border-[#2b2d31] rounded-xl px-3 h-11 text-zinc-200 placeholder-zinc-500 focus:outline-none focus:border-red-500 select-text"
            />
          </div>

          <div>
            <label for="call-preset" class="block font-bold text-zinc-300 mb-1">{t("Pesan")}</label>
            <select
              id="call-preset"
              bind:value={modalCallType}
              class="w-full bg-[#111214] border border-[#2b2d31] rounded-xl px-3 h-11 text-zinc-200 focus:outline-none focus:border-red-500"
            >
              {#each CALL_TYPE_PRESETS as preset}
                <option value={preset}>{preset}</option>
              {/each}
            </select>
          </div>
        </div>

        <!-- Footer -->
        <div class="px-5 py-4 border-t border-[#2b2d31] flex items-center justify-end space-x-2 bg-[#14161b]">
          <button
            type="button"
            onclick={() => (isCallModalOpen = false)}
            class="px-4 h-11 rounded-xl bg-zinc-800 hover:bg-zinc-700 text-zinc-300 text-[13px] leading-4 font-bold transition"
          >
            {t("Batal")}
          </button>
          <button
            type="button"
            onclick={handleSendUrgentCall}
            disabled={isSendingCall}
            class="px-5 h-11 rounded-xl bg-red-600 hover:bg-red-500 disabled:opacity-50 text-white text-[13px] leading-4 font-bold transition shadow-md active:scale-95 flex items-center space-x-1"
          >
            <span>{isSendingCall ? t("Memanggil…") : t("Panggil", { ctx: "tombol" })}</span>
          </button>
        </div>
      </div>
    </div>
  {/if}
</div>
