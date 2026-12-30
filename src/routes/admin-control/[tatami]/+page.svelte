<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import { hostWords } from "$lib/host_words";
  // Admin Control: watch which buttons the 4 judges press on their sticks (mouse mode) for
  // one tatami, from any device. The kumite control panel scores the sticks and sends its
  // monitor as it computed it (stick_monitor), so this page shows exactly the same votes,
  // results and history, it never scores on its own. The shared socket reconnects by
  // itself; every (re)connect asks the control panel for its current state.
  import { onMount } from "svelte";
  import { page } from "$app/state";
  import { connectTatamiSocket, type TatamiSocket } from "$lib/liveSync";
  import { invoke, venueFetch } from "$lib/api_client";
  import { rowsFromStickLogs, type SideResult, type StickHistoryRow, type StickState } from "$lib/judgeSticks";
  import type { StickLogEntry } from "$lib/types";
  import JudgeStickMonitor from "$lib/components/JudgeStickMonitor.svelte";
  import VenueHeader from "$lib/components/VenueHeader.svelte";

  let tatamiNumber = $derived(Number(page.params.tatami || "1"));

  type LinkStatus = "connecting" | "live" | "offline";
  let linkStatus = $state<LinkStatus>("connecting");
  let socket: TatamiSocket | null = null;

  interface MonitorSnapshot {
    matchId: number | null;
    mouseMode: boolean;
    votes: StickState["votes"];
    aka: SideResult | null;
    ao: SideResult | null;
    hantei: boolean;
    hanteiTally: { aka: number; ao: number };
    timerRunning: boolean;
    checkMode: boolean;
    tested: string[];
    lastKey: string | null;
    history: StickHistoryRow[];
    at: number;
  }
  let monitor = $state<MonitorSnapshot | null>(null);
  let savedHistory = $state<StickHistoryRow[]>([]);
  let lastSavedFetchKey = "";

  // Match on the control panel (from its live state)
  let live = $state<{
    matchId: number | null;
    category: string;
    round: string;
    matchNumber: string;
    isKata: boolean;
    timerMs: number;
    isTimerRunning: boolean;
    aka: { name: string; contingent: string; score: number };
    ao: { name: string; contingent: string; score: number };
  } | null>(null);

  async function fetchSavedHistory(matchId: number | null) {
    const key = `${tatamiNumber}:${matchId ?? 0}`;
    if (key === lastSavedFetchKey) return;
    lastSavedFetchKey = key;
    try {
      const entries = await invoke<StickLogEntry[]>("get_stick_logs", {
        matchId: matchId && matchId > 0 ? matchId : null,
        tatamiNumber,
        limit: 200,
      });
      if (Array.isArray(entries)) {
        savedHistory = rowsFromStickLogs(entries);
      }
    } catch {}
  }

  function formatRound(raw: any): string {
    const s = String(raw ?? "").trim();
    if (!s) return "";
    const n = Number(s);
    if (!Number.isNaN(n) && s === String(n)) {
      return n === 4 ? t("Final") : n === 3 ? t("Semifinal") : t("Babak {r}", { r: n });
    }
    return hostWords(s);
  }

  function applyLive(d: any) {
    if (!d || Number(d.tatami) !== tatamiNumber) return;
    if (d.isClosed && !d.aka && !d.ao) return;
    const prevMatchId = live?.matchId ?? null;
    const nextMatchId = d.matchId ?? null;
    if (prevMatchId !== nextMatchId) {
      // Drop stale stick snapshot from the previous bout so old votes/history never linger
      monitor = null;
      savedHistory = [];
      lastSavedFetchKey = "";
    }
    live = {
      matchId: nextMatchId,
      category: String(d.category || ""),
      round: formatRound(d.round),
      matchNumber: d.matchNumber != null ? String(d.matchNumber) : "",
      isKata: !!d.isKata,
      timerMs: Number(d.timerMs) || 0,
      isTimerRunning: !!d.isTimerRunning,
      aka: { name: d.aka?.name || "AKA", contingent: d.aka?.contingent || "-", score: Number(d.aka?.score) || 0 },
      ao: { name: d.ao?.name || "AO", contingent: d.ao?.contingent || "-", score: Number(d.ao?.score) || 0 },
    };
    if (!d.isKata) fetchSavedHistory(nextMatchId);
  }

  function applyMonitor(msg: any) {
    if (Number(msg?.tatami) !== tatamiNumber || !msg.payload) return;
    monitor = msg.payload as MonitorSnapshot;
  }

  function clock(ms: number): string {
    const total = Math.max(0, Math.ceil(ms / 1000));
    return `${String(Math.floor(total / 60)).padStart(2, "0")}:${String(total % 60).padStart(2, "0")}`;
  }

  let isRefreshing = $state(false);
  async function fetchLiveState() {
    try {
      const res = await venueFetch(`/api/tatami/${tatamiNumber}/live-state?_t=${Date.now()}`, { cache: "no-store" });
      if (res.ok) {
        const json = await res.json();
        if (json?.data) applyLive(json.data);
      }
    } catch {}
  }

  async function handleManualRefresh() {
    isRefreshing = true;
    socket?.send({ type: "request_tatami_state", tatami: tatamiNumber });
    lastSavedFetchKey = "";
    await Promise.all([fetchLiveState(), fetchSavedHistory(live?.matchId ?? null)]);
    isRefreshing = false;
  }


  onMount(() => {
    fetchLiveState();
    fetchSavedHistory(null);
    socket = connectTatamiSocket(
      "admin-view",
      tatamiNumber,
      (msg) => {
        linkStatus = "live";
        if (msg?.type === "stick_monitor") applyMonitor(msg);
        else if (msg?.type === "tatami_live_state") applyLive(msg.payload || msg.data);
      },
      (sock) => {
        linkStatus = "live";
        // Every (re)connect: latest match and monitor from the control panel
        sock.send({ type: "request_tatami_state", tatami: tatamiNumber });
        fetchLiveState();
      },
      () => (linkStatus = typeof navigator !== "undefined" && navigator.onLine === false ? "offline" : "connecting"),
      { staleMs: 15000, onStale: (sock) => sock.send({ type: "request_tatami_state", tatami: tatamiNumber }) }
    );
    return () => socket?.close();
  });
