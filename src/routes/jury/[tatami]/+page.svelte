<!--
  Jury tablet (browser, via http://<host-ip>:<port>/jury/<tatami>): one judge scores the kata
  of AKA and AO, the scores go to the tatami's control panel.

  The control panel gives this judge's flag to the higher score; equal scores give no flag,
  so a tie asks for confirmation. A submitted score shows "diterima meja" only once the
  control panel's live state carries it back.
-->
<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import { hostWords } from "$lib/host_words";
  import { onMount } from "svelte";
  import { page } from "$app/state";
  import { connectTatamiSocket, type TatamiSocket } from "$lib/liveSync";
  import { venueFetch } from "$lib/api_client";
  import VenueHeader from "$lib/components/VenueHeader.svelte";

  type Side = "aka" | "ao";
  /** One side's score: integer part 5..10 plus a tenth, or 0 (DQ / kiken); null = not entered. */
  interface Entry {
    whole: number | null;
    tenth: number;
  }

  // Seats follow the number of kata judges set on the control panel (3 / 5 / 7)
  // Until the control panel's setting is known (panel not open yet), every seat up to the
  // maximum of 7 can be chosen; the last known count is remembered per tatami.
  const MAX_JUDGES = 7;
  let judgeCount = $state<number>(MAX_JUDGES);
  let JUDGE_SEATS = $derived(Array.from({ length: judgeCount }, (_, i) => i + 1));
  const WHOLES = [5, 6, 7, 8, 9, 10];
  const TENTHS = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];

  let tatamiNumber = $derived(Number(page.params.tatami || "1"));
  /** Event of this tatami (from the tatami picker); every event has its own tatami 1, 2, ... */
  let eventId = $derived(Number(page.url.searchParams.get("event")) || null);
  let seatKey = $derived(`ambrilindo_judge_seat_t${tatamiNumber}`);
  let judgeCountKey = $derived(`ambrilindo_judge_count_t${tatamiNumber}`);

  // --- seat ---
  let seat = $state<number | null>(null);
  let seatPickerOpen = $state(false);

  function exitToLanding() {
    window.location.href = "/";
  }

  // --- seats used by the other jury tablets of this tatami (they announce themselves) ---
  const PRESENCE_EVERY_MS = 10000;
  const PRESENCE_STALE_MS = 25000;
  let tabletId = "";
  let otherTablets = $state<Record<string, { seat: number; at: number }>>({});
  let now = $state(Date.now());
  let seatsTakenElsewhere = $derived(
    new Set(
      Object.values(otherTablets)
        .filter((t) => now - t.at < PRESENCE_STALE_MS)
        .map((t) => t.seat)
    )
  );
  let seatClash = $derived(seat !== null && seatsTakenElsewhere.has(seat));

  // --- connection & safeguards ---
  let socket: TatamiSocket | null = null;
  let connection = $state<"connecting" | "live" | "offline">("connecting");
  let lastMessageAt = $state(Date.now());
  let isFetchingHttp = false;

  // --- match (from the control panel's live state) ---
  let matchId = $state<number | null>(null);
  let categoryName = $state("");
  let roundLabel = $state("");
  let matchNumber = $state<number | string>("");
  let isKata = $state(true);
  let isFinished = $state(false);
  let akaName = $state("");
  let akaContingent = $state("");
  let akaKata = $state("");
  let aoName = $state("");
  let aoContingent = $state("");
  let aoKata = $state("");
  let deskAka = $state<string[]>([]);
  let deskAo = $state<string[]>([]);

  // --- scoring ---
  let aka = $state<Entry>({ whole: null, tenth: 0 });
  let ao = $state<Entry>({ whole: null, tenth: 0 });
  let dqConfirm = $state<Side | null>(null);
  let tieConfirm = $state(false);
  let sending = $state(false);
  let sent = $state<{ matchId: number | null; aka: string; ao: string } | null>(null);
  let sentAt = 0;
  let toast = $state<{ text: string; kind: "ok" | "error" } | null>(null);
  let toastTimer: ReturnType<typeof setTimeout> | null = null;

  function value(e: Entry): number | null {
    if (e.whole === null) return null;
    if (e.whole === 0) return 0;
    return e.whole === 10 ? 10 : e.whole + e.tenth / 10;
  }

  function fmt(v: number | null): string {
    return v === null ? "—" : v.toFixed(1);
  }

  let akaValue = $derived(value(aka));
  let aoValue = $derived(value(ao));
  let ready = $derived(akaValue !== null && aoValue !== null);
  let isTie = $derived(ready && akaValue === aoValue);
  let locked = $derived(sent !== null && sent.matchId === matchId);
  let hasMatch = $derived(Boolean(matchId !== null || akaName || aoName));

  /** The control panel echoed this judge's scores back in its live state. */
  let confirmedByDesk = $derived.by(() => {
    if (!sent || seat === null) return false;
    const aDesk = String(deskAka[seat - 1] ?? "").trim();
    const oDesk = String(deskAo[seat - 1] ?? "").trim();
    return aDesk !== "" && oDesk !== "" && Number(aDesk) === Number(sent.aka) && Number(oDesk) === Number(sent.ao);
  });

  function showToast(text: string, kind: "ok" | "error" = "ok") {
    toast = { text, kind };
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(() => (toast = null), kind === "error" ? 4500 : 2500);
  }

  function setEntry(side: Side, next: Entry) {
    if (locked) return;
    if (side === "aka") aka = next;
    else ao = next;
    tieConfirm = false;
  }

  function pickWhole(side: Side, whole: number) {
    const cur = side === "aka" ? aka : ao;
    setEntry(side, { whole, tenth: whole === 10 || cur.whole === 0 || cur.whole === null ? 0 : cur.tenth });
  }

  function pickTenth(side: Side, tenth: number) {
    const cur = side === "aka" ? aka : ao;
    if (cur.whole === null || cur.whole === 0 || cur.whole === 10) return;
    setEntry(side, { whole: cur.whole, tenth });
  }

  function requestDq(side: Side) {
    if (locked) return;
    if (dqConfirm === side) {
      setEntry(side, { whole: 0, tenth: 0 });
      dqConfirm = null;
    } else {
      dqConfirm = side;
    }
  }

  function chooseSeat(n: number) {
    seat = n;
    seatPickerOpen = false;
    sent = null;
    try {
      localStorage.setItem(seatKey, String(n));
    } catch (_) {}
    announceSeat();
  }

  function announceSeat() {
    if (seat === null || !tabletId) return;
    socket?.send({ type: "jury_presence", tatami: tatamiNumber, seat, tablet: tabletId });
  }

  function resetScores() {
    aka = { whole: null, tenth: 0 };
    ao = { whole: null, tenth: 0 };
    dqConfirm = null;
    tieConfirm = false;
  }

  async function submit() {
    if (!ready || seat === null || sending || locked) return;
    if (isTie && !tieConfirm) {
      tieConfirm = true;
      return;
    }
    if (connection === "offline") {
      showToast(t("Wi-Fi terputus. Nilaimu masih ada, kirim lagi nanti."), "error");
      return;
    }
    sending = true;
    const payload = {
      type: "judge_score",
      tatami: tatamiNumber,
      juri: seat,
      match_id: matchId,
      score_aka: fmt(akaValue),
      score_ao: fmt(aoValue),
    };
    let ok = false;
    let errDetail = "";
    const controller = new AbortController();
    const timeout = setTimeout(() => controller.abort(), 8000);
    try {
      const res = await venueFetch("/api/tatami/submit-judge-score", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(payload),
        signal: controller.signal,
      });
      ok = res.ok;
      if (ok) {
        connection = "live";
        lastMessageAt = Date.now();
      } else {
        errDetail = `kode ${res.status}`;
      }
    } catch (e: any) {
      ok = false;
      errDetail = e?.name === "AbortError" ? t("terlalu lama") : t("laptop utama tidak terjangkau");
    } finally {
      clearTimeout(timeout);
      sending = false;
    }
    tieConfirm = false;
    if (!ok) {
      showToast(t("Nilai belum terkirim ({reason}). Coba kirim lagi.", { reason: errDetail }), "error");
      return;
    }
    sent = { matchId, aka: payload.score_aka, ao: payload.score_ao };
    sentAt = Date.now();
    showToast(t("Nilai terkirim"));
    try {
      navigator.vibrate?.([40, 60, 40]);
    } catch (_) {}
  }

  function unlock() {
    sent = null;
    showToast(t("Silakan ubah nilainya"));
  }

  // --- live state from the control panel ---
  function applyLiveState(raw: any) {
    if (!raw) return;
    const d = raw.payload || raw.data || raw;
    const tNum = Number(d.tatami ?? raw.tatami ?? raw.tatami_pk);
    if (tNum && tNum !== tatamiNumber) return;

    const nextMatchId = d.matchId !== undefined ? d.matchId : (d.id !== undefined ? d.id : null);
    const nextAkaName = d.aka?.name || d.atlet1_nama || "";
    const nextAoName = d.ao?.name || d.atlet2_nama || "";
    const nextAkaContingent = d.aka?.contingent || d.atlet1_kontingen || "";
    const nextAoContingent = d.ao?.contingent || d.atlet2_kontingen || "";
    const nextAkaKata = d.aka?.kataName || d.kata1 || "";
    const nextAoKata = d.ao?.kataName || d.kata2 || "";
    const nextCategory = d.category || d.kategori || "";
    const nextRound = d.round ? (d.round === 4 ? t("Final") : d.round === 3 ? t("Semifinal") : (typeof d.round === "number" ? t("Babak {r}", { r: d.round }) : hostWords(String(d.round)))) : "";
    const nextMatchNumber = d.matchNumber ?? d.urutan ?? "";

    // Comprehensive detection of match change:
    // When matchId is present on both sides, reset ONLY when matchId changes (name edits stay intact).
    // Only fall back to athlete name comparison when matchId is absent (e.g. stateless Festival).
    const hadActiveMatch = matchId !== null || !!akaName || !!aoName;
    const isDifferentMatch =
      hadActiveMatch &&
      (matchId !== null && nextMatchId !== null
        ? Number(nextMatchId) !== Number(matchId)
        : (nextMatchId !== null && matchId === null) ||
          (nextMatchId === null &&
            matchId === null &&
            ((!!nextAkaName && !!akaName && nextAkaName !== akaName) ||
              (!!nextAoName && !!aoName && nextAoName !== aoName))));

    if (isDifferentMatch) {
      resetScores();
      sent = null;
      try {
        navigator.vibrate?.([60, 80, 60]);
      } catch (_) {}
      const label = nextCategory ? `${nextCategory} ${nextRound}` : (nextRound || t("siap dinilai"));
      showToast(t("Partai baru: {label}", { label }), "ok");
    }

    matchId = nextMatchId;
    categoryName = nextCategory;
    roundLabel = nextRound;
    matchNumber = nextMatchNumber;
    isKata = d.isKata !== false;
    isFinished = !!d.isFinished || !!d.selesai;
    const jc = Number(d.judgeCount);
    if ([3, 5, 7].includes(jc) && jc !== judgeCount) {
      judgeCount = jc;
      try {
        localStorage.setItem(judgeCountKey, String(jc));
      } catch (_) {}
      // This seat no longer exists (e.g. panel switched from 5 to 3 judges): choose again.
      if (seat !== null && seat > jc) {
        showToast(t("Sekarang {n} juri. Pilih kursi lagi", { n: jc }), "error");
        seat = null;
        seatPickerOpen = true;
      }
    }
    akaName = nextAkaName;
    akaContingent = nextAkaContingent;
    akaKata = nextAkaKata;
    aoName = nextAoName;
    aoContingent = nextAoContingent;
    aoKata = nextAoKata;
    deskAka = Array.isArray(d.aka?.judgeScores) ? d.aka.judgeScores : [];
    deskAo = Array.isArray(d.ao?.judgeScores) ? d.ao.judgeScores : [];

    // The table cleared this judge's scores (e.g. reset button pressed): allow a new submission.
    if (
      sent &&
      seat !== null &&
      String(deskAka[seat - 1] ?? "").trim() === "" &&
      String(deskAo[seat - 1] ?? "").trim() === "" &&
      sent.matchId === matchId
    ) {
      const age = Date.now() - sentAt;
      if (age > 2500) sent = null;
    }
  }

  // --- HTTP fallback for polling & wakeup ---
  async function fetchLiveStateHttp() {
    if (isFetchingHttp) return;
    isFetchingHttp = true;
    const controller = new AbortController();
    const timeout = setTimeout(() => controller.abort(), 5000);
    try {
      const res = await venueFetch(`/api/tatami/${tatamiNumber}/live-state?_t=${Date.now()}`, {
        cache: "no-store",
        signal: controller.signal,
        headers: {
          "Cache-Control": "no-cache, no-store, must-revalidate",
          "Pragma": "no-cache",
        },
      });
      if (res.ok) {
        // The host answered: the link is up even when the tatami has no match yet.
        lastMessageAt = Date.now();
        if (connection !== "live" && navigator.onLine !== false) {
          connection = "live";
        }
        const json = await res.json();
        if (json?.data) applyLiveState(json.data);
      }
    } catch (_) {
      // Server unreachable
      if (navigator.onLine === false) {
        connection = "offline";
      }
    } finally {
      clearTimeout(timeout);
      isFetchingHttp = false;
    }
  }

  function handleManualReconnect() {
    connection = "connecting";
    fetchLiveStateHttp();
    socket?.send({ type: "request_tatami_state", tatami: tatamiNumber });
    announceSeat();
    showToast(t("Menyambung lagi…"), "ok");
  }

  onMount(() => {
    try {
      const knownCount = Number(localStorage.getItem(judgeCountKey));
      if ([3, 5, 7].includes(knownCount)) judgeCount = knownCount;
      const saved = Number(localStorage.getItem(seatKey));
      // checked against the panel's judge count once its live state arrives
      if (Number.isInteger(saved) && saved >= 1 && saved <= judgeCount) seat = saved;
    } catch (_) {}
    if (seat === null) seatPickerOpen = true;
    try {
      tabletId = sessionStorage.getItem("ambrilindo_tablet_id") || "";
      if (!tabletId) {
        tabletId = Math.random().toString(36).slice(2, 10);
        sessionStorage.setItem("ambrilindo_tablet_id", tabletId);
      }
    } catch (_) {
      tabletId = Math.random().toString(36).slice(2, 10);
    }

    // Initial load: fast HTTP query + WebSocket setup
    fetchLiveStateHttp();
    let wsOpen = false;

    socket = connectTatamiSocket(
      "jury-panel",
      tatamiNumber,
      (msg) => {
        wsOpen = true;
        lastMessageAt = Date.now();
        connection = "live";
        if (msg?.type === "tatami_live_state") {
          applyLiveState(msg.payload || msg.data);
        } else if (
          msg?.type === "jury_presence" &&
          msg.tablet &&
          msg.tablet !== tabletId &&
          Number(msg.tatami) === tatamiNumber
        ) {
          otherTablets = { ...otherTablets, [msg.tablet]: { seat: Number(msg.seat), at: Date.now() } };
        }
      },
      (sock) => {
        wsOpen = true;
        connection = "live";
        lastMessageAt = Date.now();
        // A tablet that just (re)connected asks the control panel for the current match.
        sock.send({ type: "request_tatami_state", tatami: tatamiNumber });
        announceSeat();
      },
      () => {
        wsOpen = false;
        connection = navigator.onLine === false ? "offline" : "connecting";
      },
      {
        staleMs: 15000,
        onStale: (sock) => sock.send({ type: "request_tatami_state", tatami: tatamiNumber }),
      }
    );

    // Fallback HTTP poll ONLY when WebSocket is down
    const health = setInterval(() => {
      if (!wsOpen) {
        fetchLiveStateHttp();
      }
    }, 4000);

    const presence = setInterval(() => {
      now = Date.now();
      announceSeat();
    }, PRESENCE_EVERY_MS);

    const onOffline = () => (connection = "offline");
    const onOnline = () => {
      connection = "connecting";
      fetchLiveStateHttp();
    };

    // Wakeup from sleep / tab focus
    const onWakeup = () => {
      if (document.visibilityState === "visible") {
        fetchLiveStateHttp();
        socket?.send({ type: "request_tatami_state", tatami: tatamiNumber });
        announceSeat();
      }
    };

    window.addEventListener("offline", onOffline);
    window.addEventListener("online", onOnline);
    document.addEventListener("visibilitychange", onWakeup);
    window.addEventListener("focus", onWakeup);

    return () => {
      clearInterval(health);
      clearInterval(presence);
      window.removeEventListener("offline", onOffline);
      window.removeEventListener("online", onOnline);
      document.removeEventListener("visibilitychange", onWakeup);
      window.removeEventListener("focus", onWakeup);
      socket?.close();
      if (toastTimer) clearTimeout(toastTimer);
    };
  });
