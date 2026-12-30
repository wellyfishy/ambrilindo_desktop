<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import { reason } from "$lib/eventData.svelte";
  // Tatami Manager: the brackets of a tatami (kata and kumite), like LO Kata, to assign the
  // referee and judges of each bout. Every bout uses its tatami's team unless a seat is
  // changed for that bout; the team of any tatami can be set here too.
  // Realtime: follows the bout open in the control panel (live state); the shared socket
  // reconnects by itself and every reconnect reloads the brackets and asks for the state.
  import { onMount } from "svelte";
  import { page } from "$app/state";
  import { connectTatamiSocket, type TatamiSocket } from "$lib/liveSync";
  import { apiCall, getHostBaseUrl, venueFetch } from "$lib/api_client";
  import type { BoutPanel, BoutStatusRow, RefereeBusy, RevisionNotice, TatamiItem, TatamiPanelOverview, WasitItem } from "$lib/types";
  import {
    BOUT_STATUS_CLASS,
    BOUT_STATUS_LABEL,
    KATA_JUDGE_OPTIONS,
    KUMITE_JUDGE_OPTIONS,
    TEAM_SEATS,
    boutJudgeCount,
    boutSeats,
    busyReason,
    conflictReason,
    effectivePanel,
    isKataCategory,
    isPanelConflict,
    panelConflictText,
    placeInSeat,
    takenForSeat,
    type SeatHolder,
  } from "$lib/refereeSeats";
  import RefereeAvatar from "$lib/components/RefereeAvatar.svelte";
  import RefereePicker from "$lib/components/RefereePicker.svelte";
  import RefereeSeatCard from "$lib/components/RefereeSeatCard.svelte";
  import type { DetailBaganItem } from "$lib/types";
  import VenueBracket, { roundName } from "$lib/components/VenueBracket.svelte";
  import BoutCorners from "$lib/components/BoutCorners.svelte";
  import VenueHeader from "$lib/components/VenueHeader.svelte";

  let tatamiNumber = $derived(Number(page.params.tatami || "1"));
  let eventFromUrl = $derived(Number(page.url.searchParams.get("event")) || null);
  let eventFromMatch = $state<number | null>(null);
  let eventId = $derived(eventFromUrl ?? eventFromMatch);
  let eventQuery = $derived(eventId ? `?event=${eventId}` : "");

  type LinkStatus = "connecting" | "live" | "offline";
  let linkStatus = $state<LinkStatus>("connecting");
  let socket: TatamiSocket | null = null;

  // ---- Follow the tatami (default) or browse any bagan of the event ----
  const FOLLOW_KEY = "ambrilindo.tatamiManager.follow";
  function readFollow(): boolean {
    try {
      return localStorage.getItem(FOLLOW_KEY) !== "0";
    } catch {
      return true;
    }
  }
  let followTatami = $state(readFollow());

  // Bouts assigned to this tatami (which bagan run here, and the open bout's bagan)
  let tatamiMatches = $state<any[]>([]);
  let tatamiBagans = $derived.by(() => {
    const seen = new Map<number, string>();
    for (const m of tatamiMatches) if (m.bagan_id && !seen.has(m.bagan_id)) seen.set(m.bagan_id, m.nama_bagan || t("Bagan {no}", { no: m.bagan_id }));
    // the bagan running in the control panel, also when its bouts are not assigned to this tatami
    if (livePanelBaganId && !seen.has(livePanelBaganId)) {
      seen.set(livePanelBaganId, viewBagan?.id === livePanelBaganId ? viewBagan.nama_bagan : t("Bagan {no}", { no: livePanelBaganId }));
    }
    return [...seen].map(([id, nama_bagan]) => ({ id, nama_bagan }));
  });
  let eventBagans = $state<any[]>([]);

  // Bracket on screen
  let viewBaganId = $state<number | null>(null);
  let viewBagan = $state<any | null>(null);
  let baganMatches = $state<any[]>([]);
  let isLoading = $state(false);

  let livePanelMatchId = $state<number | null>(null);
  /** bagan of the bout open in the control panel, as sent in its live state */
  let livePanelBaganId = $state<number | null>(null);

  // Bout being viewed (assignment sheet)
  let editMatchId = $state<number | null>(null);
  let editMatch = $derived(editMatchId ? baganMatches.find((m) => m.id === editMatchId) ?? null : null);

  // Kata or kumite: decides the officials of a bout
  let isKataBagan = $derived(!!viewBagan && (String(viewBagan.tipe_tanding) === "1" || /KATA/i.test(viewBagan.nama_bagan || "")));

  // ---- Referees ----
  let wasits = $state<WasitItem[]>([]);
  let tatamiList = $state<TatamiItem[]>([]);
  /** kata judges of this tatami (3 / 5 / 7), from the control panel's live state */
  let kataJudges = $state(5);

  // Bout panel (sheet)
  let boutPanel = $state<BoutPanel | null>(null);
  let boutError = $state("");
  let boutSaving = $state(false);
  let boutIsKata = $derived(boutPanel ? isKataCategory(boutPanel.category) : isKataBagan);
  /** judges of the open bout: kumite 2/4, kata 3/5/7 */
  let judgeCount = $derived(
    boutJudgeCount(boutPanel ?? { category: isKataBagan ? "KATA" : "KUMITE", judges: null, tatami_kumite_judges: null, tatami_kata_judges: null }, kataJudges)
  );
  let seats = $derived(boutSeats(boutPanel?.category ?? (isKataBagan ? "KATA" : "KUMITE"), judgeCount));
  /** shown after a pick: who was placed, and a ⚠ when they conflict with AKA / AO */
  let boutNotice = $state<{ text: string; warn: boolean } | null>(null);
  let noticeTimer: ReturnType<typeof setTimeout> | null = null;
  function showNotice(text: string, warn: boolean) {
    boutNotice = { text, warn };
    if (noticeTimer) clearTimeout(noticeTimer);
    noticeTimer = setTimeout(() => (boutNotice = null), warn ? 8000 : 3000);
  }

  // Landscape tablet / phone: the bout sheet is laid out side by side
  let wideSheet = $state(false);
  let effective = $derived(boutPanel ? effectivePanel(boutPanel, seats) : null);
  let filledCount = $derived(effective ? Object.values(effective.seats).filter(Boolean).length : 0);

  // Picker (bout seat or team seat)
  let pickFor = $state<{ kind: "bout" | "team"; seat: string; label: string } | null>(null);

  // Team sheet (any tatami)
  let teamOpen = $state(false);
  let teamTatamiNumber = $state<number | null>(null);
  let teamOverview = $state<TatamiPanelOverview | null>(null);
  let teamError = $state("");
  let teamTatamiId = $derived(tatamiList.find((t) => t.tatami_number === (teamTatamiNumber ?? tatamiNumber))?.id ?? null);

  // Inline confirmation dialog (replaces native browser confirm())
  let pendingConfirm = $state<{
    title: string;
    message: string;
    confirmLabel: string;
    tone?: "amber" | "white";
    onConfirm: () => void | Promise<void>;
  } | null>(null);

  function askConfirm(opts: {
    title: string;
    message: string;
    confirmLabel: string;
    tone?: "amber" | "white";
    onConfirm: () => void | Promise<void>;
  }) {
    pendingConfirm = opts;
  }

  function errText(e: any): string {
    return reason(e);
  }

  async function loadWasits() {
    if (!eventId) return;
    try {
      wasits = await apiCall<WasitItem[]>("get_wasits", { eventId });
    } catch (e) {
      console.warn("Gagal memuat wasit:", e);
    }
  }

  /** referees seated on a tatami right now (double booking check) */
  let busy = $state<RefereeBusy[]>([]);
  async function loadBusy() {
    if (!eventId) return;
    try {
      busy = await apiCall<RefereeBusy[]>("get_referee_busy", { eventId });
    } catch (e) {
      console.warn("Gagal memuat tugas wasit:", e);
    }
  }
  /** "Sedang bertugas di Tatami 2 (Partai #3)" for a referee of the open bout, else null */
  function boutBusy(wasitId: number): string | null {
    return busyReason(busy, wasitId, { tatami: boutPanel?.tatami_number ?? tatamiNumber, matchId: editMatchId });
  }

  /** Another device saved this bout in between: show its version and say so */
  async function onPanelConflict(e: unknown) {
    await loadBoutPanel();
    boutError = "";
    showNotice(`${panelConflictText(e)}`, true);
  }

  async function loadTatamis() {
    if (!eventId) return;
    try {
      tatamiList = (await apiCall<TatamiItem[]>("get_tatamis", { eventId })).sort((a, b) => (a.tatami_number || 0) - (b.tatami_number || 0));
    } catch (e) {
      console.warn("Gagal memuat tatami:", e);
    }
  }

  async function loadBoutPanel() {
    const id = editMatchId;
    if (!id) {
      boutPanel = null;
      return;
    }
    try {
      const [p] = await Promise.all([apiCall<BoutPanel>("get_bout_panel", { matchId: id, tatamiNumber }), loadBusy()]);
      if (editMatchId === id) {
        boutPanel = p;
        boutError = "";
      }
    } catch (e) {
      boutError = t("Wasit partai ini belum bisa dibuka: {e}", { e: errText(e) });
    }
  }

  async function loadTeam() {
    const id = teamTatamiId;
    if (!id || !eventId) {
      teamOverview = null;
      return;
    }
    try {
      teamOverview = await apiCall<TatamiPanelOverview>("get_tatami_panel_overview", { eventId, tatamiId: id });
    } catch (e) {
      console.warn("Gagal memuat tim tatami:", e);
    }
  }

  function refreshReferees() {
    loadWasits();
    if (editMatchId) loadBoutPanel();
    if (teamOpen) loadTeam();
  }

  /** Save this bout's own panel (seat key → referee id) */
  /** `rev`: the version this change was made on (another device saving in between refuses it) */
  async function saveBout(next: Record<string, number>, judges = judgeCount, rev = boutPanel?.rev) {
    if (!editMatchId) return;
    boutSaving = true;
    try {
      await apiCall("save_bout_panel", {
        matchId: editMatchId,
        tatamiNumber,
        judges,
        expectedRev: rev ?? null,
        seats: Object.entries(next).map(([posisi, wasit_id]) => ({ posisi, wasit_id })),
      });
      await loadBoutPanel();
    } catch (e) {
      if (isPanelConflict(e)) await onPanelConflict(e);
      else boutError = t("Belum tersimpan: {e}", { e: errText(e) });
    } finally {
      boutSaving = false;
    }
  }

  function currentSeatIds(): Record<string, number> {
    const next: Record<string, number> = {};
    for (const [k, h] of Object.entries(effective?.seats ?? {})) if (h) next[k] = h.wasit_id;
    return next;
  }

  /** Changing a submitted / approved bout makes it a draft again: ask first via inline dialog */
  function withBackToDraftConfirm(action: () => void | Promise<void>) {
    const s = boutPanel?.status ?? "draft";
    if (s === "draft") {
      void action();
      return;
    }
    const what = s === "approved" ? t("sudah disetujui chief referee") : s === "pending" ? t("sedang menunggu chief referee") : t("sudah ditetapkan");
    askConfirm({
      title: t("Ubah wasit partai ini?"),
      message: t("Wasit partai ini {what}. Kalau diubah, harus ditetapkan lagi.", { what }),
      confirmLabel: t("Ya, ubah"),
      tone: "amber",
      onConfirm: action,
    });
  }

  /** Submit: this bout's officials are final (the operator may then ask the chief referee) */
  async function executeSubmitBout(next: Record<string, number>) {
    if (!editMatchId) return;
    boutSaving = true;
    try {
      await apiCall("submit_bout_panel", {
        matchId: editMatchId,
        tatamiNumber,
        judges: judgeCount,
        expectedRev: boutPanel?.rev ?? null,
        seats: Object.entries(next).map(([posisi, wasit_id]) => ({ posisi, wasit_id })),
      });
      await Promise.all([loadBoutPanel(), loadStatuses()]);
      showNotice(t("Wasit partai ini sudah ditetapkan"), false);
    } catch (e) {
      if (isPanelConflict(e)) await onPanelConflict(e);
      else boutError = t("Belum bisa ditetapkan: {e}", { e: errText(e) });
    } finally {
      boutSaving = false;
    }
  }

  function submitBout() {
    if (!editMatchId || !effective) return;
    const next = currentSeatIds();
    const count = Object.keys(next).length;
    if (count === 0) return;
    if (count < seats.length) {
      askConfirm({
        title: t("Kursi belum lengkap"),
        message: t("Baru {n} dari {total} kursi yang terisi. Tetap tetapkan?", { n: count, total: seats.length }),
        confirmLabel: t("Tetapkan"),
        tone: "white",
        onConfirm: () => executeSubmitBout(next),
      });
      return;
    }
    void executeSubmitBout(next);
  }

  // ---- Approval status of the bouts on screen (bracket badges) ----
  let boutStatuses = $state<Record<number, BoutStatusRow>>({});
  async function loadStatuses() {
    const id = viewBaganId;
    if (!id) return;
    try {
      const rows = await apiCall<BoutStatusRow[]>("get_bagan_bout_statuses", { baganId: id });
      if (viewBaganId === id) boutStatuses = Object.fromEntries(rows.map((r) => [r.match_id, r]));
    } catch (e) {
      console.warn("Gagal memuat status partai:", e);
    }
  }
  function statusBadge(m: any): { text: string; long: string; cls: string } | null {
    if (!m || m.selesai || !m.atlet1_id || !m.atlet2_id) return null;
    const s = boutStatuses[m.id]?.status ?? "draft";
    if (s === "approved" && boutStatuses[m.id]?.revised_at) {
      return { text: t("Diubah"), long: t("Diubah chief referee"), cls: "bg-violet-500/25 text-violet-100 border-violet-400/60" };
    }
    const text = s === "draft" ? (boutStatuses[m.id]?.reject_note ? t("Ditolak") : t("Belum")) : s === "submitted" ? t("Ditetapkan") : s === "pending" ? t("Menunggu") : t("Disetujui");
    const cls = s === "draft" && boutStatuses[m.id]?.reject_note ? "bg-red-600/30 text-red-200 border-red-500/60" : BOUT_STATUS_CLASS[s];
    return { text, long: s === "pending" ? t("Menunggu chief referee") : s === "draft" && !boutStatuses[m.id]?.reject_note ? t("Wasit belum ditetapkan") : text, cls };
  }

  /**
   * Chief referee notices for this tatami: "ditolak" (until dismissed) and "direvisi" (until
   * seen; a revision stays unseen on the host, so it comes back after a reload or offline).
   */
  type CrNotice = { id: number; matchId: number; baganId: number | null; text: string; kind: "reject" | "revise" };
  let rejectNotices = $state<CrNotice[]>([]);
  let noticeSeq = 0;

  function boutLabel(p: { urutan?: number | null; category?: string | null; aka_nama?: string | null; ao_nama?: string | null }): string {
    return t("Partai {no} {name} (AO {ao} vs AKA {aka})", { no: p.urutan ?? "", name: p.category ?? "", ao: p.ao_nama ?? "-", aka: p.aka_nama ?? "-" });
  }

  function addRevisionNotice(n: RevisionNotice) {
    if (rejectNotices.some((x) => x.kind === "revise" && x.matchId === n.match_id)) return;
    rejectNotices = [
      ...rejectNotices,
      {
        id: ++noticeSeq,
        matchId: n.match_id,
        baganId: n.bagan_id,
        kind: "revise",
        text: t("{bout} diubah chief referee{note}", { bout: boutLabel(n), note: n.note ? `: ${n.note}` : "" }),
      },
    ];
  }

  async function loadUnseenRevisions() {
    try {
      const list = await apiCall<RevisionNotice[]>("get_unseen_revisions", { tatamiNumber, eventId });
      for (const n of list) addRevisionNotice(n);
    } catch (e) {
      console.warn("Gagal memuat revisi Chief Referee:", e);
    }
  }

  /** Close a notice; a revision is marked seen on the host (for every tablet of this tatami) */
  function dismissNotice(n: CrNotice) {
    rejectNotices = rejectNotices.filter((x) => x.id !== n.id);
    if (n.kind === "revise") apiCall("ack_bout_revision", { matchId: n.matchId }).then(loadStatuses).catch(() => {});
  }

  async function openNotice(n: CrNotice) {
    if (n.baganId && n.baganId !== viewBaganId) await showBagan(n.baganId);
    editMatchId = n.matchId;
    dismissNotice(n);
  }

  async function onBoutStatus(msg: any) {
    loadStatuses();
    if (editMatchId && Number(msg.match_id) === editMatchId) loadBoutPanel();
    if (msg.tatami != null && Number(msg.tatami) !== tatamiNumber) return;
    if (msg.action === "revise") {
      // the host has the full notice (bagan, names, note): ask it
      loadUnseenRevisions();
      return;
    }
    if (msg.action !== "reject") return;
    let label = t("Partai {no}", { no: msg.match_id });
    let baganId: number | null = null;
    try {
      const p = await apiCall<BoutPanel>("get_bout_panel", { matchId: Number(msg.match_id), tatamiNumber });
      label = boutLabel(p);
      baganId = baganMatches.find((m) => m.id === Number(msg.match_id))?.bagan_id ?? null;
    } catch {}
    rejectNotices = [
      ...rejectNotices,
      { id: ++noticeSeq, matchId: Number(msg.match_id), baganId, kind: "reject", text: t("{label} ditolak chief referee: {note}", { label, note: msg.note || "-" }) },
    ];
  }

  /** One seat changed (a referee moved here leaves their old seat, unless the Tatami Manager also takes Kansa / Score Supervisor) */
  function setBoutSeat(seatKey: string, holder: SeatHolder | null) {
    if (!effective || !editMatchId) return;
    withBackToDraftConfirm(async () => {
      let next = currentSeatIds();
      if (holder) {
        const placed = placeInSeat<number>(next, seatKey, holder.wasit_id, (n) => n);
        next = Object.fromEntries(Object.entries(placed).filter((e): e is [string, number] => e[1] != null));
        const warn = [boutBusy(holder.wasit_id), conflictReason(holder, boutPanel)].filter(Boolean).join(" · ");
        const label = seats.find((s) => s.key === seatKey)?.label ?? seatKey;
        showNotice(warn ? `⚠ ${holder.nama_wasit} (${label}): ${warn}` : `${holder.nama_wasit} → ${label}`, !!warn);
      } else {
        delete next[seatKey];
      }
      await saveBout(next);
    });
  }

  function openSeat(seat: { key: string; label: string }) {
    if (boutSaving) return;
    pickFor = { kind: "bout", seat: seat.key, label: seat.label };
    loadBusy();
  }

  /** Every seat of this bout empty (the tatami team no longer applies to it) */
  function clearBout() {
    withBackToDraftConfirm(async () => {
      await saveBout({});
      showNotice(t("Semua kursi partai ini dikosongkan"), false);
    });
  }

  /** Kumite 2/4, kata 3/5/7 judges for this bout; also the tatami's default for the next bouts */
  function setJudges(n: number) {
    if (!editMatchId || n === judgeCount) return;
    withBackToDraftConfirm(async () => {
      if (!editMatchId) return;
      boutSaving = true;
      try {
        const rev = await apiCall<number>("set_bout_judges", { matchId: editMatchId, tatamiNumber, judges: n, kata: boutIsKata, expectedRev: boutPanel?.rev ?? null });
        // a bout with its own panel drops the seats that no longer exist
        if (effective?.fromBout) {
          const keep = new Set(boutSeats(boutPanel?.category, n).map((s) => s.key));
          const next = Object.fromEntries(Object.entries(currentSeatIds()).filter(([k]) => keep.has(k)));
          await saveBout(next, n, rev);
        } else {
          await loadBoutPanel();
        }
      } catch (e) {
        if (isPanelConflict(e)) await onPanelConflict(e);
        else boutError = t("Belum berhasil: {e}", { e: errText(e) });
      } finally {
        boutSaving = false;
      }
    });
  }

  /** "Pakai wasit partai sebelumnya": the officials (and number of judges) of the previous bout */
  function copyPreviousBout() {
    const prevId = boutPanel?.prev_match_id;
    if (!prevId || !boutPanel) return;
    withBackToDraftConfirm(async () => {
      if (!boutPanel || !prevId) return;
      boutSaving = true;
      try {
        const prev = await apiCall<BoutPanel>("get_bout_panel", { matchId: prevId, tatamiNumber });
        const sameKind = isKataCategory(prev.category) === boutIsKata;
        const prevJudges = boutJudgeCount(prev, kataJudges);
        const prevSeats = boutSeats(prev.category, prevJudges);
        const prevEff = effectivePanel(prev, prevSeats);
        const judges = sameKind ? prevJudges : judgeCount;
        const target = boutSeats(boutPanel.category, judges);
        const next: Record<string, number> = {};
        if (sameKind) {
          for (const s of target) {
            const h = prevEff.seats[s.key];
            if (h) next[s.key] = h.wasit_id;
          }
        } else {
          // kata ↔ kumite: the same people in seat order
          const holders = prevSeats.map((s) => prevEff.seats[s.key]).filter((h): h is SeatHolder => !!h);
          target.forEach((s, i) => {
            if (holders[i]) next[s.key] = holders[i].wasit_id;
          });
        }
        let rev = boutPanel.rev;
        if (judges !== judgeCount) {
          rev = await apiCall<number>("set_bout_judges", { matchId: editMatchId, tatamiNumber, judges, kata: boutIsKata, expectedRev: rev ?? null });
        }
        const label = boutPanel.prev_label ?? t("partai sebelumnya");
        await saveBout(next, judges, rev);
        if (!boutError && boutNotice?.warn !== true) showNotice(t("Wasit {label} dipakai", { label }), false);
      } catch (e) {
        if (isPanelConflict(e)) await onPanelConflict(e);
        else boutError = t("Belum berhasil: {e}", { e: errText(e) });
      } finally {
        boutSaving = false;
      }
    });
  }

  async function setTeamSeat(seatKey: string, w: WasitItem | null) {
    if (!teamTatamiId || !eventId) return;
    teamError = "";
    try {
      if (w) {
        await apiCall("assign_wasit_tatami", { input: { event_id: eventId, tatami_id: teamTatamiId, wasit_id: w.id, posisi: seatKey } });
      } else {
        const a = teamOverview?.assignments.find((x) => x.posisi === seatKey);
        if (a) await apiCall("remove_wasit_tatami", { assignmentId: a.id });
      }
      await Promise.all([loadTeam(), loadWasits()]);
      if (editMatchId) loadBoutPanel();
    } catch (e) {
      teamError = t("Tim wasit belum tersimpan: {e}", { e: errText(e) });
    }
  }

  function openTeam() {
    teamError = "";
    teamTatamiNumber = teamTatamiNumber ?? tatamiNumber;
    teamOpen = true;
    loadTatamis();
    loadTeam();
  }

  // load referee data once the event is known; reload the bout panel when another bout opens
  $effect(() => {
    if (eventId) {
      loadWasits();
      loadTatamis();
    }
  });
  $effect(() => {
    void editMatchId;
    boutPanel = null;
    boutError = "";
    boutNotice = null;
    loadBoutPanel();
  });
  $effect(() => {
    void teamTatamiId;
    if (teamOpen) loadTeam();
  });

  // ---- Data loading ----
  async function getJson(path: string): Promise<any> {
    const controller = new AbortController();
    const timeout = setTimeout(() => controller.abort(), 8000);
    try {
      const res = await venueFetch(path, { cache: "no-store", signal: controller.signal });
      if (!res.ok) throw new Error(t("HTTP {status}", { status: res.status }));
      const json = await res.json();
      return json?.status === "success" ? json.data : null;
    } finally {
      clearTimeout(timeout);
    }
  }

  async function fetchTatamiMatches(): Promise<number | null> {
    let currentBagan: number | null = null;
    try {
      const current = await getJson(`/api/tatami/${tatamiNumber}/current-match${eventQuery}`).catch(() => null);
      const all = await getJson(`/api/tatami/${tatamiNumber}/matches${eventQuery}`).catch(() => null);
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

  async function fetchEventBagans() {
    if (!eventId) return;
    try {
      const list = await getJson(`/api/bagans/${eventId}`);
      if (Array.isArray(list)) {
        eventBagans = list.sort((a: any, b: any) => String(a.nama_bagan || "").localeCompare(String(b.nama_bagan || "")));
      }
    } catch (err) {
      console.warn("Gagal memuat daftar bagan:", err);
    }
  }

  async function showBagan(baganId: number | null) {
    if (!baganId) {
      viewBaganId = null;
      viewBagan = null;
      baganMatches = [];
      return;
    }
    if (baganId !== viewBaganId) {
      baganMatches = [];
      editMatchId = null;
    }
    viewBaganId = baganId;
    isLoading = true;
    try {
      const [b, list] = await Promise.all([getJson(`/api/bagan/${baganId}`), getJson(`/api/detail-bagan/${baganId}`)]);
      if (viewBaganId !== baganId) return;
      viewBagan = b;
      loadStatuses();
      // the event of this tatami (URL has none): the bagan running in the control panel decides
      if (!eventFromUrl && b?.event_id && baganId === livePanelBaganId && Number(b.event_id) !== eventFromMatch) {
        eventFromMatch = Number(b.event_id);
        fetchTatamiMatches(); // this event's bouts on this tatami only
      }
      baganMatches = (Array.isArray(list) ? list : []).filter((m: any) => !m.team);
    } catch (err) {
      console.warn("Gagal memuat bagan:", err);
    } finally {
      isLoading = false;
    }
  }

  function panelBaganId(): number | null {
    if (!livePanelMatchId) return null;
    const m = tatamiMatches.find((x) => x.id === livePanelMatchId) ?? baganMatches.find((x) => x.id === livePanelMatchId);
    // bouts of a bagan not assigned to this tatami: the control panel says which bagan
    return m?.bagan_id ? Number(m.bagan_id) : livePanelBaganId;
  }

  async function refreshAll() {
    const currentBagan = await fetchTatamiMatches();
    if (followTatami) {
      await showBagan(panelBaganId() ?? viewBaganId ?? currentBagan ?? tatamiBagans[0]?.id ?? null);
    } else {
      await fetchEventBagans();
      await showBagan(viewBaganId ?? eventBagans[0]?.id ?? null);
    }
  }

  function setFollow(on: boolean) {
    followTatami = on;
    try {
      localStorage.setItem(FOLLOW_KEY, on ? "1" : "0");
    } catch {}
    if (on) {
      showBagan(panelBaganId() ?? viewBaganId ?? tatamiBagans[0]?.id ?? null);
      socket?.send({ type: "request_tatami_state", tatami: tatamiNumber });
    } else {
      fetchEventBagans();
    }
  }

  function openSheet(m: any) {
    if (!m || (!m.atlet1_id && !m.atlet2_id)) return;
    editMatchId = m.id;
    const st = boutStatuses[m.id];
    if (st?.revised_at && !st.revised_seen) {
      const n = rejectNotices.find((x) => x.kind === "revise" && x.matchId === m.id);
      if (n) dismissNotice(n);
      else apiCall("ack_bout_revision", { matchId: m.id }).then(loadStatuses).catch(() => {});
    }
  }

  // ---- Realtime ----
  function handleLiveState(d: any) {
    if (!d || Number(d.tatami) !== tatamiNumber) return;
    if ([3, 5, 7].includes(Number(d.judgeCount))) kataJudges = Number(d.judgeCount);
    const mId = d.matchId ? Number(d.matchId) : null;
    const changed = mId !== livePanelMatchId;
    livePanelMatchId = mId;
    livePanelBaganId = mId && d.baganId ? Number(d.baganId) : null;
    if (followTatami && mId && changed) {
      const b = panelBaganId();
      if (b && b !== viewBaganId) showBagan(b);
      else if (!b) refreshAll(); // a bout we do not know yet
    }
  }

  // ---- Link status ----
  // WebSocket first. If it cannot connect (some tablets / Wi-Fi setups block it) the page
  // keeps working over plain HTTP: it asks the host for the live state every 3 s.
  let httpOk = $state(false);
  let wsInfo = $state(t("belum tersambung"));
  let showLinkInfo = $state(false);
  let viaHttp = $derived(linkStatus !== "live" && httpOk);
  let pollCount = 0;
  let isPollingHttp = false;

  async function pollOverHttp() {
    if (linkStatus === "live" || isPollingHttp) return;
    isPollingHttp = true;
    const controller = new AbortController();
    const timeout = setTimeout(() => controller.abort(), 5000);
    try {
      const res = await venueFetch(`/api/tatami/${tatamiNumber}/live-state`, {
        cache: "no-store",
        signal: controller.signal,
      });
      if (!res.ok) throw new Error(t("HTTP {status}", { status: res.status }));
      const json = await res.json();
      httpOk = true;
      if (json?.data) handleLiveState(json.data);
      // no referee_updated pushes without the socket: reload what is open now and then
      if (++pollCount % 3 === 0) {
        loadStatuses();
        loadUnseenRevisions();
        if (editMatchId) loadBoutPanel();
        if (teamOpen) loadTeam();
      }
    } catch {
      httpOk = false;
    } finally {
      clearTimeout(timeout);
      isPollingHttp = false;
    }
  }

  onMount(() => {
    refreshAll();
    loadUnseenRevisions();
    socket = connectTatamiSocket(
      "tatami-manager",
      tatamiNumber,
      (msg) => {
        linkStatus = "live";
        if (msg?.type === "tatami_live_state") handleLiveState(msg.payload || msg.data);
        else if (msg?.type === "bracket_updated") refreshAll();
        else if (msg?.type === "referee_updated") {
          refreshReferees();
          loadStatuses();
        } else if (msg?.type === "bout_status") {
          onBoutStatus(msg);
          if (editMatchId) loadBusy();
        }
      },
      (sock) => {
        linkStatus = "live";
        wsInfo = "tersambung";
        refreshAll();
        refreshReferees();
        loadUnseenRevisions();
        sock.send({ type: "request_tatami_state", tatami: tatamiNumber });
      },
      (ev) => {
        linkStatus = typeof navigator !== "undefined" && navigator.onLine === false ? "offline" : "connecting";
        wsInfo = ev ? t("terputus (kode {code}{reason})", { code: ev.code, reason: ev.reason ? `, ${ev.reason}` : "" }) : t("tidak ada balasan, menyambung ulang");
      },
      { staleMs: 15000, onStale: (sock) => sock.send({ type: "request_tatami_state", tatami: tatamiNumber }) }
    );
    const poll = setInterval(pollOverHttp, 3000);
    const mq = window.matchMedia("(orientation: landscape) and (min-width: 700px)");
    const onMq = () => (wideSheet = mq.matches);
    onMq();
    mq.addEventListener("change", onMq);
    return () => {
      socket?.close();
      clearInterval(poll);
      mq.removeEventListener("change", onMq);
    };
  });

  const roundLabel = (m: DetailBaganItem) => roundName(m, viewBagan, baganMatches);
</script>

<svelte:head>
  <title>{t("Tatami manager • Tatami {number}", { number: tatamiNumber })}</title>
  <meta name="viewport" content="width=device-width, initial-scale=1.0, maximum-scale=1.0, user-scalable=no" />
</svelte:head>

<svelte:window
  onkeydown={(e) => {
    if (e.key !== "Escape") return;
    if (pendingConfirm) pendingConfirm = null;
    else if (pickFor) pickFor = null;
    else if (teamOpen) teamOpen = false;
    else if (editMatchId) editMatchId = null;
    else if (showLinkInfo) showLinkInfo = false;
  }}
/>

<div class="fixed inset-0 bg-[#0c0e12] text-zinc-100 flex flex-col select-none font-sans overflow-hidden touch-manipulation">
  <!-- Header -->
  <VenueHeader role={t("Tatami manager")} tatami={tatamiNumber}
    status={linkStatus === "live" ? "live" : viaHttp ? "backup" : linkStatus}
    onRefresh={refreshAll} refreshing={isLoading}>
    <button type="button" onclick={openTeam} class="h-11 px-4 shrink-0 rounded-xl bg-white hover:bg-zinc-200 text-black font-black text-sm active:scale-95 transition">{t("Tim wasit")}</button>
  </VenueHeader>

  <!-- Which bracket: follow the tatami, or any bagan of the event -->
  <div class="bg-[#111317] border-b border-white/[0.06] px-4 py-2 flex flex-wrap items-center gap-x-3 gap-y-2 shrink-0">
    <button type="button" role="switch" aria-checked={followTatami} onclick={() => setFollow(!followTatami)} class="h-11 flex items-center gap-2 text-sm font-bold shrink-0">
      <span class="relative w-9 h-5 rounded-full transition {followTatami ? 'bg-zinc-200' : 'bg-white/[0.12]'}">
        <span class="absolute top-0.5 w-4 h-4 rounded-full transition-all {followTatami ? 'left-[18px] bg-black' : 'left-0.5 bg-white'}"></span>
      </span>
      <span class={followTatami ? "text-white" : "text-zinc-400"}>{t("Ikuti panel skor")}</span>
    </button>

    {#if followTatami}
      <div class="basis-full sm:basis-0 sm:flex-1 min-w-0 flex items-center gap-1.5 overflow-x-auto scrollbar-thin">
        {#each tatamiBagans as b (b.id)}
          <button
            type="button"
            onclick={() => showBagan(b.id)}
            class="shrink-0 px-3 h-11 rounded-lg text-[13px] leading-4 font-semibold transition border {viewBaganId === b.id ? 'bg-white/[0.1] text-white border-white/40' : 'bg-white/[0.03] text-zinc-400 border-white/10 hover:text-white'}"
          >
            {b.nama_bagan}
            {#if b.id === panelBaganId()}<span class="ml-1 inline-block w-1.5 h-1.5 rounded-full bg-emerald-400 align-middle"></span>{/if}
          </button>
        {:else}
          <span class="text-[13px] leading-4 text-zinc-400">{t("Belum ada bagan di tatami ini")}</span>
        {/each}
      </div>
    {:else}
      <select
        value={viewBaganId}
        onchange={(e) => showBagan(Number((e.target as HTMLSelectElement).value) || null)}
        class="flex-1 min-w-0 bg-[#181a20] text-[13px] leading-4 font-semibold text-white px-2.5 h-11 rounded-xl border border-white/10 focus:outline-none focus:border-white"
      >
        <option value={null}>{eventBagans.length ? t("Pilih bagan…") : t("Membuka bagan…")}</option>
        {#each eventBagans as b (b.id)}
          <option value={b.id}>{b.nama_bagan}</option>
        {/each}
      </select>
    {/if}
  </div>

  <!-- Chief referee rejected / revised a bout of this tatami: stays until dismissed / seen -->
  {#if rejectNotices.length}
    <div class="shrink-0 px-3 pt-2 flex flex-col gap-1.5">
      {#each rejectNotices as n (n.id)}
        <div
          class="flex items-center gap-2 rounded-xl border px-3 py-2 text-[13px] leading-4 font-semibold shadow-lg {n.kind === 'revise'
            ? 'border-violet-400/60 bg-violet-950/70 text-violet-50'
            : 'border-red-500/50 bg-red-950/60 text-red-100'}"
          role="status"
        >
          <span class="text-base leading-none"><svg class="w-4 h-4 shrink-0 inline-block align-[-3px]" fill="none" stroke="currentColor" viewBox="0 0 24 24" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2.2" d="M12 9v4m0 4h.01M10.3 3.9L1.8 18a2 2 0 001.7 3h17a2 2 0 001.7-3L13.7 3.9a2 2 0 00-3.4 0z" /></svg></span>
          <span class="flex-1 min-w-0">{n.text}</span>
          {#if n.baganId || baganMatches.some((m) => m.id === n.matchId)}
            <button type="button" onclick={() => openNotice(n)} class="h-11 px-3 rounded-lg bg-white text-black font-bold shrink-0">
              {n.kind === "revise" ? t("Lihat") : t("Buka")}
            </button>
          {/if}
          <button
            type="button"
            aria-label={t("Tutup")}
            onclick={() => dismissNotice(n)}
            class="h-11 w-11 rounded-lg hover:bg-white/10 shrink-0 {n.kind === 'revise' ? 'text-violet-200' : 'text-red-200'}"
          >
            <svg class="w-5 h-5 mx-auto" fill="none" stroke="currentColor" viewBox="0 0 24 24" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2.2" d="M6 18L18 6M6 6l12 12" /></svg>
          </button>
        </div>
      {/each}
    </div>
  {/if}

  <!-- The bracket: tap a bout to see / assign its officials -->
  <VenueBracket
    bagan={viewBagan}
    matches={baganMatches}
    liveId={livePanelMatchId}
    emptyText={isLoading ? t("Membuka bagan…") : followTatami ? t("Belum ada bagan di tatami ini") : t("Pilih bagan")}
    clickHint={t("Atur wasit dan juri")}
    badge={statusBadge}
    onOpen={openSheet}
  />


  <!-- Officials of the tapped bout (template: the list of referees comes from the Wasit-Juri channel) -->
  {#if editMatch}
    <div
      class="fixed inset-0 z-40 flex justify-center bg-black/60 backdrop-blur-xs {wideSheet ? 'items-center p-3' : 'items-end sm:items-center sm:p-3'}"
      role="presentation"
      onclick={() => (editMatchId = null)}
    >
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <div
        class="w-full bg-[#181a20] border border-white/10 shadow-2xl flex flex-col {wideSheet ? 'max-w-[1400px] rounded-2xl max-h-[96vh]' : 'sm:max-w-3xl rounded-t-2xl sm:rounded-2xl max-h-[94vh]'}"
        role="dialog"
        aria-modal="true"
        tabindex="-1"
        onclick={(e) => e.stopPropagation()}
      >
        <div class="px-4 py-3 border-b border-white/10 flex items-center justify-between gap-2">
          <div class="min-w-0">
            <div class="text-sm font-black text-white uppercase truncate">{t("Partai {no} · {round}", { no: editMatch.urutan || 1, round: roundLabel(editMatch) })}</div>
            {#if editMatch.id === livePanelMatchId}<div class="text-[13px] leading-4 font-semibold text-emerald-300">{t("Sedang dibuka di panel skor")}</div>{/if}
          </div>
          <button onclick={() => (editMatchId = null)} aria-label={t("Tutup")} class="w-11 h-11 shrink-0 flex items-center justify-center rounded-lg hover:bg-white/10 text-zinc-400 hover:text-white transition">
            <svg class="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12" /></svg>
          </button>
        </div>

        <div class="p-3 flex flex-col gap-3 overflow-y-auto min-h-0">
          <div class="flex flex-col gap-2 px-3 py-2.5 rounded-xl bg-[#121722] border border-white/[0.12]">
            <div class="text-sm font-black text-white uppercase">{boutPanel?.category ?? viewBagan?.nama_bagan ?? ""}</div>
            <BoutCorners ao={{ name: editMatch.atlet2_nama, club: editMatch.atlet2_kontingen }} aka={{ name: editMatch.atlet1_nama, club: editMatch.atlet1_kontingen }} />
          </div>

          <!-- Panel bar: count, source, judges, actions -->
          <div class="flex items-center justify-between flex-wrap gap-2">
            <div class="flex items-center flex-wrap gap-2">
              <span class="text-[13px] leading-4 font-black text-white">{t("Wasit dan juri")}</span>
              <span class="px-2 py-0.5 rounded-full text-[13px] leading-4 font-bold border {filledCount === seats.length
                ? 'bg-emerald-500/15 text-emerald-300 border-emerald-500/30'
                : 'bg-white/[0.06] text-zinc-300 border-white/10'}">{t("{n} dari {total} terisi", { n: filledCount, total: seats.length })}</span>
              {#if boutPanel}
                {#if boutPanel.status === "draft" && boutPanel.reject_note}
                  <span class="px-2 py-0.5 rounded text-[13px] leading-4 font-bold border bg-red-600/30 text-red-200 border-red-500/60">
                    {t("Ditolak")}
                  </span>
                {:else if boutPanel.status === "approved" && boutPanel.revised_at}
                  <span class="px-2 py-0.5 rounded text-[13px] leading-4 font-bold border bg-violet-500/25 text-violet-100 border-violet-400/60">
                    {t("Diubah chief referee")}
                  </span>
                {:else}
                  <span class="px-2 py-0.5 rounded text-[13px] leading-4 font-bold border {BOUT_STATUS_CLASS[boutPanel.status]}">
                    {BOUT_STATUS_LABEL[boutPanel.status]}
                  </span>
                {/if}
              {/if}
            </div>
            <div class="flex items-center flex-wrap gap-2">
              <!-- number of judges: this bout, and the tatami's default for the next ones -->
              <div class="flex items-center gap-1.5 pr-1">
                <span class="text-[13px] leading-4 font-bold text-zinc-400">{t("Juri")}</span>
                {#each boutIsKata ? KATA_JUDGE_OPTIONS : KUMITE_JUDGE_OPTIONS as n (n)}
                  <button
                    type="button"
                    disabled={boutSaving || !boutPanel}
                    onclick={() => setJudges(n)}
                    class="h-11 min-w-10 px-2.5 rounded-lg text-sm font-black border transition {judgeCount === n
                      ? 'bg-white text-black border-white'
                      : 'bg-white/[0.04] text-zinc-300 border-white/10 hover:text-white hover:border-white/30'}"
                  >
                    {n}
                  </button>
                {/each}
              </div>
              <button
                type="button"
                disabled={boutSaving || !boutPanel?.prev_match_id}
                onclick={copyPreviousBout}
                class="h-11 px-3.5 bg-sky-700 hover:bg-sky-600 text-white border border-sky-400/60 font-bold text-[13px] leading-4 rounded-xl disabled:opacity-40"
                title={boutPanel?.prev_label ?? t("Belum ada partai sebelumnya")}
              >
                {t("Pakai wasit partai sebelumnya{label}", { label: boutPanel?.prev_label ? ` (${boutPanel.prev_label.replace("#", "")})` : "" })}
              </button>
              <button
                type="button"
                disabled={boutSaving || !boutPanel || filledCount === 0}
                onclick={clearBout}
                class="h-11 px-3.5 bg-red-500/10 text-red-300 border border-red-500/30 font-semibold text-[13px] leading-4 rounded-xl disabled:opacity-40"
              >
                {t("Kosongkan")}
              </button>
            </div>
          </div>

          {#if boutPanel?.status === "approved" && boutPanel.revised_at}
            <div class="rounded-xl px-3 py-2 text-[13px] leading-4 font-semibold bg-violet-500/15 border border-violet-400/50 text-violet-100">
              {t("Diubah chief referee ({time}){note}. Susunannya sudah disetujui.", { time: boutPanel.revised_at.split(" ")[1]?.slice(0, 5) ?? "", note: boutPanel.revised_note ? `: ${boutPanel.revised_note}` : "" })}
            </div>
          {/if}
          {#if boutPanel?.status === "draft" && boutPanel.reject_note}
            <div class="rounded-xl px-3 py-2 text-[13px] leading-4 font-semibold bg-red-500/10 border border-red-500/40 text-red-200">
              {t("Ditolak chief referee: {note}. Perbaiki, lalu tetapkan lagi.", { note: boutPanel.reject_note })}
            </div>
          {/if}
          {#if boutNotice}
            <div class="rounded-xl px-3 py-2 text-[13px] leading-4 font-semibold {boutNotice.warn ? 'bg-red-500/10 border border-red-500/30 text-red-200' : 'bg-emerald-500/10 border border-emerald-500/25 text-emerald-200'}">
              {boutNotice.text}
            </div>
          {/if}
          {#if boutError}
            <div class="text-[13px] leading-4 text-red-300">{boutError}</div>
          {/if}

          <!-- Seats, left to right: badge, photo, name, perguruan • kota (as in Ambrilindo Local) -->
          {#if !boutPanel && !boutError}
            <div class="text-[13px] leading-4 text-zinc-400 py-6 text-center">{t("Membuka…")}</div>
          {:else if effective}
            <div class="grid gap-2.5" style="grid-template-columns: repeat(auto-fit, minmax(128px, 1fr));">
              {#each seats as seat (seat.key)}
                {@const h = effective.seats[seat.key]}
                <RefereeSeatCard
                  {seat}
                  holder={h}
                  conflict={h ? conflictReason(h, boutPanel) : null}
                  busy={h ? boutBusy(h.wasit_id) : null}
                  disabled={boutSaving}
                  onOpen={() => openSeat(seat)}
                  onRelease={() => setBoutSeat(seat.key, null)}
                />
              {/each}
            </div>
            {#if !effective.fromBout && boutPanel && boutPanel.team.length === 0}
              <p class="text-[13px] leading-4 text-zinc-400 px-1">{t("Tim wasit Tatami {number} belum diisi.", { number: tatamiNumber })}</p>
            {/if}
          {/if}
        </div>

        <div class="px-4 py-3 border-t border-white/10 flex items-center justify-end gap-2">
          <button onclick={() => (editMatchId = null)} class="h-11 px-4 bg-white/[0.04] text-zinc-200 border border-white/[0.1] font-semibold text-[13px] leading-4 rounded-xl">{t("Tutup")}</button>
          {#if boutPanel}
            {@const st = boutPanel.status}
            <button
              type="button"
              disabled={st !== "draft" || boutSaving || filledCount === 0}
              onclick={submitBout}
              class="h-11 px-5 font-black text-[13px] leading-4 rounded-xl shadow-md transition {st === 'draft'
                ? 'bg-white text-black hover:bg-zinc-200 disabled:opacity-40'
                : `border ${BOUT_STATUS_CLASS[st]}`}"
            >
              {st === "draft" ? t("Tetapkan") : BOUT_STATUS_LABEL[st]}
            </button>
          {/if}
        </div>
      </div>
    </div>
  {/if}

  <!-- Team of a tatami (any tatami) -->
  {#if teamOpen}
    <div class="fixed inset-0 z-50 flex items-end sm:items-center justify-center bg-black/60 backdrop-blur-xs" role="presentation" onclick={() => (teamOpen = false)}>
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <div
        class="w-full sm:max-w-2xl bg-[#181a20] border border-white/10 rounded-t-2xl sm:rounded-2xl shadow-2xl flex flex-col max-h-[92vh]"
        role="dialog"
        aria-modal="true"
        tabindex="-1"
        onclick={(e) => e.stopPropagation()}
      >
        <div class="px-4 py-3 border-b border-white/10 flex items-center gap-2">
          <div class="text-lg font-black text-white flex-1">{t("Tim wasit")}</div>
          <button onclick={() => (teamOpen = false)} aria-label={t("Tutup")} class="w-11 h-11 shrink-0 flex items-center justify-center rounded-lg hover:bg-white/10 text-zinc-400 hover:text-white transition">
            <svg class="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12" /></svg>
          </button>
        </div>
        <div class="px-4 py-2 border-b border-white/[0.06] flex gap-1.5 overflow-x-auto scrollbar-thin">
          {#each tatamiList as it (it.id)}
            <button
              type="button"
              onclick={() => (teamTatamiNumber = it.tatami_number)}
              class="shrink-0 px-3 h-11 rounded-lg text-[13px] leading-4 font-semibold transition border {(teamTatamiNumber ?? tatamiNumber) === it.tatami_number
                ? 'bg-white/[0.1] text-white border-white/40'
                : 'bg-white/[0.03] text-zinc-400 border-white/10 hover:text-white'}"
            >
              {t("Tatami {number}", { number: it.tatami_number })}
            </button>
          {/each}
        </div>
        {#if teamError}
          <div class="mx-3 mt-2 rounded-xl px-3 py-2 text-[13px] leading-4 font-semibold bg-red-500/10 border border-red-500/40 text-red-200">
            {teamError}
          </div>
        {/if}
        <div class="p-3 grid grid-cols-1 sm:grid-cols-2 gap-2 overflow-y-auto">
          {#each TEAM_SEATS as seat (seat.key)}
            {@const a = teamOverview?.assignments.find((x) => x.posisi === seat.key)}
            <button
              type="button"
              onclick={() => (pickFor = { kind: "team", seat: seat.key, label: seat.label })}
              class="text-left flex items-center gap-3 rounded-xl border px-3 py-2 min-h-14 bg-[#101216] border-white/10 hover:border-white/30 transition"
            >
              <RefereeAvatar foto={a?.foto} nama={a?.nama_wasit ?? seat.short} size={40} />
              <div class="min-w-0 flex-1">
                <div class="text-[13px] leading-4 font-bold text-zinc-400">{seat.label}</div>
                {#if a}
                  <div class="text-sm font-black text-white truncate">{a.nama_wasit}</div>
                  <div class="text-[13px] leading-4 text-zinc-400 truncate">{a.nama_perguruan || t("PB / umum")}{a.kab_kota ? ` • ${a.kab_kota}` : ""}</div>
                {:else}
                  <div class="text-sm font-semibold text-zinc-400">{t("Kosong")}</div>
                {/if}
              </div>
            </button>
          {/each}
        </div>
      </div>
    </div>
  {/if}

  {#if pickFor}
    {@const isBout = pickFor.kind === "bout"}
    {@const currentId = isBout
      ? (effective?.seats[pickFor.seat]?.wasit_id ?? null)
      : (teamOverview?.assignments.find((x) => x.posisi === pickFor?.seat)?.wasit_id ?? null)}
    <RefereePicker
      title={isBout ? t("Partai {no} · {label}", { no: editMatch?.urutan || "", label: pickFor.label }) : t("Tatami {number} · {label}", { number: teamTatamiNumber ?? tatamiNumber, label: pickFor.label })}
      {wasits}
      tatamiId={isBout ? (boutPanel?.tatami_id ?? null) : teamTatamiId}
      panel={isBout ? boutPanel : null}
      takenIds={new Set(
        isBout
          ? takenForSeat(effective?.seats ?? {}, pickFor.seat)
          : (teamOverview?.assignments ?? []).filter((x) => x.wasit_id !== currentId).map((x) => x.wasit_id)
      )}
      {currentId}
      busyOf={isBout ? boutBusy : null}
      onPick={(w) => {
        const seat = pickFor!.seat;
        const kind = pickFor!.kind;
        pickFor = null;
        if (kind === "bout") setBoutSeat(seat, { wasit_id: w.id, nama_wasit: w.nama_wasit, perguruan_id: w.perguruan_id, nama_perguruan: w.nama_perguruan, kab_kota: w.kab_kota, lisensi: w.lisensi, foto: w.foto ?? null });
        else setTeamSeat(seat, w);
      }}
      onClear={() => {
        const seat = pickFor!.seat;
        const kind = pickFor!.kind;
        pickFor = null;
        if (kind === "bout") setBoutSeat(seat, null);
        else setTeamSeat(seat, null);
      }}
      onClose={() => (pickFor = null)}
    />
  {/if}

  {#if pendingConfirm}
    <div
      class="fixed inset-0 z-[70] flex items-center justify-center p-4 bg-black/75 backdrop-blur-xs"
      role="presentation"
      onclick={() => (pendingConfirm = null)}
    >
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <div
        class="w-full max-w-sm bg-[#181a20] border border-white/10 rounded-2xl p-5 shadow-2xl space-y-4"
        role="dialog"
        aria-modal="true"
        tabindex="-1"
        onclick={(e) => e.stopPropagation()}
      >
        <div>
          <h3 class="text-sm font-black text-white">{pendingConfirm.title}</h3>
          <p class="text-[13px] text-zinc-300 mt-1.5 leading-relaxed">{pendingConfirm.message}</p>
        </div>
        <div class="grid grid-cols-2 gap-2">
          <button
            type="button"
            onclick={() => (pendingConfirm = null)}
            class="h-11 rounded-xl bg-white/[0.06] hover:bg-white/10 border border-white/10 text-zinc-200 font-bold text-[13px] leading-4 transition"
          >
            {t("Batal")}
          </button>
          <button
            type="button"
            onclick={() => {
              const fn = pendingConfirm?.onConfirm;
              pendingConfirm = null;
              if (fn) void fn();
            }}
            class="h-11 rounded-xl font-black text-[13px] leading-4 transition {pendingConfirm.tone === 'amber'
              ? 'bg-amber-400 hover:bg-amber-300 text-black'
              : 'bg-white hover:bg-zinc-200 text-black'}"
          >
            {pendingConfirm.confirmLabel}
          </button>
        </div>
      </div>
    </div>
  {/if}
</div>
