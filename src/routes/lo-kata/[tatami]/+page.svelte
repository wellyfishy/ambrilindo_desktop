<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  // LO (Liaison Officer at the mat): the brackets of a tatami in the order of its
  // schedule, kata and kumite alike, so the guide knows which bout is next and who to call.
  // Kata bagan: tap a bout to enter its kata (also before the operator opens it); it is
  // saved and sent at once. Kumite bagan: tap a bout for the athletes and their contingent.
  // The guide can also look at a neighbouring tatami.
  // Realtime both ways: the control panel's live state carries the kata it shows (and which
  // bout is open), kata from another LO tablet arrive as lo_kata_broadcast. The shared
  // socket reconnects by itself; every reconnect reloads the bracket and asks the control
  // panel for its state.
  import { onMount } from "svelte";
  import { page } from "$app/state";
  import { KATA_ENTRIES, type KataItem } from "$lib/kata_data";
  import { connectTatamiSocket, type TatamiSocket } from "$lib/liveSync";
  import { venueFetch } from "$lib/api_client";
  import type { DetailBaganItem } from "$lib/types";
  import VenueBracket, { roundName } from "$lib/components/VenueBracket.svelte";
  import VenueHeader from "$lib/components/VenueHeader.svelte";

  /** this tablet's tatami (from the link) */
  let tatamiNumber = $derived(Number(page.params.tatami || "1"));
  let eventFromUrl = $derived(Number(page.url.searchParams.get("event")) || null);
  let eventFromMatch = $state<number | null>(null);
  let eventId = $derived(eventFromUrl ?? eventFromMatch);
  let eventQuery = $derived(eventId ? `?event=${eventId}` : "");

  type LinkStatus = "connecting" | "live" | "offline";
  let linkStatus = $state<LinkStatus>("connecting");
  let httpOk = $state(false);
  let viaHttp = $derived(linkStatus !== "live" && httpOk);
  let isPollingHttp = false;
  let baganTabsEl: HTMLElement | null = $state(null);
  /** socket of this tablet's tatami */
  let socket: TatamiSocket | null = null;
  /** socket of a neighbouring tatami while it is on screen (listens only) */
  let viewSocket: TatamiSocket | null = null;

  // ---- Tatami on screen: this tablet's own, or a neighbouring one ----
  let viewTatami = $state(Number(page.params.tatami || "1"));
  let isHomeTatami = $derived(viewTatami === tatamiNumber);
  let tatamiNumbers = $state<number[]>([]);
  let tatamiChoices = $derived([...new Set([...tatamiNumbers, tatamiNumber])].sort((a, b) => a - b));

  // ---- Follow the bout open in the control panel (default) ----
  const FOLLOW_KEY = "ambrilindo.loKata.follow";
  function readFollow(): boolean {
    try {
      return localStorage.getItem(FOLLOW_KEY) !== "0";
    } catch {
      return true;
    }
  }
  let followTatami = $state(readFollow());

  // Bouts assigned to the tatami on screen
  let tatamiMatches = $state<any[]>([]);
  // Every bagan of the event (to turn the scheduled categories into bagans)
  let eventBagans = $state<any[]>([]);
  let eventDataFor: number | null = null;
  // Timetable: per tatami number, its categories in run order
  type SchedItem = { nomorTandingId: number; time: string };
  let schedule = $state<Record<number, SchedItem[]>>({});

  function isKataBagan(b: any): boolean {
    return !!b && (String(b.tipe_tanding) === "1" || /KATA/i.test(b.nama_bagan || ""));
  }

  type BaganChip = { id: number; nama_bagan: string; time: string; kata: boolean };
  /** Bagans of the tatami on screen: the schedule first, then bouts assigned to it, then the
   *  bagan its control panel has open */
  let tatamiBagans = $derived.by(() => {
    const out: BaganChip[] = [];
    const seen = new Set<number>();
    const byId = new Map<number, any>(eventBagans.map((b) => [Number(b.id), b]));
    const add = (id: number, nama: string | null | undefined, time = "") => {
      if (!id || seen.has(id)) return;
      seen.add(id);
      const b = byId.get(id);
      out.push({ id, nama_bagan: b?.nama_bagan || nama || t("Bagan {no}", { no: id }), time, kata: isKataBagan(b ?? { nama_bagan: nama }) });
    };
    for (const s of schedule[viewTatami] ?? []) {
      eventBagans
        .filter((b) => Number(b.nomor_tanding_id) === s.nomorTandingId)
        // pools first, the final of the pools (pool 0) after them
        .sort((a, b) => Number(Number(a.pool) === 0) - Number(Number(b.pool) === 0) || String(a.nama_bagan || "").localeCompare(String(b.nama_bagan || "")))
        .forEach((b) => add(Number(b.id), b.nama_bagan, s.time));
    }
    for (const m of tatamiMatches) add(Number(m.bagan_id), m.nama_bagan);
    if (livePanelBaganId) add(livePanelBaganId, viewBagan?.id === livePanelBaganId ? viewBagan.nama_bagan : null);
    return out;
  });

  // Bracket on screen
  let viewBaganId = $state<number | null>(null);
  let viewBagan = $state<any | null>(null);
  let baganMatches = $state<any[]>([]);
  let categoryKataHistory = $state<Array<{
    match_id: number;
    bagan_id: number;
    nama_bagan?: string | null;
    round?: number | null;
    atlet1_id?: number | null;
    atlet2_id?: number | null;
    kata1?: string | null;
    kata2?: string | null;
  }>>([]);
  let isLoading = $state(false);
  let viewIsKata = $derived(isKataBagan(viewBagan));

  // Bout open in the control panel of the tatami on screen (from its live state)
  let livePanelMatchId = $state<number | null>(null);
  let livePanelBaganId = $state<number | null>(null);

  // Bout tapped (kata sheet, or the athletes of a kumite bout)
  let editMatchId = $state<number | null>(null);
  let editMatch = $derived(editMatchId ? baganMatches.find((m) => m.id === editMatchId) ?? null : null);
  let akaKata = $state("");
  let aoKata = $state("");

  type SendStatus = "idle" | "sending" | "sent" | "error";
  let sendStatus = $state<SendStatus>("idle");
  // Right after our own send, older live states may still be on their way: ignore them
  let ignoreLiveUntil = 0;

  // ---- Kata picker ----
  let isPickerOpen = $state(false);
  let pickerTarget = $state<"aka" | "ao">("aka");
  let searchQuery = $state("");
  let filteredKataList = $derived.by(() => {
    const q = searchQuery.trim().toLowerCase();
    if (!q) return KATA_ENTRIES;
    return KATA_ENTRIES.filter((k) => k.name.toLowerCase().includes(q) || k.code.toLowerCase().includes(q));
  });

  /** "4 - Aoyagi" and "Aoyagi" are the same kata */
  function kataKey(v: string | null | undefined): string {
    return String(v || "").replace(/^\s*\d+\s*-\s*/, "").trim().toLowerCase();
  }
  /** Kata this athlete already used in other bouts of the bracket or category (Pool A-D / Final / Repechage) */
  function previousKataHits(atletId: number | null | undefined): Array<{ kata: string; source: string }> {
    if (!editMatch || !atletId) return [];
    const seenMatches = new Set<number>();
    const hits: Array<{ kata: string; source: string }> = [];
    for (const m of baganMatches) {
      if (m.id === editMatch.id) continue;
      seenMatches.add(m.id);
      const k = m.atlet1_id === atletId ? m.kata1 : m.atlet2_id === atletId ? m.kata2 : null;
      if (k) hits.push({ kata: k, source: t("partai lain bagan ini") });
    }
    for (const h of categoryKataHistory) {
      if (h.match_id === editMatch.id || seenMatches.has(h.match_id)) continue;
      const k = h.atlet1_id === atletId ? h.kata1 : h.atlet2_id === atletId ? h.kata2 : null;
      if (k) {
        hits.push({ kata: k, source: h.nama_bagan || t("bagan lain nomor tanding ini") });
      }
    }
    return hits;
  }
  let akaRepeatHit = $derived(
    akaKata ? previousKataHits(editMatch?.atlet1_id).find((h) => kataKey(h.kata) === kataKey(akaKata)) ?? null : null
  );
  let aoRepeatHit = $derived(
    aoKata ? previousKataHits(editMatch?.atlet2_id).find((h) => kataKey(h.kata) === kataKey(aoKata)) ?? null : null
  );
  let pickerUsedKataMap = $derived.by(() => {
    const atletId = pickerTarget === "aka" ? editMatch?.atlet1_id : editMatch?.atlet2_id;
    const map = new Map<string, string>();
    for (const h of previousKataHits(atletId)) {
      const key = kataKey(h.kata);
      if (key && !map.has(key)) map.set(key, h.source);
    }
    return map;
  });

  // Auto-scroll active category tab into view when viewBaganId changes
  $effect(() => {
    const activeId = viewBaganId;
    if (!activeId || !baganTabsEl) return;
    const btn = baganTabsEl.querySelector<HTMLElement>(`[data-bagan-tab="${activeId}"]`);
    btn?.scrollIntoView({ behavior: "smooth", inline: "nearest", block: "nearest" });
  });

  let toastMessage = $state<string | null>(null);
  let toastTimer: ReturnType<typeof setTimeout> | null = null;
  function showToast(msg: string) {
    toastMessage = msg;
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(() => (toastMessage = null), 2200);
  }

  // ---- Data loading ----
  async function getJson(path: string): Promise<any> {
    const controller = new AbortController();
    const timeout = setTimeout(() => controller.abort(), 8000);
    try {
      const res = await venueFetch(path, { cache: "no-store", signal: controller.signal });
      if (!res.ok) throw new Error(t("HTTP {status}", { status: res.status }));
      const json = await res.json();
      return json?.status === "success" ? json.data : (json?.data ?? null);
    } finally {
      clearTimeout(timeout);
    }
  }

  /** Bouts of the tatami on screen; returns the bagan of the bout its control panel has open */
  async function fetchTatamiMatches(): Promise<number | null> {
    const t = viewTatami;
    let currentBagan: number | null = null;
    try {
      const current = await getJson(`/api/tatami/${t}/current-match${eventQuery}`).catch(() => null);
      const all = await getJson(`/api/tatami/${t}/matches${eventQuery}`).catch(() => null);
      if (t !== viewTatami) return null; // switched tatami meanwhile
      if (Array.isArray(all)) tatamiMatches = all;
      if (current?.id && !livePanelMatchId) livePanelMatchId = Number(current.id);
      currentBagan = current?.bagan_id ? Number(current.bagan_id) : null;
      const anyBagan = currentBagan ?? tatamiMatches[0]?.bagan_id ?? null;
      if (!eventFromUrl && !eventFromMatch && anyBagan) {
        const b = await getJson(`/api/bagan/${anyBagan}`).catch(() => null);
        if (b?.event_id) eventFromMatch = Number(b.event_id);
      }
    } catch (err) {
      console.warn("Gagal memuat partai tatami:", err);
    }
    return currentBagan;
  }

  /** Bagans, tatamis and timetable of the event (once per event, again on manual refresh) */
  async function fetchEventData(force = false) {
    const ev = eventId;
    if (!ev || (!force && eventDataFor === ev)) return;
    eventDataFor = ev;
    const [bagans, tatamis, timetable] = await Promise.all([
      getJson(`/api/bagans/${ev}`).catch(() => null),
      getJson(`/api/tatamis/${ev}`).catch(() => null),
      getJson(`/api/timetable/${ev}`).catch(() => null),
    ]);
    if (Array.isArray(bagans)) eventBagans = bagans;
    const nums = new Set<number>();
    for (const t of [...(Array.isArray(tatamis) ? tatamis : []), ...(timetable?.tatamis ?? [])]) {
      const n = Number(t?.tatami_number);
      if (n > 0) nums.add(n);
    }
    tatamiNumbers = [...nums];
    const sched: Record<number, SchedItem[]> = {};
    const days = [...(timetable?.days ?? [])].sort((a: any, b: any) => (a.order ?? 0) - (b.order ?? 0));
    for (const day of days) {
      const rows = [...(day.rows ?? [])].sort((a: any, b: any) => (a.order ?? 0) - (b.order ?? 0));
      for (const row of rows) {
        for (const cell of row.cells ?? []) {
          const n = Number(cell.tatami_number);
          const nt = Number(cell.nomor_tanding_id);
          if (!n || !nt) continue;
          (sched[n] ??= []).push({ nomorTandingId: nt, time: String(row.time_label || "").trim() });
        }
      }
    }
    schedule = sched;
  }

  async function showBagan(baganId: number | null) {
    if (!baganId) {
      viewBaganId = null;
      viewBagan = null;
      baganMatches = [];
      categoryKataHistory = [];
      return;
    }
    const switching = baganId !== viewBaganId;
    viewBaganId = baganId;
    if (switching) {
      baganMatches = [];
      categoryKataHistory = [];
      editMatchId = null;
    }
    isLoading = true;
    try {
      const [b, list] = await Promise.all([getJson(`/api/bagan/${baganId}`), getJson(`/api/detail-bagan/${baganId}`)]);
      if (viewBaganId !== baganId) return;
      viewBagan = b;
      baganMatches = (Array.isArray(list) ? list : []).filter((m: any) => !m.team);
      if (b && isKataBagan(b) && b.nomor_tanding_id) {
        const hist = await getJson(`/api/category/${b.nomor_tanding_id}/kata-history`).catch(() => []);
        if (viewBaganId === baganId) {
          categoryKataHistory = Array.isArray(hist) ? hist : [];
        }
      } else {
        categoryKataHistory = [];
      }
      // Kata sheet open: keep it in step with the reloaded bout
      if (editMatch && Date.now() > ignoreLiveUntil) {
        akaKata = editMatch.kata1 || "";
        aoKata = editMatch.kata2 || "";
      }
    } catch (err) {
      console.warn("Gagal memuat bagan:", err);
    } finally {
      isLoading = false;
    }
  }

  /** Bagan of the bout open in the control panel of the tatami on screen */
  function panelBaganId(): number | null {
    if (!livePanelMatchId) return null;
    if (livePanelBaganId) return livePanelBaganId;
    const m = tatamiMatches.find((x) => x.id === livePanelMatchId) ?? baganMatches.find((x) => x.id === livePanelMatchId);
    return m?.bagan_id ? Number(m.bagan_id) : null;
  }

  async function refreshAll(force = false) {
    const currentBagan = await fetchTatamiMatches();
    await fetchEventData(force);
    const listed = viewBaganId && tatamiBagans.some((b) => b.id === viewBaganId) ? viewBaganId : null;
    const pick = followTatami
      ? panelBaganId() ?? listed ?? currentBagan ?? tatamiBagans[0]?.id ?? null
      : listed ?? currentBagan ?? tatamiBagans[0]?.id ?? null;
    await showBagan(pick);
  }

  // Many bracket updates arrive in a burst (and from two sockets): reload once
  let refreshTimer: ReturnType<typeof setTimeout> | null = null;
  function scheduleRefresh() {
    if (refreshTimer) clearTimeout(refreshTimer);
    refreshTimer = setTimeout(() => refreshAll(), 300);
  }

  /** socket that hears the control panel of the tatami on screen */
  function liveSocket(): TatamiSocket | null {
    return isHomeTatami ? socket : viewSocket;
  }

  function setFollow(on: boolean) {
    followTatami = on;
    try {
      localStorage.setItem(FOLLOW_KEY, on ? "1" : "0");
    } catch {}
    if (on) {
      showBagan(panelBaganId() ?? viewBaganId ?? tatamiBagans[0]?.id ?? null);
      liveSocket()?.send({ type: "request_tatami_state", tatami: viewTatami });
    }
  }

  function switchTatami(t: number) {
    if (t === viewTatami) return;
    viewTatami = t;
    editMatchId = null;
    isPickerOpen = false;
    tatamiMatches = [];
    livePanelMatchId = null;
    livePanelBaganId = null;
    viewBaganId = null;
    viewBagan = null;
    baganMatches = [];
    viewSocket?.close();
    viewSocket = null;
    if (t !== tatamiNumber) {
      viewSocket = connectTatamiSocket(
        "lo-kata",
        t,
        (msg) => {
          linkStatus = "live";
          onSocketMessage(msg);
        },
        (sock) => {
          linkStatus = "live";
          sock.send({ type: "request_tatami_state", tatami: t });
        },
        () => {
          linkStatus = typeof navigator !== "undefined" && navigator.onLine === false ? "offline" : "connecting";
        },
        { staleMs: 15000, onStale: (sock) => sock.send({ type: "request_tatami_state", tatami: t }) }
      );
    } else {
      socket?.send({ type: "request_tatami_state", tatami: t });
    }
    refreshAll();
  }

  // ---- Sheet of the tapped bout ----
  function openSheet(m: any) {
    if (!m || (!m.atlet1_id && !m.atlet2_id)) return;
    editMatchId = m.id;
    akaKata = m.kata1 || "";
    aoKata = m.kata2 || "";
    sendStatus = "idle";
  }
  function closeSheet() {
    editMatchId = null;
    isPickerOpen = false;
  }

  function openPicker(target: "aka" | "ao") {
    pickerTarget = target;
    searchQuery = "";
    isPickerOpen = true;
  }
  function selectKata(kata: KataItem) {
    if (pickerTarget === "aka") akaKata = kata.label;
    else aoKata = kata.label;
    isPickerOpen = false;
    sendKata();
  }
  function clearKata(target: "aka" | "ao") {
    if (target === "aka") akaKata = "";
    else aoKata = "";
    sendKata();
  }

  function patchMatch(id: number, kata1: string | null, kata2: string | null) {
    baganMatches = baganMatches.map((x) => (x.id === id ? { ...x, kata1, kata2 } : x));
    tatamiMatches = tatamiMatches.map((x) => (x.id === id ? { ...x, kata1, kata2 } : x));
    categoryKataHistory = categoryKataHistory.map((h) => (h.match_id === id ? { ...h, kata1, kata2 } : h));
  }

  /** Save on the host (it tells the control panel) and send over the live socket */
  async function sendKata() {
    const m = editMatch;
    if (!m) return;
    const prevKata1 = m.kata1 ?? null;
    const prevKata2 = m.kata2 ?? null;
    const kata1 = akaKata || null;
    const kata2 = aoKata || null;
    // Bout of the tatami on screen: its control panel; any other bout: every control panel
    // (each one only takes kata for the bout it has open)
    const onViewTatami = tatamiMatches.some((x) => x.id === m.id) || m.id === livePanelMatchId;
    const target = onViewTatami ? viewTatami : 0;
    sendStatus = "sending";
    ignoreLiveUntil = Date.now() + 2500;
    patchMatch(m.id, kata1, kata2);
    const controller = new AbortController();
    const timeout = setTimeout(() => controller.abort(), 8000);
    try {
      const res = await venueFetch("/api/match/save-kata", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ match_id: m.id, tatami: target, kata1, kata2 }),
        signal: controller.signal,
      });
      if (!res.ok) throw new Error(t("HTTP {status}", { status: res.status }));
      const msg = { type: "lo_kata_broadcast", tatami: target, match_id: m.id, kata_aka: kata1 ?? "", kata_ao: kata2 ?? "" };
      (liveSocket() ?? socket)?.send(msg);
      // Same machine as the control panel: instant, also without the network
      try {
        const bc = new BroadcastChannel("ambrilindo_live_sync");
        bc.postMessage(msg);
        bc.close();
      } catch {}
      sendStatus = "sent";
      if (typeof navigator !== "undefined" && navigator.vibrate) navigator.vibrate(30);
    } catch (err) {
      console.error("Gagal mengirim kata:", err);
      // Roll back optimistic bracket mutation so unsaved kata never lingers on the tree
      patchMatch(m.id, prevKata1, prevKata2);
      ignoreLiveUntil = 0;
      sendStatus = "error";
      showToast(t("Kata belum terkirim. Tekan Kirim ulang."));
    } finally {
      clearTimeout(timeout);
    }
  }

  // ---- Realtime ----
  /** Control panel live state: which bout is open, and the kata it shows */
  function handleLiveState(d: any) {
    if (!d || Number(d.tatami) !== viewTatami) return;
    const mId = d.matchId ? Number(d.matchId) : null;
    const changed = mId !== livePanelMatchId;
    livePanelMatchId = mId;
    livePanelBaganId = mId && d.baganId ? Number(d.baganId) : null;
    if (followTatami && mId && changed) {
      const b = panelBaganId();
      if (b && b !== viewBaganId) showBagan(b);
      else if (!b) refreshAll(); // a bout we do not know yet
    }
    if (mId && d.isKata !== false && Date.now() > ignoreLiveUntil) {
      const a = typeof d.aka?.kataName === "string" ? d.aka.kataName : null;
      const o = typeof d.ao?.kataName === "string" ? d.ao.kataName : null;
      if (a !== null && o !== null) {
        const known = baganMatches.find((x) => x.id === mId) ?? tatamiMatches.find((x) => x.id === mId);
        if (known && ((known.kata1 || "") !== a || (known.kata2 || "") !== o)) patchMatch(mId, a || null, o || null);
        if (editMatchId === mId) {
          akaKata = a;
          aoKata = o;
        }
      }
    }
  }

  /** Kata sent by another LO tablet (or this one, echoed) */
  function handleKataBroadcast(d: any) {
    const mId = Number(d?.match_id) || null;
    if (!mId) return;
    const kata1 = d.kata_aka ? String(d.kata_aka) : null;
    const kata2 = d.kata_ao ? String(d.kata_ao) : null;
    patchMatch(mId, kata1, kata2);
    if (editMatchId === mId && Date.now() > ignoreLiveUntil) {
      akaKata = kata1 || "";
      aoKata = kata2 || "";
    }
  }

  function onSocketMessage(msg: any) {
    if (msg?.type === "tatami_live_state") handleLiveState(msg.payload || msg.data);
    else if (msg?.type === "lo_kata_broadcast") handleKataBroadcast(msg.payload || msg);
    else if (msg?.type === "bracket_updated") scheduleRefresh();
  }

  async function pollOverHttp() {
    if (linkStatus === "live" || isPollingHttp) return;
    isPollingHttp = true;
    const controller = new AbortController();
    const timeout = setTimeout(() => controller.abort(), 5000);
    try {
      const res = await venueFetch(`/api/tatami/${viewTatami}/live-state?_t=${Date.now()}`, {
        cache: "no-store",
        signal: controller.signal,
      });
      if (!res.ok) throw new Error(t("HTTP {status}", { status: res.status }));
      const json = await res.json();
      httpOk = true;
      if (json?.data) handleLiveState(json.data);
    } catch {
      httpOk = false;
    } finally {
      clearTimeout(timeout);
      isPollingHttp = false;
    }
  }

  onMount(() => {
    refreshAll();
    socket = connectTatamiSocket(
      "lo-kata",
      tatamiNumber,
      (msg) => {
        linkStatus = "live";
        onSocketMessage(msg);
      },
      (sock) => {
        linkStatus = "live";
        // Whatever changed while offline: reload and ask the control panel for its state
        refreshAll();
        if (isHomeTatami) sock.send({ type: "request_tatami_state", tatami: tatamiNumber });
        else viewSocket?.send({ type: "request_tatami_state", tatami: viewTatami });
      },
      () => (linkStatus = typeof navigator !== "undefined" && navigator.onLine === false ? "offline" : "connecting"),
      { staleMs: 15000, onStale: (sock) => sock.send({ type: "request_tatami_state", tatami: tatamiNumber }) }
    );
    const httpPoll = setInterval(pollOverHttp, 4000);
    return () => {
      socket?.close();
      viewSocket?.close();
      clearInterval(httpPoll);
      if (toastTimer) clearTimeout(toastTimer);
      if (refreshTimer) clearTimeout(refreshTimer);
    };
  });

  const roundLabel = (m: DetailBaganItem) => roundName(m, viewBagan, baganMatches);