</script>

<svelte:head>
  <title>{t("Monitor stick juri • Tatami {number}", { number: tatamiNumber })}</title>
  <meta name="viewport" content="width=device-width, initial-scale=1.0, maximum-scale=1.0, user-scalable=no" />
</svelte:head>

<div class="fixed inset-0 bg-[#0c0e12] text-zinc-100 flex flex-col select-none font-sans overflow-hidden">
  <!-- Header -->
  <VenueHeader role={t("Monitor stick juri")} tatami={tatamiNumber} status={linkStatus}
    match={live ? [live.matchNumber ? t("Partai {no}", { no: live.matchNumber }) : "", live.round, live.category].filter(Boolean).join(" · ") : ""}
    onRefresh={handleManualRefresh} refreshing={isRefreshing} fullscreen />


  <main class="flex-1 min-h-0 w-full max-w-5xl mx-auto p-3 sm:p-4 flex flex-col gap-3">
    <!-- Bout on the control panel: AO left, AKA right (operator's view) -->
    {#if live}
      <div class="grid grid-cols-[1fr_auto_1fr] items-stretch gap-2 shrink-0">
        <div class="rounded-xl border border-blue-500/40 bg-blue-950/30 px-3 py-2 flex items-center justify-between gap-2 min-w-0">
          <div class="min-w-0">
            <div class="text-[13px] leading-4 font-black text-blue-300">AO</div>
            <div class="text-sm font-black text-white uppercase truncate">{live.ao.name}</div>
            <div class="text-[13px] leading-4 text-zinc-400 truncate">{live.ao.contingent}</div>
          </div>
          <div class="text-3xl font-mono font-black text-blue-300 tabular-nums">{live.isKata ? "-" : live.ao.score}</div>
        </div>
        <div class="rounded-xl border px-3 py-2 flex flex-col items-center justify-center font-mono {live.isTimerRunning ? 'border-amber-500/60 bg-amber-500/10' : 'border-white/10 bg-[#13151b]'}">
          <div class="text-2xl font-black tabular-nums {live.isTimerRunning ? 'text-amber-300' : 'text-white'}">{clock(live.timerMs)}</div>
          <div class="text-[13px] leading-4 font-bold {live.isTimerRunning ? 'text-amber-300' : 'text-zinc-300'}">{live.isTimerRunning ? t("Berjalan") : t("Yame")}</div>
        </div>
        <div class="rounded-xl border border-red-500/40 bg-red-950/30 px-3 py-2 flex items-center justify-between gap-2 min-w-0">
          <div class="text-3xl font-mono font-black text-red-300 tabular-nums">{live.isKata ? "-" : live.aka.score}</div>
          <div class="min-w-0 text-right">
            <div class="text-[13px] leading-4 font-black text-red-300">AKA</div>
            <div class="text-sm font-black text-white uppercase truncate">{live.aka.name}</div>
            <div class="text-[13px] leading-4 text-zinc-400 truncate">{live.aka.contingent}</div>
          </div>
        </div>
      </div>
    {/if}

    <!-- Judge sticks, exactly as the control panel computed them -->
    {#if live?.isKata}
      <div class="flex-1 flex items-center justify-center p-4">
        <div class="text-lg font-black text-white text-center">{t("Partai kata tidak memakai stick juri")}</div>
      </div>
    {:else if !monitor && savedHistory.length === 0}
      <div class="flex-1 flex items-center justify-center p-4">
        <div class="max-w-md w-full rounded-2xl border border-white/[0.08] bg-[#13151b] p-7 text-center space-y-3 shadow-xl">
          <div class="w-12 h-12 rounded-2xl bg-purple-500/15 border border-purple-500/30 text-purple-300 mx-auto flex items-center justify-center">
            <svg class="w-6 h-6" fill="none" stroke="currentColor" viewBox="0 0 24 24" aria-hidden="true">
              <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M12 6V4m0 2a2 2 0 100 4m0-4a2 2 0 110 4m-6 8a2 2 0 100-4m0 4a2 2 0 110-4m0 4v2m0-6V4m6 6v10m6-2a2 2 0 100-4m0 4a2 2 0 110-4m0 4v2m0-6V4" />
            </svg>
          </div>
          <div>
            <h2 class="text-lg font-black text-white">
              {linkStatus === "live" ? t("Belum ada partai kumite") : t("Menyambung ke laptop utama…")}
            </h2>
          </div>
          <div class="pt-1">
            <button
              type="button"
              onclick={handleManualRefresh}
              class="h-11 px-5 rounded-xl bg-white/[0.06] hover:bg-white/[0.12] border border-white/10 text-sm font-bold text-zinc-200 transition cursor-pointer"
            >
              {isRefreshing ? t("Memuat…") : t("Muat ulang")}
            </button>
          </div>
        </div>
      </div>
    {:else if !monitor}
      <div class="px-3 py-2 rounded-xl bg-zinc-800/70 border border-white/10 text-zinc-300 text-sm font-semibold shrink-0">
        {t("Belum ada partai. Ini riwayat stick juri yang tersimpan.")}
      </div>
      <div class="admin-monitor flex-1 min-h-0 flex flex-col">
        <JudgeStickMonitor
          votes={[null, null, null, null]}
          aka={null}
          ao={null}
          hantei={false}
          hanteiTally={{ aka: 0, ao: 0 }}
          timerRunning={false}
          checkMode={false}
          tested={[]}
          lastKey={null}
          history={savedHistory}
          readOnly
          historyAlwaysOpen
        />
      </div>
    {:else}
      {#if !monitor.mouseMode}
        <div class="px-3 py-2 rounded-xl bg-amber-500/10 border border-amber-500/30 text-amber-300 text-sm font-semibold shrink-0">
          {t("Stick juri belum dinyalakan di panel skor")}
        </div>
      {/if}
      <div class="admin-monitor flex-1 min-h-0 flex flex-col">
        <JudgeStickMonitor
          votes={monitor.votes}
          aka={monitor.aka}
          ao={monitor.ao}
          hantei={monitor.hantei}
          hanteiTally={monitor.hanteiTally}
          timerRunning={monitor.timerRunning}
          checkMode={monitor.checkMode}
          tested={monitor.tested}
          lastKey={monitor.lastKey}
          history={monitor.history.length > 0 ? monitor.history : savedHistory}
          readOnly
          historyAlwaysOpen
        />
      </div>
    {/if}
  </main>
</div>

<style>
  /* Bigger than in the control panel: this screen is only the monitor */
  .admin-monitor :global(> div) {
    flex: 1;
    min-height: 0;
  }
</style>
