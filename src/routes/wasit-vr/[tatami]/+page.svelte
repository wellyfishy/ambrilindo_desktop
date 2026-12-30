<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import { hostWords } from "$lib/host_words";
  // VR referee tablet (as in Ambrilindo Local): shows each corner's open request
  // from the coach and decides it: ACCEPT (+the value asked for), DECLINE (card
  // lost) or MINAI (inconclusive, card kept). Both corners can be under review at
  // once. Everything comes from the control panel's live state, so match changes
  // and reconnects show the latest data straight away.
  import { onMount, onDestroy } from "svelte";
  import { page } from "$app/state";
  import VenueHeader from "$lib/components/VenueHeader.svelte";
  import {
    connectVrLink,
    emptyView,
    mergeLiveState,
    sendVrDecision,
    formatClock,
    POINT_NAME,
    type LinkStatus,
    type VrLink,
    type VrSide,
    type VrView,
  } from "$lib/vrLink";

  let tatamiNumber = $derived(Number(page.params.tatami || "1"));

  let view = $state<VrView>(emptyView(1));
  let status = $state<LinkStatus>("connecting");
  let link: VrLink | null = null;
  let now = $state(Date.now());
  let ticker: ReturnType<typeof setInterval> | null = null;

  // When this tablet first saw each open request (for the review stopwatch;
  // independent of the operator laptop's clock)
  const seenAt: Record<VrSide, { ts: number; at: number } | null> = { aka: null, ao: null };
  let seenTick = $state(0);

  // Decision sent, waiting for the control panel to confirm it
  let sending = $state<{ aka: { decision: string; at: number } | null; ao: { decision: string; at: number } | null }>({ aka: null, ao: null });
  let sendError = $state<{ aka: string; ao: string }>({ aka: "", ao: "" });
  let acceptPoints = $state<{ aka: number; ao: number }>({ aka: 1, ao: 1 });
  const lastInProgressTs: Record<VrSide, number> = { aka: 0, ao: 0 };

  // Review log for this match
  interface LogRow {
    key: string;
    time: string;
    side: VrSide;
    asked?: number;
    decision: "accepted" | "rejected" | "minai";
    points?: number;
  }
  let log = $state<LogRow[]>([]);

  // Value the coach asked for, remembered for the log after the decision
  const askedFor: Record<VrSide, number | undefined> = { aka: undefined, ao: undefined };

  function applyState(data: any) {
    const prevMatch = view.matchId;
    view = mergeLiveState(view, data);
    if (prevMatch !== null && view.matchId !== prevMatch) {
      // New match on this tatami: start clean
      log = [];
      sending = { aka: null, ao: null };
      sendError = { aka: "", ao: "" };
      lastInProgressTs.aka = 0;
      lastInProgressTs.ao = 0;
      seenAt.aka = null;
      seenAt.ao = null;
    }
    for (const side of ["aka", "ao"] as const) {
      const req = view.requests[side];
      if (req && req.status === "in_progress") {
        if (!seenAt[side] || seenAt[side]!.ts !== req.timestamp) {
          seenAt[side] = { ts: req.timestamp, at: Date.now() };
          seenTick++;
        }
        if (lastInProgressTs[side] !== req.timestamp) {
          lastInProgressTs[side] = req.timestamp;
          acceptPoints = { ...acceptPoints, [side]: req.points && req.points >= 1 && req.points <= 3 ? req.points : 1 };
          sendError = { ...sendError, [side]: "" };
        }
      }
      if (req && req.status !== "in_progress") {
        const key = `${side}-${req.timestamp}-${req.status}`;
        if (!log.some((r) => r.key === key)) {
          const t = new Date();
          log = [
            {
              key,
              time: `${String(t.getHours()).padStart(2, "0")}:${String(t.getMinutes()).padStart(2, "0")}:${String(t.getSeconds()).padStart(2, "0")}`,
              side,
              asked: askedFor[side],
              decision: req.status,
              points: req.points,
            },
            ...log,
          ].slice(0, 20);
        }
      }
      if (req?.status === "in_progress") askedFor[side] = req.points;
      // Our decision has landed (or the request is gone): stop "sending"
      if (sending[side] && (!req || req.status !== "in_progress")) sending = { ...sending, [side]: null };
    }
  }

  async function decide(side: VrSide, decision: "accepted" | "rejected" | "minai", chosenPoints?: number) {
    const req = view.requests[side];
    if (!req || req.status !== "in_progress" || sending[side]) return;
    const pts = decision === "accepted" ? (chosenPoints ?? acceptPoints[side] ?? req.points ?? 1) : undefined;
    sendError = { ...sendError, [side]: "" };
    sending = { ...sending, [side]: { decision, at: Date.now() } };
    navigator.vibrate?.(decision === "accepted" ? [100, 50, 100] : [200]);
    const ok = await sendVrDecision(tatamiNumber, side, decision, pts, view.matchId);
    if (!ok) {
      sending = { ...sending, [side]: null };
      sendError = { ...sendError, [side]: t("Keputusan belum terkirim. Coba lagi.") };
    }
  }

  function elapsed(side: VrSide): string {
    void seenTick;
    const s = seenAt[side];
    if (!s) return "00:00";
    return formatClock(now - s.at);
  }

  onMount(() => {
    view = emptyView(tatamiNumber);
    link = connectVrLink("wasit-vr", tatamiNumber, applyState, (s) => (status = s));
    ticker = setInterval(() => (now = Date.now()), 500);
  });

  onDestroy(() => {
    link?.close();
    if (ticker) clearInterval(ticker);
  });


  function clearStuckSending(side: VrSide) {
    sending = { ...sending, [side]: null };
    sendError = { ...sendError, [side]: "" };
    link?.refresh();
  }

  let bothOpen = $derived(view.requests.aka?.status === "in_progress" && view.requests.ao?.status === "in_progress");

  // Decision table side: AO on the left, AKA on the right (as in Ambrilindo Local)
  const SIDES: { side: VrSide; label: string }[] = $derived([
    { side: "ao", label: t("AO (BIRU)") },
    { side: "aka", label: t("AKA (MERAH)") },
  ]);