</script>

<svelte:head>
  <title>{seat !== null ? t("Juri {n} • Tatami {number}", { n: seat, number: tatamiNumber }) : t("Juri kata • Tatami {number}", { number: tatamiNumber })}</title>
  <meta name="viewport" content="width=device-width, initial-scale=1.0, maximum-scale=1.0, user-scalable=no" />
</svelte:head>

<svelte:window
  onkeydown={(e) => {
    if (e.key === "Escape" && seatPickerOpen && seat !== null) seatPickerOpen = false;
  }}
/>

{#snippet scorePanel(side: Side)}
  {@const isAka = side === "aka"}
  {@const entry = isAka ? aka : ao}
  {@const v = isAka ? akaValue : aoValue}
  {@const name = isAka ? akaName : aoName}
  {@const contingent = isAka ? akaContingent : aoContingent}
  {@const kata = isAka ? akaKata : aoKata}
  <section
    class="flex flex-col rounded-2xl border-2 overflow-hidden bg-[#15171d] {isAka
      ? 'border-red-600/70'
      : 'border-blue-600/70'} {locked ? 'opacity-70' : ''}"
  >
    <div class="px-3 py-2 flex items-center gap-2 {isAka ? 'bg-red-600' : 'bg-blue-600'} text-white shrink-0">
      <span class="px-1.5 py-0.5 rounded bg-black/30 text-[13px] leading-4 font-black">{isAka ? "AKA" : "AO"}</span>
      <div class="min-w-0 flex-1">
        <div class="text-base font-black leading-tight truncate">{name || (isAka ? t("Sudut merah") : t("Sudut biru"))}</div>
        <div class="text-[13px] leading-4 font-semibold text-white/90 truncate">{contingent || "-"}</div>
      </div>
      {#if kata}
        <span class="px-2 py-0.5 rounded-full bg-black/30 border border-white/25 text-[13px] leading-4 font-bold shrink-0 max-w-[40%] truncate">{kata}</span>
      {/if}
    </div>

    <div class="flex-1 flex flex-col p-2.5 gap-2">
      <div class="grid grid-cols-[1fr_auto_1fr] items-center gap-2 shrink-0">
        <span
          class="col-start-2 font-black font-mono tabular-nums leading-none text-5xl sm:text-7xl {v === null
            ? 'text-zinc-600'
            : isAka
              ? 'text-red-500'
              : 'text-blue-500'}"
        >
          {fmt(v)}
        </span>
        <button
          type="button"
          disabled={locked}
          aria-pressed={v === 0}
          onclick={() => requestDq(side)}
          class="justify-self-end h-11 px-3 rounded-lg text-sm font-bold border transition disabled:opacity-40 {dqConfirm === side || v === 0
            ? 'bg-rose-600 border-rose-400 text-white'
            : 'bg-transparent border-white/15 text-zinc-300'}"
        >
          {dqConfirm === side ? t("Ketuk lagi") : t("Shikkaku / kiken")}
        </button>
      </div>

      <div class="grid grid-cols-6 gap-1.5 flex-[1.1] min-h-11">
        {#each WHOLES as w (w)}
          <button
            type="button"
            disabled={locked}
            onclick={() => pickWhole(side, w)}
            class="h-full min-h-11 rounded-xl text-2xl sm:text-3xl font-black font-mono transition active:scale-95 disabled:opacity-40 border {entry.whole === w
              ? isAka
                ? 'bg-red-600 border-red-400 text-white'
                : 'bg-blue-600 border-blue-400 text-white'
              : 'bg-white/[0.05] border-white/10 text-zinc-100'}"
          >
            {w}
          </button>
        {/each}
      </div>

      <div class="grid grid-cols-5 grid-rows-2 gap-1.5 flex-[2] min-h-24">
        {#each TENTHS as t (t)}
          {@const usable = entry.whole !== null && entry.whole !== 0 && entry.whole !== 10}
          <button
            type="button"
            disabled={locked || !usable}
            onclick={() => pickTenth(side, t)}
            class="h-full min-h-11 rounded-xl text-xl sm:text-2xl font-black font-mono transition active:scale-95 disabled:opacity-30 border {usable &&
            entry.tenth === t
              ? isAka
                ? 'bg-red-600/80 border-red-400 text-white'
                : 'bg-blue-600/80 border-blue-400 text-white'
              : 'bg-white/[0.03] border-white/[0.08] text-zinc-300'}"
          >
            .{t}
          </button>
        {/each}
      </div>
    </div>
  </section>
{/snippet}

