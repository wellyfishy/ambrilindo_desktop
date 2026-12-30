<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import { hostWords } from "$lib/host_words";
  // Coach supervisor tablet (as in Ambrilindo Local): one tap on 1 / 2 / 3 asks
  // for a Video Review of that value for a corner. The VR referee decides on the
  // VR tablet; everything shown here comes from the control panel's live state,
  // so it follows match changes and reconnects at once.
  import { onMount, onDestroy } from "svelte";
  import { page } from "$app/state";
  import VenueHeader from "$lib/components/VenueHeader.svelte";
  import {
    connectVrLink,
    emptyView,
    mergeLiveState,
    sendVrDecision,
    sendVrRequest,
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

  // Which corners this tablet shows (each coach may hold their own tablet)
  type Focus = "both" | "aka" | "ao";
  let focus = $state<Focus>("both");

  // A tap waiting for the control panel to confirm it
  let pending = $state<{ aka: { points: number; at: number } | null; ao: { points: number; at: number } | null }>({ aka: null, ao: null });
  let sendError = $state<{ aka: string; ao: string }>({ aka: "", ao: "" });
  let now = $state(Date.now());
  let ticker: ReturnType<typeof setInterval> | null = null;

  function applyState(data: any) {
    const prevMatch = view.matchId;
    view = mergeLiveState(view, data);
    // New match: forget anything still pending from the old one
    if (prevMatch !== null && view.matchId !== prevMatch) {
      pending = { aka: null, ao: null };
      sendError = { aka: "", ao: "" };
    }
    // Confirmed (or decided) by the control panel: stop showing our own pending tap
    for (const side of ["aka", "ao"] as const) {
      if (pending[side] && view.requests[side]) pending = { ...pending, [side]: null };
    }
  }

  async function ask(side: VrSide, points: number) {
    if (!canAsk(side)) return;
    sendError = { ...sendError, [side]: "" };
    pending = { ...pending, [side]: { points, at: Date.now() } };
    navigator.vibrate?.([80, 40, 80]);
    const ok = await sendVrRequest(tatamiNumber, side, points, view.matchId);
    if (!ok) {
      pending = { ...pending, [side]: null };
      sendError = { ...sendError, [side]: t("Permintaan belum terkirim. Coba lagi.") };
    }
  }

  async function cancel(side: VrSide) {
    const hadServerRequest = !!view.requests[side];
    sendError = { ...sendError, [side]: "" };
    pending = { ...pending, [side]: null };
    navigator.vibrate?.(60);
    // If the control panel never confirmed the tap, releasing locally is enough
    if (!hadServerRequest) {
      link?.refresh();
      return;
    }
    const ok = await sendVrDecision(tatamiNumber, side, "cancelled", undefined, view.matchId);
    if (!ok) {
      sendError = { ...sendError, [side]: t("Permintaan belum bisa dibatalkan. Coba lagi.") };
    }
  }

  async function retryPending(side: VrSide) {
    const p = pending[side];
    if (!p) return;
    pending = { ...pending, [side]: null };
    await ask(side, p.points);
  }

  function canAsk(side: VrSide) {
    return view.hasData && view.vrEnabled && !view[side].cardUsed && !view.requests[side] && !pending[side];
  }

  type CardState = "novr" | "used" | "reviewing" | "accepted" | "rejected" | "minai" | "sending" | "ready" | "nodata";
  function cardState(side: VrSide): CardState {
    if (!view.hasData) return "nodata";
    if (!view.vrEnabled) return "novr";
    const req = view.requests[side];
    if (req) return req.status === "in_progress" ? "reviewing" : req.status;
    if (pending[side]) return "sending";
    return view[side].cardUsed ? "used" : "ready";
  }

  function askedPoints(side: VrSide): number | undefined {
    return view.requests[side]?.points ?? pending[side]?.points;
  }

  onMount(() => {
    try {
      const saved = localStorage.getItem("ambrilindo.coachFocus") as Focus | null;
      if (saved === "aka" || saved === "ao" || saved === "both") focus = saved;
    } catch {}
    view = emptyView(tatamiNumber);
    link = connectVrLink("coach-supervisor", tatamiNumber, applyState, (s) => (status = s));
    ticker = setInterval(() => (now = Date.now()), 500);
  });

  onDestroy(() => {
    link?.close();
    if (ticker) clearInterval(ticker);
  });

  function setFocus(f: Focus) {
    focus = f;
    try {
      localStorage.setItem("ambrilindo.coachFocus", f);
    } catch {}
  }


  const SIDES: { side: VrSide; label: string }[] = $derived([
    { side: "aka", label: t("AKA (MERAH)") },
    { side: "ao", label: t("AO (BIRU)") },
  ]);
</script>

<svelte:head>
  <title>{t("Coach supervisor • Tatami {number}", { number: tatamiNumber })}</title>
  <meta name="viewport" content="width=device-width, initial-scale=1.0, maximum-scale=1.0, user-scalable=no" />
</svelte:head>

<div class="min-h-screen bg-[#0e1014] text-zinc-100 flex flex-col font-sans select-none touch-manipulation">
  <!-- Header -->
  <VenueHeader role={t("Coach supervisor")} tatami={tatamiNumber} {status}
    match={[view.isTeamMatch && view.totalBouts > 0 ? t("Partai {no} dari {n}", { no: view.activeBoutRound, n: view.totalBouts }) : view.matchNumber ? t("Partai {no}", { no: view.matchNumber }) : "", hostWords(view.round), view.category].filter(Boolean).join(" · ")}
    onRefresh={() => link?.refresh()} fullscreen />

  <!-- Which corners this tablet shows -->
  <div class="px-3 sm:px-4 pt-3 flex justify-center">
    <div class="w-full sm:max-w-md grid grid-cols-3 gap-1 p-1 rounded-xl bg-[#14161c] border border-white/10" role="group" aria-label={t("Sudut yang ditampilkan")}>
      {#each [["both", t("Keduanya")], ["aka", "AKA"], ["ao", "AO"]] as [f, label] (f)}
        <button type="button" aria-pressed={focus === f} onclick={() => setFocus(f as Focus)} class="h-11 rounded-lg text-sm font-bold transition {focus === f ? 'bg-white text-black' : 'text-zinc-300 hover:text-white'}">{label}</button>
      {/each}
    </div>
  </div>

  <main class="flex-1 p-3 sm:p-4 flex flex-col gap-3">
    {#if view.hasData && !view.vrEnabled}
      <div class="rounded-xl border border-amber-500/40 bg-amber-500/10 text-amber-300 text-sm font-semibold px-4 py-2 text-center">
        {view.isKata ? t("Partai kata tidak memakai VR") : t("Nomor tanding ini tidak memakai VR")}
      </div>
    {/if}

    <div class="flex-1 grid gap-3 {focus === 'both' ? 'grid-cols-1 md:grid-cols-2' : 'grid-cols-1'}">
      {#each SIDES as { side, label } (side)}
        {#if focus === "both" || focus === side}
          {@const st = cardState(side)}
          {@const asked = askedPoints(side)}
          {@const corner = view[side]}
          <section class="rounded-2xl border-2 bg-[#14161c] flex flex-col overflow-hidden {side === 'aka' ? 'border-red-600/60' : 'border-blue-600/60'}">
            <!-- Corner header -->
            <div class="flex items-center justify-between gap-2 px-4 py-3 {side === 'aka' ? 'bg-red-600' : 'bg-blue-600'}">
              <span class="font-black tracking-wide">{label}</span>
              {#if st !== "novr"}
                <span class="px-2.5 py-1 rounded-full text-[13px] leading-4 font-black
                  {st === 'reviewing' || st === 'sending' ? 'bg-amber-400 text-black animate-pulse'
                  : st === 'used' || st === 'rejected' ? 'bg-black/40 text-rose-200'
                  : st === 'nodata' ? 'bg-black/30 text-white/80'
                  : 'bg-white text-black'}">
                  {st === "reviewing" || st === "sending" ? t("Sedang ditinjau") : st === "used" || st === "rejected" ? t("Kartu hangus") : st === "nodata" ? t("Menunggu") : t("Kartu tersedia")}
                </span>
              {/if}
            </div>

            <!-- Athlete -->
            <div class="px-4 pt-3 pb-2">
              {#if view.hasData}
                <div class="text-2xl font-black uppercase leading-tight truncate">{corner.name}</div>
                <div class="text-sm text-zinc-400 truncate">{corner.club || "-"}</div>
              {:else}
                <div class="text-lg font-bold text-zinc-400 truncate">{t("Menunggu partai dibuka")}</div>
              {/if}
            </div>

            <!-- One-tap value buttons -->
            <div class="flex-1 grid grid-cols-3 gap-2 px-3 pb-3 min-h-[9rem]">
              {#each [1, 2, 3] as pts}
                {@const isAsked = asked === pts && (st === "reviewing" || st === "sending")}
                <button
                  type="button"
                  onclick={() => ask(side, pts)}
                  disabled={!canAsk(side)}
                  class="rounded-xl border-2 flex flex-col items-center justify-center gap-1 transition active:scale-95
                    {isAsked
                      ? 'bg-amber-400 border-amber-200 text-black shadow-lg shadow-amber-500/30'
                      : canAsk(side)
                        ? (side === 'aka' ? 'bg-red-600/20 border-red-500 text-white hover:bg-red-600/40' : 'bg-blue-600/20 border-blue-500 text-white hover:bg-blue-600/40')
                        : 'bg-white/[0.03] border-white/10 text-zinc-400 cursor-not-allowed'}"
                >
                  <span class="text-5xl font-black leading-none">{pts}</span>
                  <span class="text-[13px] leading-4 font-black">{POINT_NAME[pts]}</span>
                </button>
              {/each}
            </div>

            <!-- Status bar -->
            <div class="border-t border-white/10 px-4 py-3 flex items-center justify-between gap-3 bg-black/20">
              <div class="min-w-0">
                <div class="text-base leading-6 font-bold
                  {sendError[side] ? 'text-rose-300' : st === 'accepted' ? 'text-emerald-400' : st === 'rejected' || st === 'used' ? 'text-rose-400' : st === 'minai' ? 'text-amber-300' : st === 'reviewing' || st === 'sending' ? 'text-amber-300' : 'text-zinc-300'}">
                  {#if sendError[side]}
                    {sendError[side]}
                  {:else if st === "nodata"}
                    {t("Belum ada partai")}
                  {:else if st === "novr"}
                    {t("Tidak memakai VR")}
                  {:else if st === "sending"}
                    {#if pending[side] && now - pending[side]!.at > 4000}
                      {t("Panel skor belum menerima")}
                    {:else}
                      {t("Mengirim permintaan {points}…", { points: asked ? POINT_NAME[asked] : "" })}
                    {/if}
                  {:else if st === "reviewing"}
                    {t("Sedang ditinjau wasit VR{points}", { points: asked ? t(": {n} poin ({name})", { n: asked, name: POINT_NAME[asked] }) : "" })}
                  {:else if st === "accepted"}
                    {t("Diterima{points}. Kartu masih bisa dipakai", { points: view.requests[side]?.points ? t(", +{n} poin", { n: view.requests[side]?.points }) : "" })}
                  {:else if st === "rejected"}
                    {t("Ditolak. Kartu hangus")}
                  {:else if st === "minai"}
                    {t("Minai, tidak terlihat. Kartu masih bisa dipakai")}
                  {:else if st === "used"}
                    {t("Kartu VR sudah hangus")}
                  {:else}
                    {t("Siap meminta VR")}
                  {/if}
                </div>
              </div>
              {#if st === "reviewing" || st === "sending"}
                <div class="flex items-center gap-2 shrink-0">
                  {#if st === "sending" && pending[side] && now - pending[side]!.at > 4000}
                    <button
                      type="button"
                      onclick={() => retryPending(side)}
                      class="h-11 px-4 rounded-lg bg-white hover:bg-zinc-200 text-black text-sm font-black transition active:scale-95"
                    >
                      {t("Kirim ulang")}
                    </button>
                  {/if}
                  <button
                    type="button"
                    onclick={() => cancel(side)}
                    class="h-11 px-4 rounded-lg bg-amber-500 hover:bg-amber-400 text-black text-sm font-black transition active:scale-95"
                  >
                    {t("Batalkan")}
                  </button>
                </div>
              {/if}
            </div>
          </section>
        {/if}
      {/each}
    </div>

    {#if view.hasData}
      <div class="text-center text-sm font-bold tabular-nums text-zinc-300">AKA {view.aka.score} – {view.ao.score} AO · {formatClock(view.timerMs)}</div>
    {/if}
  </main>
</div>