</script>

<svelte:head>
  <title>{t("Wasit VR • Tatami {number}", { number: tatamiNumber })}</title>
  <meta name="viewport" content="width=device-width, initial-scale=1.0, maximum-scale=1.0, user-scalable=no" />
</svelte:head>

<div class="min-h-screen bg-[#0e1014] text-zinc-100 flex flex-col font-sans select-none touch-manipulation">
  <!-- Header -->
  <VenueHeader role={t("Wasit VR")} tatami={tatamiNumber} {status}
    match={[view.isTeamMatch && view.totalBouts > 0 ? t("Partai {no} dari {n}", { no: view.activeBoutRound, n: view.totalBouts }) : view.matchNumber ? t("Partai {no}", { no: view.matchNumber }) : "", hostWords(view.round), view.category].filter(Boolean).join(" · ")}
    onRefresh={() => link?.refresh()} fullscreen>
    <span class="hidden sm:inline px-3 py-1.5 rounded-lg bg-black/40 border border-white/10 text-base font-black tabular-nums">{formatClock(view.timerMs)}</span>
  </VenueHeader>

  <main class="flex-1 p-3 sm:p-4 flex flex-col gap-3">
    {#if view.hasData && !view.vrEnabled}
      <div class="rounded-xl border border-amber-500/40 bg-amber-500/10 text-amber-300 text-sm font-semibold px-4 py-2 text-center">
        {view.isKata ? t("Partai kata tidak memakai VR") : t("Nomor tanding ini tidak memakai VR")}
      </div>
    {/if}
    {#if bothOpen}
      <div class="rounded-xl border border-amber-400 bg-amber-500/15 text-amber-200 text-sm font-bold px-4 py-2 text-center animate-pulse">
        {t("AO dan AKA sama-sama meminta VR. Putuskan keduanya.")}
      </div>
    {/if}

    <div class="flex-1 grid grid-cols-1 md:grid-cols-2 gap-3">
      {#each SIDES as { side, label } (side)}
        {@const req = view.requests[side]}
        {@const corner = view[side]}
        {@const send = sending[side]}
        <section class="rounded-2xl border-2 bg-[#14161c] flex flex-col overflow-hidden {side === 'aka' ? 'border-red-600/60' : 'border-blue-600/60'}">
          <!-- Corner header -->
          <div class="flex items-center justify-between gap-2 px-4 py-3 {side === 'aka' ? 'bg-red-600' : 'bg-blue-600'}">
            <span class="font-black tracking-wide">{label}</span>
            {#if view.hasData && view.vrEnabled}
              <span class="px-2.5 py-1 rounded-full text-[13px] leading-4 font-black {corner.cardUsed ? 'bg-black/40 text-rose-200' : 'bg-white text-black'}">
                {corner.cardUsed ? t("Kartu hangus") : t("Kartu tersedia")}
              </span>
            {:else if !view.hasData}
              <span class="px-2.5 py-1 rounded-full text-[13px] leading-4 font-black bg-black/30 text-white/80">
                {t("Menunggu")}
              </span>
            {:else}
              <span class="px-2.5 py-1 rounded-full text-[13px] leading-4 font-black bg-black/30 text-white/80">
                {t("Tanpa VR")}
              </span>
            {/if}
          </div>
          <div class="px-4 pt-3 pb-2 flex items-end justify-between gap-3">
            <div class="min-w-0">
              {#if view.hasData}
                <div class="text-2xl font-black uppercase leading-tight truncate">{corner.name}</div>
                <div class="text-sm text-zinc-400 truncate">{corner.club || "-"}</div>
              {:else}
                <div class="text-lg font-bold text-zinc-400 truncate">{t("Menunggu partai dibuka")}</div>
              {/if}
            </div>
            <div class="text-4xl font-black font-mono shrink-0 {view.hasData ? 'text-white' : 'text-zinc-600'}">{view.hasData ? corner.score : "–"}</div>
          </div>

          <div class="flex-1 px-3 pb-3 flex flex-col gap-2 min-h-[16rem]">
            {#if !req}
              <!-- Standby -->
              <div class="flex-1 rounded-xl border border-dashed border-white/15 flex flex-col items-center justify-center gap-2 text-zinc-300 text-center px-4">
                <svg class="w-10 h-10" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="1.6" d="M15 10l4.55-2.28A1 1 0 0121 8.62v6.76a1 1 0 01-1.45.9L15 14M5 18h8a2 2 0 002-2V8a2 2 0 00-2-2H5a2 2 0 00-2 2v8a2 2 0 002 2z"/></svg>
                {#if corner.cardUsed}
                  <div class="text-base font-semibold text-rose-300">{t("Kartu VR {corner} sudah hangus", { corner: side === "aka" ? "AKA" : "AO" })}</div>
                {:else}
                  <div class="text-base font-semibold">{t("Belum ada permintaan dari pelatih {corner}", { corner: side === "aka" ? "AKA" : "AO" })}</div>
                {/if}
              </div>
            {:else if req.status === "in_progress"}
              <!-- Open request -->
              <div class="rounded-xl bg-amber-400 text-black px-4 py-3 flex items-center justify-between gap-3">
                <div>
                  <div class="text-[13px] leading-4 font-bold">{t("Permintaan pelatih")}</div>
                  <div class="text-2xl font-black leading-tight">
                    {req.points ? t("{name} ({n} poin)", { name: POINT_NAME[req.points], n: req.points }) : t("Video review")}
                  </div>
                </div>
                <div class="text-right">
                  <div class="text-[13px] leading-4 font-bold">{t("Sudah")}</div>
                  <div class="text-xl font-black font-mono">{elapsed(side)}</div>
                </div>
              </div>
              <!-- Open request: choose +1 / +2 / +3 and Accept, or Decline / Minai -->
              <div class="grid grid-cols-3 gap-2">
                {#each [1, 2, 3] as pts}
                  {@const chosen = acceptPoints[side] === pts}
                  {@const requested = req.points === pts}
                  <button
                    type="button"
                    onclick={() => (acceptPoints = { ...acceptPoints, [side]: pts })}
                    disabled={!!send}
                    class="py-2.5 rounded-xl border-2 font-black transition active:scale-95 disabled:opacity-50 {chosen ? 'bg-emerald-500/25 border-emerald-400 text-emerald-200 ring-1 ring-emerald-400/50' : 'bg-white/[0.03] border-white/10 text-zinc-300 hover:border-white/30'}"
                  >
                    <div class="text-lg font-mono leading-none">+{pts}</div>
                    <div class="text-[13px] leading-4 mt-1">{POINT_NAME[pts]}{requested ? " (diminta)" : ""}</div>
                  </button>
                {/each}
              </div>
              <button
                type="button"
                onclick={() => decide(side, "accepted", acceptPoints[side])}
                disabled={!!send}
                class="flex-1 min-h-[4.25rem] rounded-xl bg-emerald-600 hover:bg-emerald-500 disabled:opacity-50 text-white font-black text-xl transition active:scale-[0.98]"
              >
                {t("Terima, +{points} {name}", { points: acceptPoints[side], name: POINT_NAME[acceptPoints[side]] })}
              </button>
              <div class="grid grid-cols-2 gap-2">
                <button
                  type="button"
                  onclick={() => decide(side, "rejected")}
                  disabled={!!send}
                  class="min-h-[3.75rem] rounded-xl bg-rose-600 hover:bg-rose-500 disabled:opacity-50 text-white font-black text-base transition active:scale-[0.98]"
                >
                  {t("Tolak")}
                </button>
                <button
                  type="button"
                  onclick={() => decide(side, "minai")}
                  disabled={!!send}
                  class="min-h-[3.75rem] rounded-xl bg-amber-500 hover:bg-amber-400 disabled:opacity-50 text-black font-black text-base transition active:scale-[0.98]"
                >
                  {t("Minai (tidak terlihat)")}
                </button>
              </div>
              {#if sendError[side]}
                <div class="text-center text-sm font-bold text-rose-200 bg-rose-500/10 border border-rose-500/30 rounded-lg px-3 py-1.5">
                  {sendError[side]}
                </div>
              {:else if send}
                <div class="flex items-center justify-center gap-2 text-sm font-bold {now - send.at > 4000 ? 'text-rose-300 bg-rose-500/10 border border-rose-500/30 rounded-lg px-3 py-1.5' : 'text-zinc-400'}">
                  <span>{now - send.at > 4000 ? t("Panel skor belum menerima") : t("Mengirim keputusan…")}</span>
                  {#if now - send.at > 4000}
                    <button
                      type="button"
                      onclick={() => clearStuckSending(side)}
                      class="h-11 px-4 rounded-lg bg-white text-black font-black text-sm shrink-0 active:scale-95 transition"
                    >
                      {t("Kirim ulang")}
                    </button>
                  {/if}
                </div>
              {/if}
            {:else}
              <!-- Decision locked in (shown for a few seconds) -->
              <div class="flex-1 rounded-xl border-2 flex flex-col items-center justify-center gap-1 text-center px-4
                {req.status === 'accepted' ? 'border-emerald-500 bg-emerald-500/15 text-emerald-200' : req.status === 'rejected' ? 'border-rose-500 bg-rose-500/15 text-rose-200' : 'border-amber-500 bg-amber-500/15 text-amber-200'}">
                <div class="text-sm font-bold">{t("Keputusan {corner}", { corner: side === "aka" ? "AKA" : "AO" })}</div>
                <div class="text-3xl font-black">
                  {req.status === "accepted" ? t("Diterima{points}", { points: req.points ? `, +${req.points}` : "" }) : req.status === "rejected" ? t("Ditolak") : t("Minai")}
                </div>
                <div class="text-sm font-semibold">
                  {req.status === "rejected" ? t("Kartu VR hangus") : t("Kartu VR masih bisa dipakai")}
                </div>
              </div>
            {/if}
          </div>
        </section>
      {/each}
    </div>

    <!-- Review log for this match -->
    <section class="rounded-2xl border border-white/10 bg-[#14161c] overflow-hidden">
      <div class="px-4 py-2.5 text-sm font-bold text-zinc-300 border-b border-white/10">{t("Riwayat VR partai ini")}</div>
      {#if log.length === 0}
        <div class="px-4 py-3 text-sm text-zinc-400 text-center">{t("Belum ada")}</div>
      {:else}
        <table class="w-full text-sm">
          <tbody>
            {#each log as row (row.key)}
              <tr class="border-t border-white/5">
                <td class="px-4 py-2 font-mono text-zinc-400">{row.time}</td>
                <td class="px-2 py-2 font-black {row.side === 'aka' ? 'text-red-400' : 'text-blue-400'}">{row.side === "aka" ? "AKA" : "AO"}</td>
                <td class="px-2 py-2 text-zinc-300">{row.asked ? `${POINT_NAME[row.asked]} (${row.asked})` : "-"}</td>
                <td class="px-4 py-2 text-right font-black {row.decision === 'accepted' ? 'text-emerald-400' : row.decision === 'rejected' ? 'text-rose-400' : 'text-amber-300'}">
                  {row.decision === "accepted" ? t("Diterima{points}", { points: row.points ? `, +${row.points}` : "" }) : row.decision === "rejected" ? t("Ditolak") : t("Minai")}
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      {/if}
    </section>
  </main>
</div>