<div class="fixed inset-0 bg-[#0c0e12] text-zinc-100 flex flex-col select-none font-sans overflow-hidden touch-manipulation">
  <VenueHeader
    role={t("Juri kata")}
    tatami={tatamiNumber}
    status={connection}
    exitWarning={hasMatch && ready && !locked ? t("Nilai yang kamu isi belum dikirim.") : null}
  >
    <button type="button" onclick={() => (seatPickerOpen = true)} class="h-11 px-4 rounded-xl bg-white text-black font-black text-base active:scale-95 transition">
      {seat ? t("Juri {n}", { n: seat }) : t("Pilih kursi")}
    </button>
  </VenueHeader>

  <!-- Disconnect Safeguard Alert Banners -->
  {#if connection === "offline"}
    <div class="bg-rose-600 text-white px-3 py-2 flex items-center justify-between gap-2 shrink-0 shadow-lg z-30">
      <div class="flex items-center gap-2 min-w-0">
        <span class="text-sm font-bold">{t("Wi-Fi terputus. Nilaimu masih ada di layar.")}</span>
      </div>
      <button
        type="button"
        onclick={handleManualReconnect}
        class="h-11 px-4 rounded-lg bg-white text-rose-700 text-sm font-black shrink-0 active:scale-95 transition"
      >
        {t("Sambungkan")}
      </button>
    </div>
  {:else if connection === "connecting"}
    <div class="bg-amber-500/20 border-b border-amber-500/30 text-amber-200 px-3 py-1.5 flex items-center justify-between gap-2 shrink-0 z-30">
      <div class="flex items-center gap-2 min-w-0 text-sm font-bold">
        <span class="w-2 h-2 rounded-full bg-amber-400 animate-pulse shrink-0"></span>
        <span class="truncate">{t("Menyambung ke laptop utama…")}</span>
      </div>
      <button
        type="button"
        onclick={handleManualReconnect}
        class="h-11 px-4 rounded-lg bg-amber-400 text-black text-sm font-bold shrink-0 active:scale-95 transition"
      >
        {t("Coba lagi")}
      </button>
    </div>
  {/if}

  {#if seatClash}
    <div class="bg-rose-600 text-white px-3 py-2 flex items-center gap-3 shrink-0">
      <span class="text-sm font-bold flex-1">{t("Kursi Juri {n} juga dipakai tablet lain.", { n: seat })}</span>
      <button type="button" onclick={() => (seatPickerOpen = true)} class="h-11 px-4 rounded-lg bg-white text-rose-700 font-black text-sm shrink-0">
        {t("Ganti kursi")}
      </button>
    </div>
  {/if}

  <!-- Match strip -->
  <div class="bg-[#111317] border-b border-white/[0.06] px-3 py-1.5 flex items-center gap-2 text-[13px] leading-5 shrink-0">
    {#if hasMatch}
      <span class="font-bold text-zinc-100 truncate">{categoryName || t("Partai aktif")}</span>
      {#if roundLabel}<span class="text-zinc-400 shrink-0">· {roundLabel}</span>{/if}
      <div class="flex-1"></div>
      {#if matchNumber !== ""}<span class="font-bold text-zinc-300 shrink-0">{t("Partai {no}", { no: matchNumber })}</span>{/if}
    {:else}
      <span class="text-zinc-300">{t("Belum ada partai")}</span>
    {/if}
  </div>

  {#if toast}
    <div
      class="fixed top-16 left-1/2 -translate-x-1/2 z-40 px-4 py-2.5 rounded-xl text-sm font-bold shadow-2xl max-w-[92vw] text-center {toast.kind === 'ok'
        ? 'bg-emerald-500 text-black'
        : 'bg-rose-600 text-white'}"
    >
      {toast.text}
    </div>
  {/if}

  <!-- Main Body -->
  {#if !hasMatch}
    <!-- Empty State: Waiting for table to open a match -->
    <div class="flex-1 flex flex-col items-center justify-center p-6 text-center">
      <h3 class="text-xl font-black text-white">{t("Menunggu partai kata dibuka")}</h3>
      <div class="mt-6 flex flex-col sm:flex-row items-center gap-3">
        <button
          type="button"
          onclick={() => (seatPickerOpen = true)}
          class="h-12 px-5 rounded-xl bg-white/[0.08] border border-white/15 text-white font-bold text-sm active:scale-95 transition"
        >
          {seat ? t("Ganti kursi (Juri {n})", { n: seat }) : t("Pilih kursi")}
        </button>
        <button
          type="button"
          onclick={handleManualReconnect}
          class="h-12 px-5 rounded-xl bg-white text-black font-black text-sm active:scale-95 transition"
        >
          {t("Muat ulang")}
        </button>
      </div>
    </div>
  {:else if !isKata}
    <div class="flex-1 flex items-center justify-center p-6 text-center">
      <div>
        <div class="text-xl font-black text-white">{t("Sekarang partai kumite")}</div>
        <div class="text-base text-zinc-300 mt-1">{t("Nilai diisi lagi saat partai kata dibuka.")}</div>
      </div>
    </div>
  {:else if isFinished}
    <div class="flex-1 flex items-center justify-center p-6 text-center">
      <div>
        <div class="text-xl font-black text-white">{t("Partai ini sudah selesai")}</div>
        <div class="text-base text-zinc-300 mt-1">{t("Tunggu partai berikutnya.")}</div>
      </div>
    </div>
  {:else}
    <!-- Score panels: stacked on a portrait tablet, side by side in landscape -->
    <main class="flex-1 min-h-0 p-2.5 grid grid-rows-[repeat(2,minmax(min-content,1fr))] landscape:grid-rows-[minmax(min-content,1fr)] landscape:grid-cols-2 gap-2.5 overflow-y-auto">
      {@render scorePanel("aka")}
      {@render scorePanel("ao")}
    </main>

    <!-- Submit bar -->
    <div class="bg-[#14161b] border-t border-white/10 p-2.5 shrink-0">
      {#if locked && sent}
        <div class="flex items-center gap-2">
          <div
            class="flex-1 h-14 rounded-xl border-2 flex items-center justify-center gap-2 font-black text-sm {confirmedByDesk
              ? 'bg-emerald-500/15 border-emerald-500/50 text-emerald-300'
              : 'bg-amber-500/10 border-amber-500/40 text-amber-200'}"
          >
            {#if confirmedByDesk}
              {t("Sudah masuk. AKA {aka} · AO {ao}", { aka: sent.aka, ao: sent.ao })}
            {:else}
              {t("Terkirim, menunggu panel skor. AKA {aka} · AO {ao}", { aka: sent.aka, ao: sent.ao })}
            {/if}
          </div>
          <button
            type="button"
            onclick={unlock}
            class="h-14 px-5 rounded-xl bg-white/[0.06] border border-white/15 text-zinc-200 font-bold text-sm active:scale-95 transition"
          >
            {t("Ubah nilai")}
          </button>
        </div>
      {:else}
        {#if tieConfirm}
          <div class="mb-2 px-3 py-2 rounded-xl bg-amber-500/15 border border-amber-500/40 text-amber-200 text-sm font-semibold">
            {t("Nilai AKA dan AO sama ({score}). Tidak ada yang mendapat benderamu.", { score: fmt(akaValue) })}
          </div>
        {/if}
        <button
          type="button"
          onclick={submit}
          disabled={!ready || seat === null || sending || !hasMatch || connection === "offline"}
          class="w-full h-14 rounded-xl font-black text-base transition active:scale-[0.98] disabled:opacity-40 {connection ===
          'offline'
            ? 'bg-rose-900/50 text-rose-300 border border-rose-500/30'
            : tieConfirm
              ? 'bg-amber-400 text-black'
              : 'bg-white text-black'}"
        >
          {#if sending}
            {t("Mengirim…")}
          {:else if connection === "offline"}
            {t("Wi-Fi terputus")}
          {:else if !hasMatch}
            {t("Menunggu partai")}
          {:else if !ready}
            {t("Isi nilai AKA dan AO")}
          {:else if tieConfirm}
            {t("Tetap kirim nilai yang sama")}
          {:else}
            {t("Kirim nilai: AKA {akaValue} · AO {aoValue}", { akaValue: fmt(akaValue), aoValue: fmt(aoValue) })}
          {/if}
        </button>
      {/if}
    </div>
  {/if}
</div>

<!-- Seat picker: shown on first open of this tatami and from the header -->
{#if seatPickerOpen}
  <div
    class="fixed inset-0 z-50 bg-black/80 backdrop-blur-sm flex items-center justify-center p-5"
    role="presentation"
    onclick={(e) => {
      if (e.target === e.currentTarget && seat !== null) seatPickerOpen = false;
    }}
  >
    <div
      class="w-full max-w-md bg-[#181a20] border border-white/10 rounded-2xl p-5"
      role="dialog"
      aria-modal="true"
      aria-label={t("Pilih kursi juri Tatami {number}", { number: tatamiNumber })}
    >
      <h2 class="text-lg font-black text-white">{t("Kamu juri nomor berapa?")}</h2>
      <div class="grid {judgeCount === 3 ? 'grid-cols-3' : judgeCount === 7 ? 'grid-cols-4' : 'grid-cols-5'} gap-2 mt-4">
        {#each JUDGE_SEATS as n (n)}
          {@const taken = seatsTakenElsewhere.has(n)}
          <button
            type="button"
            onclick={() => chooseSeat(n)}
            class="aspect-square rounded-2xl flex flex-col items-center justify-center border-2 transition active:scale-95 {seat === n
              ? 'bg-white text-black border-white'
              : taken
                ? 'bg-white/[0.02] text-zinc-400 border-white/10'
                : 'bg-white/[0.04] text-white border-white/15'}"
          >
            <span class="text-3xl font-black tabular-nums leading-none">{n}</span>
            {#if taken}<span class="text-[13px] leading-4 font-bold mt-1 text-rose-300">{t("dipakai")}</span>{/if}
          </button>
        {/each}
      </div>
      {#if seat !== null}
        <button
          type="button"
          onclick={() => (seatPickerOpen = false)}
          class="mt-4 w-full h-11 rounded-xl bg-white/[0.06] border border-white/10 text-zinc-200 font-bold text-sm"
        >
          {t("Batal")}
        </button>
      {/if}
      <button
        type="button"
        onclick={exitToLanding}
        class="mt-2 w-full h-11 rounded-xl bg-transparent hover:bg-white/[0.04] text-zinc-300 hover:text-white text-sm font-semibold flex items-center justify-center gap-1.5 transition"
      >
        <svg class="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
          <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M10 19l-7-7m0 0l7-7m-7 7h18"/>
        </svg>
        <span>{t("Pilih layar lain")}</span>
      </button>
    </div>
  </div>
{/if}