</script>

<svelte:head>
  <title>{t("LO • Tatami {number}", { number: tatamiNumber })}</title>
  <meta name="viewport" content="width=device-width, initial-scale=1.0, maximum-scale=1.0, user-scalable=no" />
</svelte:head>

<svelte:window
  onkeydown={(e) => {
    if (e.key !== "Escape") return;
    if (isPickerOpen) isPickerOpen = false;
    else if (editMatchId) closeSheet();
  }}
/>

<div class="fixed inset-0 bg-[#0c0e12] text-zinc-100 flex flex-col select-none font-sans overflow-hidden touch-manipulation">
  <!-- Header -->
  <VenueHeader role={t("LO")} tatami={tatamiNumber}
    status={linkStatus === "live" ? "live" : viaHttp ? "backup" : linkStatus}
    onRefresh={() => refreshAll(true)} refreshing={isLoading} />

  <!-- Which tatami (own or a neighbouring one) and which bagan, in the order of its schedule -->
  <div class="bg-[#111317] border-b border-white/[0.06] px-4 py-2 flex flex-col gap-2 shrink-0">
    <div class="flex flex-wrap items-center gap-x-3 gap-y-2">
      <div class="flex items-center gap-1.5 overflow-x-auto scrollbar-thin min-w-0">
        <span class="text-[13px] leading-4 font-bold text-zinc-400 shrink-0">{t("Tatami")}</span>
        {#each tatamiChoices as it (it)}
          <button
            type="button"
            onclick={() => switchTatami(it)}
            class="shrink-0 min-w-9 h-11 px-2.5 rounded-lg text-[13px] leading-4 font-black transition border {viewTatami === it ? 'bg-purple-500/20 text-white border-purple-400' : 'bg-white/[0.03] text-zinc-400 border-white/10 hover:text-white'}"
            title={it === tatamiNumber ? t("Tatami {number} (tatamimu)", { number: it }) : t("Lihat tatami {number}", { number: it })}
          >
            {it}{#if it === tatamiNumber}<span class="ml-1.5 inline-block w-2 h-2 rounded-full bg-purple-300"></span>{/if}
          </button>
        {/each}
      </div>
      <button type="button" role="switch" aria-checked={followTatami} onclick={() => setFollow(!followTatami)} class="h-11 flex items-center gap-2 text-sm font-bold shrink-0 sm:ml-auto">
        <span class="relative w-9 h-5 rounded-full transition {followTatami ? 'bg-purple-500' : 'bg-white/[0.12]'}">
          <span class="absolute top-0.5 w-4 h-4 rounded-full bg-white transition-all {followTatami ? 'left-[18px]' : 'left-0.5'}"></span>
        </span>
        <span class={followTatami ? "text-white" : "text-zinc-400"}>{t("Ikuti panel skor")}</span>
      </button>
    </div>
    {#if !isHomeTatami}
      <div class="text-[13px] leading-4 font-semibold text-amber-300">{t("Sedang melihat Tatami {a}. Tatamimu {b}.", { a: viewTatami, b: tatamiNumber })}</div>
    {/if}
    <div bind:this={baganTabsEl} class="flex items-center gap-1.5 overflow-x-auto scrollbar-thin">
      {#each tatamiBagans as b (b.id)}
        <button
          type="button"
          data-bagan-tab={b.id}
          onclick={() => showBagan(b.id)}
          class="shrink-0 px-3 h-11 rounded-lg text-[13px] leading-4 font-semibold transition border flex items-center gap-1.5 {viewBaganId === b.id ? 'bg-purple-500/20 text-white border-purple-400' : 'bg-white/[0.03] text-zinc-400 border-white/10 hover:text-white'}"
        >
          {#if b.time}<span class="text-[13px] leading-4 text-zinc-400">{b.time}</span>{/if}
          <span class="px-1.5 py-px rounded text-[13px] leading-4 font-bold {b.kata ? 'bg-purple-500/20 text-purple-200 border border-purple-400/30' : 'bg-amber-500/15 text-amber-200 border border-amber-400/30'}">
            {b.kata ? t("Kata") : t("Kumite")}
          </span>
          <span>{b.nama_bagan}</span>
          {#if b.id === panelBaganId()}<span class="inline-block w-1.5 h-1.5 rounded-full bg-emerald-400"></span>{/if}
        </button>
      {:else}
        <span class="text-[13px] leading-4 text-zinc-400">{t("Belum ada bagan di tatami {number}", { number: viewTatami })}</span>
      {/each}
    </div>
  </div>

  {#if toastMessage}
    <div class="fixed top-14 left-1/2 -translate-x-1/2 z-[60] bg-red-600 text-white px-4 py-2 rounded-xl text-[13px] leading-4 font-bold shadow-2xl">{toastMessage}</div>
  {/if}

  <!-- The bracket: tap a bout (kata: set its kata; kumite: its athletes) -->
  <VenueBracket
    bagan={viewBagan}
    matches={baganMatches}
    liveId={livePanelMatchId}
    emptyText={isLoading ? t("Membuka bagan…") : tatamiBagans.length ? t("Pilih bagan") : t("Belum ada bagan di tatami {number}", { number: viewTatami })}
    showKata={viewIsKata}
    hideScores
    clickHint={viewIsKata ? t("Pilih kata") : t("Lihat atlet")}
    onOpen={openSheet}
  />


  <!-- Sheet of the tapped bout: kata entry (kata) or the athletes (kumite) -->
  {#if editMatch}
    <div class="fixed inset-0 z-40 flex items-center justify-center p-4 bg-black/60 backdrop-blur-xs" role="presentation" onclick={closeSheet}>
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <div
        class="w-full sm:max-w-xl bg-[#181a20] border border-white/10 rounded-2xl shadow-2xl flex flex-col max-h-[85dvh]"
        role="dialog"
        aria-modal="true"
        tabindex="-1"
        onclick={(e) => e.stopPropagation()}
      >
        <div class="px-4 py-3 border-b border-white/10 flex items-center justify-between gap-2">
          <div class="min-w-0">
            <div class="text-sm font-black text-white uppercase truncate">{t("Partai {no} · {round}", { no: editMatch.urutan || 1, round: roundLabel(editMatch) })}</div>
            <div class="text-[13px] leading-4 {editMatch.id === livePanelMatchId ? 'text-emerald-300' : 'text-zinc-400'}">
              {editMatch.id === livePanelMatchId ? t("Sedang dibuka di panel skor") : (viewBagan?.nama_bagan ?? "")}{isHomeTatami ? "" : ` ${t("· Tatami {number}", { number: viewTatami })}`}
            </div>
          </div>
          <button onclick={closeSheet} aria-label={t("Tutup")} class="w-11 h-11 shrink-0 flex items-center justify-center rounded-lg hover:bg-white/10 text-zinc-400 hover:text-white transition">
            <svg class="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12" /></svg>
          </button>
        </div>

        <div class="p-3 flex flex-col gap-3 overflow-y-auto">
          {#if editMatch.selesai}
            <div class="px-3 py-2 rounded-xl bg-amber-500/10 border border-amber-500/35 text-amber-200 text-[13px] leading-4 font-semibold">
              {t("Partai ini sudah selesai.{note}", { note: viewIsKata ? ` ${t("Mengganti kata tidak mengubah hasilnya.")}` : "" })}
            </div>
          {/if}
          {#each [["aka", "AKA"], ["ao", "AO"]] as const as [side, label] (side)}
            {@const kata = side === "aka" ? akaKata : aoKata}
            {@const repeatHit = side === "aka" ? akaRepeatHit : aoRepeatHit}
            {@const name = side === "aka" ? editMatch.atlet1_nama : editMatch.atlet2_nama}
            <div class="bg-[#16181f] border-2 rounded-2xl p-3 flex flex-col gap-2.5 {side === 'aka' ? 'border-red-600/70' : 'border-blue-600/70'}">
              <div class="min-w-0">
                <div class="flex items-center gap-2 min-w-0">
                  <span class="px-2 py-0.5 rounded text-white font-black text-[13px] leading-4 shrink-0 {side === 'aka' ? 'bg-red-600' : 'bg-blue-600'}">{label}</span>
                  <h2 class="text-base font-black text-white truncate">{name || t("BYE")}</h2>
                </div>
                <p class="text-[13px] leading-4 text-zinc-400 mt-0.5 font-medium truncate">{(side === "aka" ? editMatch.atlet1_kontingen : editMatch.atlet2_kontingen) || "-"}</p>
              </div>
              {#if viewIsKata}
              <div class="flex items-center justify-between gap-2 bg-[#101216] border border-white/10 rounded-xl p-2.5">
                <span class="text-sm font-black truncate {kata ? (side === 'aka' ? 'text-red-400' : 'text-blue-400') : 'text-zinc-400'}">{kata || t("Belum dipilih")}</span>
                <div class="flex items-center gap-1.5 shrink-0">
                  {#if kata}
                    <button type="button" onclick={() => clearKata(side)} class="h-11 px-2.5 bg-white/[0.04] hover:bg-white/[0.08] text-zinc-300 border border-white/10 font-semibold text-[13px] leading-4 rounded-xl transition">
                      {t("Hapus")}
                    </button>
                  {/if}
                  <button
                    type="button"
                    onclick={() => openPicker(side)}
                    disabled={!name}
                    class="h-11 px-3.5 active:scale-95 text-white font-bold text-[13px] leading-4 rounded-xl shadow transition disabled:opacity-40 {side === 'aka' ? 'bg-red-600 hover:bg-red-500' : 'bg-blue-600 hover:bg-blue-500'}"
                  >
                    {kata ? t("Ganti") : t("Pilih kata")}
                  </button>
                </div>
              </div>
              {#if repeatHit}
                <div class="px-3 py-2 rounded-xl bg-amber-500/15 border border-amber-500/40 text-amber-300 text-[13px] leading-4 font-semibold flex items-center gap-2">
                  <svg class="w-4 h-4 shrink-0 inline-block align-[-3px]" fill="none" stroke="currentColor" viewBox="0 0 24 24" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2.2" d="M12 9v4m0 4h.01M10.3 3.9L1.8 18a2 2 0 001.7 3h17a2 2 0 001.7-3L13.7 3.9a2 2 0 00-3.4 0z" /></svg>
                  <span>{t("{kata} sudah dimainkan atlet ini di {source}", { kata, source: repeatHit.source })}</span>
                </div>
              {/if}
              {/if}
            </div>
          {/each}
        </div>

        <div class="px-4 py-3 border-t border-white/10 flex items-center gap-3">
          <div class="flex-1 min-w-0 text-[13px] leading-4 font-bold flex items-center gap-2">
            {#if !viewIsKata}
              <span class="text-zinc-400 truncate">{(editMatch.atlet1_nama && editMatch.atlet2_nama) ? t("Panggil kedua atlet ke tatami") : t("Lawannya belum ada")}</span>
            {:else if sendStatus === "sending"}
              <span class="w-2 h-2 rounded-full bg-amber-300 animate-pulse shrink-0"></span><span class="text-amber-300 truncate">{t("Mengirim…")}</span>
            {:else if sendStatus === "sent"}
              <span class="w-2 h-2 rounded-full bg-emerald-400 shrink-0"></span>
              <span class="text-emerald-300 truncate">{editMatch.id === livePanelMatchId ? t("Sudah tampil di panel skor") : t("Tersimpan")}</span>
            {:else if sendStatus === "error"}
              <span class="w-2 h-2 rounded-full bg-red-400 shrink-0"></span><span class="text-red-300 truncate">{t("Belum terkirim")}</span>
            {:else}
              <span class="text-zinc-400 truncate"></span>
            {/if}
          </div>
          {#if sendStatus === "error"}
            <button onclick={sendKata} class="h-11 px-5 shrink-0 bg-red-600 hover:bg-red-500 text-white font-black text-[13px] leading-4 rounded-xl shadow-xl">{t("Kirim ulang")}</button>
          {/if}
          <button onclick={closeSheet} class="h-11 px-5 shrink-0 bg-white text-black hover:bg-zinc-200 font-bold text-[13px] leading-4 rounded-xl shadow-md">{t("Selesai", { ctx: "tombol" })}</button>
        </div>
      </div>
    </div>
  {/if}

  <!-- Kata picker -->
  {#if isPickerOpen}
    <div
      class="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/75 backdrop-blur-xs select-none"
      role="presentation"
      onclick={(e) => {
        if (e.target === e.currentTarget) isPickerOpen = false;
      }}
    >
      <div
        class="bg-[#181a20] border border-white/10 rounded-2xl p-5 shadow-2xl max-w-md w-full flex flex-col max-h-[85vh]"
        role="dialog"
        aria-modal="true"
        aria-label={t("Pilih kata")}
      >
        <div class="flex items-center justify-between pb-3 border-b border-white/10">
          <div class="flex items-center gap-2">
            <span class="px-2 py-0.5 rounded text-[13px] leading-4 font-black text-white {pickerTarget === 'aka' ? 'bg-red-600' : 'bg-blue-600'}">
              {pickerTarget === "aka" ? "AKA" : "AO"}
            </span>
            <h3 class="text-lg font-black text-white">{t("Pilih kata")}</h3>
          </div>
          <button onclick={() => (isPickerOpen = false)} aria-label={t("Tutup daftar kata")} class="w-11 h-11 shrink-0 flex items-center justify-center rounded-lg hover:bg-white/10 text-zinc-400 hover:text-white transition">
            <svg class="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12" /></svg>
          </button>
        </div>
        <div class="py-3">
          <input
            type="text"
            bind:value={searchQuery}
            placeholder={t("Cari nama kata")}
            class="w-full bg-[#111317] border border-white/10 rounded-xl px-3 h-11 text-base text-white placeholder-zinc-500 focus:outline-none focus:border-purple-400 select-text"
          />
        </div>
        <div class="flex-1 min-h-0 overflow-y-auto space-y-1 pr-1">
          {#each filteredKataList as item (item.code)}
            {@const usedSource = pickerUsedKataMap.get(kataKey(item.label)) ?? pickerUsedKataMap.get(kataKey(item.name))}
            <button
              type="button"
              onclick={() => selectKata(item)}
              class="w-full px-3 py-2.5 rounded-xl text-left transition flex items-center justify-between gap-2 {usedSource
                ? 'bg-amber-500/10 hover:bg-amber-500/15 border border-amber-500/30 text-amber-100'
                : 'hover:bg-white/[0.06] text-zinc-200'}"
            >
              <div class="min-w-0">
                <span class="font-bold text-[13px] leading-4 text-white block truncate">{item.name}</span>
                <span class="text-[13px] leading-4 text-zinc-400 block">
                  {item.code}{#if usedSource} · <span class="text-amber-300">{usedSource}</span>{/if}
                </span>
              </div>
              {#if usedSource}
                <span class="px-1.5 py-0.5 rounded bg-amber-500/20 border border-amber-400/40 text-amber-200 text-[13px] leading-4 font-bold shrink-0">{t("Sudah dipakai")}</span>
              {:else}
                <svg class="w-4 h-4 text-zinc-400 shrink-0" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M9 5l7 7-7 7" /></svg>
              {/if}
            </button>
          {:else}
            <div class="p-6 text-center text-zinc-400 text-[13px] leading-4">{t("Tidak ada kata dengan nama itu")}</div>
          {/each}
        </div>
      </div>
    </div>
  {/if}
</div>
