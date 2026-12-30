<script lang="ts">
  import { inIndonesian, language, locale, t } from "$lib/i18n.svelte";
  import { reason } from "$lib/eventData.svelte";
  import { hostWords } from "$lib/host_words";
  import { onMount, onDestroy, untrack, tick } from "svelte";
  import AskHost from "$lib/components/AskHost.svelte";
  import { ask, tell, isAsking, dropQuestions } from "$lib/ask.svelte";
  import PortalExitButton from "$lib/components/PortalExitButton.svelte";
  import { emit, listen } from "@tauri-apps/api/event";
  import { invoke, isHostUi, isClientMode, getHostBaseUrl, withHostParam } from "$lib/api_client";
  import { deriveBracketMeta, elimRoundsOf, getRoundTitle } from "$lib/bracket_layout";
  import { evaluateKataJudges } from "$lib/kataScoring";
  import type { DetailBaganItem, BaganItem, SaveMatchInput, TeamMatchInfo, TeamCandidateAthlete, AssignBoutAthletesInput, BoutApprovalState, StickLogEntry, StickLogInput } from "$lib/types";
  import { KATA_ENTRIES, type KataItem } from "$lib/kata_data";
  import ServerStatusBadge from "$lib/components/ServerStatusBadge.svelte";
  import ScoreboardDisplay from "$lib/components/ScoreboardDisplay.svelte";
  import { boardSides, loadBoardView, saveBoardView, type BoardSide, type BoardView } from "$lib/boardLayout";
  import JudgeStickMonitor from "$lib/components/JudgeStickMonitor.svelte";
  import ControlPanelHistoryDropdown from "$lib/components/ControlPanelHistoryDropdown.svelte";
  import LoadNextMatchModal, { type ProjectedWinnerAthlete } from "$lib/components/LoadNextMatchModal.svelte";
  import { StickTracker, LEVEL_LABEL, LEVEL_SHORT, classifyStickEvent, rowsFromStickLogs, type ClassifiedStickEvent, type StickState, type StickHistoryRow } from "$lib/judgeSticks";
  import { MEDICAL_TIMER_PRESETS, WAITING_TIMER_PRESETS, formatMinutesSeconds } from "$lib/waitingTimer";
  import { decideKumite, hanteiWinnerOf, HANTEI_JUDGES, HANTEI_SPLITS, type KumiteDecision } from "$lib/kumiteRules";
  import {
    appendAdminScoreEntry,
    clearAdminScoreHistory,
    createAdminScoreEntry,
    loadAdminScoreHistory,
    saveAdminScoreHistory,
    type AdminLogSide,
    type AdminScoreLogEntry,
  } from "$lib/scoringHistory";
  import { evaluateTeamOutcome, type TeamResultBannerPayload } from "$lib/teamKumite";
  import { playWarningSound, playFinishSound, unlockAudio } from "$lib/sounds";
  import { startTicker, type Ticker } from "$lib/ticker";
  import { broadcastLiveMatch, initLiveSync, connectTatamiSocket, type TatamiSocket } from "$lib/liveSync";
  import { saveLiveDraft, loadLiveDraft, clearLiveDraft, draftHasProgress } from "$lib/liveDraft";
  import { applyTechnique, parseTechniques, type Techniques } from "$lib/techniques";
  import { license, loadLicense, disciplineOf, canOpenDiscipline, lockedMessage, type LicenseModule } from "$lib/license.svelte";

  interface Props {
    match: DetailBaganItem;
    baganInfo?: BaganItem | null;
    baganName?: string;
    eventName?: string;
    tatamiNumber?: number;
    hostUrl?: string;
    logoMap?: Record<string, string>;
    teamMatchInfo?: TeamMatchInfo | null;
    allMatchesInBagan?: DetailBaganItem[];
    onBack?: () => void;
    onSave: (input: SaveMatchInput, opts?: { keepOpen?: boolean }) => Promise<void> | void;
    onLoadMatch?: (targetMatchId: number, targetBaganId: number) => Promise<void> | void;
    onRefreshTeam?: () => Promise<void> | void;
    onSwitchBout?: (boutId: number) => Promise<void> | void;
    onAddBout?: () => Promise<void> | void;
    onDeleteBout?: (boutId: number) => Promise<void> | void;
    onAssignBoutAthletes?: (input: AssignBoutAthletesInput) => Promise<void> | void;
    onFinishTeamMatch?: (winnerOverride?: string, allowUnplayed?: boolean) => Promise<void> | void;
    /** "Reset control panel": clears every bout of the team match and undoes a decided result */
    onResetTeamMatch?: () => Promise<void> | void;
  }

  let {
    match,
    baganInfo = null,
    baganName = "",
    eventName = "",
    tatamiNumber = 1,
    hostUrl = "",
    logoMap = {},
    teamMatchInfo = null,
    allMatchesInBagan = [],
    onBack = () => {},
    onSave,
    onLoadMatch = undefined,
    onRefreshTeam = () => {},
    onSwitchBout = () => {},
    onAddBout = () => {},
    onDeleteBout = () => {},
    onAssignBoutAthletes = () => {},
    onFinishTeamMatch = () => {},
    onResetTeamMatch = () => {},
  }: Props = $props();

  // Automatic Discipline Detection (No manual switching required, with manual override for festival)
  let isFestival = $derived(
    match.id === 0 ||
    match.kode === "000" ||
    baganInfo?.kode === "000" ||
    String(baganInfo?.kode || "").toUpperCase().startsWith("F") ||
    (baganName || baganInfo?.nama_bagan || "").toUpperCase().includes("FESTIVAL")
  );
  let manualDiscipline = $state<"kumite" | "kata" | null>(null);

  // License: this panel needs the Kata or Kumite module (the host's license for operator laptops).
  let requiredModule = $derived<LicenseModule | null>(
    manualDiscipline ??
      (isFestival ? null : disciplineOf(baganInfo?.tipe_tanding, baganName || baganInfo?.nama_bagan))
  );
  let licenseBlocked = $derived(!!license.status && !canOpenDiscipline(requiredModule));
  onMount(() => {
    void loadLicense();
  });

  // Match Alarm Threshold Options (30s, 15s, 0s)
  let alarm30sEnabled = $state<boolean>(false);
  let alarm15sEnabled = $state<boolean>(true); // Default ON for karate Atoshibaraku
  let alarm0sEnabled = $state<boolean>(true);  // Default ON for match finish buzzer
  let alarmTriggered30s = $state<boolean>(false);
  let alarmTriggered15s = $state<boolean>(false);
  let alarmTriggered0s = $state<boolean>(false);

  function resetAlarmTriggerFlags() {
    if (timerMs > 30000) {
      alarmTriggered30s = false;
      alarmTriggered15s = false;
      alarmTriggered0s = false;
    } else if (timerMs > 15000) {
      alarmTriggered15s = false;
      alarmTriggered0s = false;
    } else if (timerMs > 0) {
      alarmTriggered0s = false;
    }
  }

  function playWarningChime(seconds: number = 15) {
    try {
      playWarningSound();
    } catch {}
  }

  function playEndBuzzerSound() {
    try {
      playFinishSound();
    } catch {}
  }

  function triggerManualBuzzer() {
    playEndBuzzerSound();
    const payload = {
      type: "manual_buzzer",
      tatami: activeTatami,
      timestamp: Date.now(),
    };
    if (liveBroadcastChannel) {
      liveBroadcastChannel.postMessage(payload);
    }
    emit("tatami_manual_buzzer", payload).catch(() => {});
    if (claimStatus === "owned") {
      tatamiSocket?.send({ ...payload, origin: isHostUi() ? "host" : undefined });
    }
  }
  let activeTatami = $state<number>(1);

  $effect(() => {
    activeTatami = tatamiNumber;
  });

  // Scoreboard placement (atas-bawah / kiri-kanan, swapped or not), remembered per
  // tatami on this device. It only changes how the board is drawn, never the scoring.
  let boardView = $derived<BoardView>(loadBoardView(activeTatami));
  function setBoardView(next: Partial<BoardView>) {
    boardView = { ...boardView, ...next };
    saveBoardView(activeTatami, boardView);
    broadcastLiveState();
  }

  // ==================== TATAMI OWNERSHIP (KLAIM TATAMI) ====================
  // Only one control panel may drive a tatami. This window claims its tatami on the
  // host, renews the claim every few seconds, and goes inert (no broadcasts, no
  // saving) while another operator holds it.
  interface ClaimResult {
    granted: boolean;
    tatami: number;
    owner_id: string | null;
    owner_label: string | null;
    claimed_at_ms: number | null;
  }

  const CLAIM_HEARTBEAT_MS = 3000;
  // While this window holds its tatami it re-sends its live state now and then, so a
  // tablet, VR screen or stick monitor that got a stale state (host restart, a dropped
  // message, a wrong "closed" from elsewhere) recovers by itself within a few seconds.
  // Receivers ignore an identical state, so this changes nothing on their screens.
  const LIVE_RESEND_MS = 5000;
  const claimOwnerId =
    typeof crypto !== "undefined" && "randomUUID" in crypto
      ? crypto.randomUUID()
      : `cp-${Date.now()}-${Math.random().toString(36).slice(2)}`;
  const claimOwnerLabel = $derived(isHostUi()
    ? t("Laptop utama")
    : typeof window !== "undefined" && (window as any).__TAURI_INTERNALS__
      ? t("Laptop operator tambahan")
      : t("HP atau tablet"));

  let claimStatus = $state<"pending" | "owned" | "blocked">("pending");
  let claimHolderLabel = $state<string>("");
  let claimHolderSince = $state<number | null>(null);
  let isTakingOver = $state<boolean>(false);
  let confirmTakeover = $state<boolean>(false);
  let tatamiSocket: TatamiSocket | null = null;

  function handleTatamiDisplaced(payload: any) {
    if (!payload) return;
    const it = Number(payload.tatami);
    const prevOwner = String(payload.previousOwnerId || "");
    if (it === activeTatami && prevOwner && prevOwner === claimOwnerId) {
      claimStatus = "blocked";
      claimHolderLabel = payload.newOwnerLabel || t("operator lain");
      claimHolderSince = Date.now();
      confirmTakeover = false;
      if (isTimerRunning) pauseTimer();
    }
  }

  async function requestClaim(tatami: number, force = false) {
    try {
      const res = await invoke<ClaimResult>("claim_tatami", {
        tatami,
        ownerId: claimOwnerId,
        ownerLabel: claimOwnerLabel,
        force,
      });
      if (tatami !== activeTatami) return; // switched tatami while waiting
      if (res.granted) {
        const wasOwned = claimStatus === "owned";
        claimStatus = "owned";
        confirmTakeover = false;
        if (!wasOwned) {
          broadcastLiveState();
          recordRunningMatch();
        }
      } else {
        // Mark as blocked first so pausing the timer does not broadcast.
        claimStatus = "blocked";
        confirmTakeover = false;
        claimHolderLabel = res.owner_label || t("operator lain");
        claimHolderSince = res.claimed_at_ms ?? null;
        if (isTimerRunning) pauseTimer();
      }
    } catch (err) {
      // Host briefly unreachable, or an older host without claim support: never
      // lock an operator out of a match because of it. Keep the current state, and
      // let a first claim that cannot be checked proceed.
      if (claimStatus === "pending" && tatami === activeTatami) {
        console.warn("Klaim tatami tidak dapat diperiksa, lanjut tanpa klaim:", err);
        claimStatus = "owned";
        broadcastLiveState();
        recordRunningMatch();
      }
    }
  }

  /**
   * The host's database records which match runs on which tatami (marshalling, jury and LO
   * tablets read it). The host's own window does this when it opens; a control panel on
   * another device (browser, operator laptop) has to tell the host.
   */
  let recordedRunning = "";
  $effect(() => {
    // another match or bout opened in this window while it holds the tatami
    void match?.id;
    if (claimStatus === "owned") recordRunningMatch();
  });
  function recordRunningMatch() {
    if (!match?.id || match.id <= 0) return;
    const key = `${activeTatami}:${match.id}`;
    if (recordedRunning === key) return;
    recordedRunning = key;
    invoke("notify_match_running", { matchId: match.id, tatami: activeTatami }).catch((e) => {
      recordedRunning = "";
      console.warn("Gagal mencatat partai berjalan di host:", e);
    });
  }

  // ==================== CHIEF REFEREE APPROVAL ====================
  // Events that need it: opening a bout asks the chief referee (once the Tatami Manager
  // has submitted its officials). Until approved the panel shows a waiting screen; the
  // scoreboard still shows the bout. Checked every 2 s, so it continues by itself.
  let approval = $state<BoutApprovalState | null>(null);
  let approvalMatchId = $derived(teamMatchInfo?.is_team_match ? teamMatchInfo.parent_match_id : match?.id);
  let approvalLocked = $derived(!!approval && approval.required && approval.status !== "approved" && !match?.selesai && !isFestival);

  async function checkApproval() {
    const id = approvalMatchId;
    if (!id || id <= 0 || isFestival || claimStatus !== "owned") return;
    try {
      const res = await invoke<BoutApprovalState>("request_bout_approval", { matchId: id, tatamiNumber: activeTatami });
      if (id === approvalMatchId) approval = res;
    } catch (e) {
      // an older host without approvals: never lock the operator out
      console.warn("Status persetujuan tidak dapat diperiksa:", e);
    }
  }
  $effect(() => {
    void approvalMatchId;
    untrack(() => {
      approval = null;
      checkApproval();
    });
  });
  $effect(() => {
    if (claimStatus === "owned") untrack(() => checkApproval());
  });
  $effect(() => {
    if (!approvalLocked) return;
    if (untrack(() => isTimerRunning)) pauseTimer();
    const t = setInterval(checkApproval, 2000);
    return () => clearInterval(t);
  });

  async function takeOverTatami() {
    if (isTakingOver) return;
    isTakingOver = true;
    try {
      await requestClaim(activeTatami, true);
    } finally {
      isTakingOver = false;
    }
  }

  function formatClaimTime(ms: number | null): string {
    if (!ms) return "";
    return new Date(ms).toLocaleTimeString(locale(), { hour: "2-digit", minute: "2-digit" });
  }

  // Claim the current tatami, keep the claim alive, and listen to that tatami's
  // devices. Re-runs when the festival tatami selector changes.
  //
  // Opening a match (or picking a tatami) is an explicit choice, so this window
  // takes the tatami over: whoever opened a match last controls it. This also covers
  // the previous control panel window, which the app closes without giving it a
  // chance to release its claim. The heartbeat never forces, so a window that was
  // taken over stops instead of fighting back.
  $effect(() => {
    const tatami = activeTatami;
    untrack(() => {
      claimStatus = "pending";
      requestClaim(tatami, true);
    });
    const heartbeat = setInterval(() => requestClaim(tatami), CLAIM_HEARTBEAT_MS);
    const liveResend = setInterval(() => {
      if (claimStatus === "owned" && tatami === activeTatami) broadcastLiveState();
    }, LIVE_RESEND_MS);
    const socket = connectTatamiSocket("admin-control", tatami, handleSocketMessage, (sock) => {
      if (claimStatus === "owned") {
        broadcastLiveState();
        // The host may have restarted (or been offline): record the running match again.
        recordedRunning = "";
        recordRunningMatch();
      }
    });
    tatamiSocket = socket;
    let released = false;
    const releaseOnce = () => {
      if (released) return;
      released = true;
      clearRunningOnLeave();
      fireCommandOnUnload("release_tatami", { tatami, ownerId: claimOwnerId });
    };
    window.addEventListener("beforeunload", releaseOnce);
    return () => {
      clearInterval(heartbeat);
      clearInterval(liveResend);
      window.removeEventListener("beforeunload", releaseOnce);
      socket.close();
      if (tatamiSocket === socket) tatamiSocket = null;
      releaseOnce();
    };
  });

  let isKata = $derived.by(() => {
    if (manualDiscipline === "kata") return true;
    if (manualDiscipline === "kumite") return false;

    // 1. Check tipe_tanding (Ambrilindo standard: '1' is Kata, '2' is Kumite)
    const tt = String(baganInfo?.tipe_tanding || "").trim().toLowerCase();
    if (tt === "1" || tt === "kata") return true;
    if (tt === "2" || tt === "kumite") return false;

    // 2. Check bagan name or category name text
    const name = (baganName || baganInfo?.nama_bagan || "").toLowerCase();
    if (name.includes("kata")) return true;
    if (name.includes("kumite")) return false;

    // 3. Check match round/kata entries if present
    if (match.kata1 || match.kata2) return true;

    return false;
  });

  // Common Match State
  let matchWinner = $state<string>("");
  let winReason = $state<string>("");
  let panelNotice = $state<string>("");
  let panelNoticeTimer: ReturnType<typeof setTimeout> | null = null;
  function showPanelNotice(msg: string) {
    panelNotice = msg;
    if (panelNoticeTimer) clearTimeout(panelNoticeTimer);
    panelNoticeTimer = setTimeout(() => {
      panelNoticeTimer = null;
      panelNotice = "";
    }, 6000);
  }
  // Banner pemenang di scoring board. Muncul saat operator memilih pemenang atau aturan
  // kumite memutuskannya (selisih 8, hansoku, waktu habis, hantei, kiken) di sesi ini,
  // tidak saat membuka ulang partai yang sudah selesai.
  let showWinnerBanner = $state<boolean>(false);
  let isMatchFinished = $state<boolean>(false);
  let isSaving = $state<boolean>(false);
  let hasVr1 = $state<boolean>(false);
  let hasVr2 = $state<boolean>(false);
  let isHantei = $state<boolean>(false);

  // Video Review (VR), as in Ambrilindo Local: the coach asks for a value
  // (1/2/3), the VR referee tablet decides. Each corner has its own request, so
  // AKA and AO can be under review at the same time.
  // hasVr1 / hasVr2 = true means that corner's VR card is used up (hangus).
  // The match record (vr1 / vr2) uses the opposite meaning, as in Ambrilindo Local
  // and the bracket: true = the athlete still holds a VR card.
  type VrSide = "aka" | "ao";
  interface VrChallengeData {
    side: VrSide;
    reason: string;
    timestamp: number;
    status: "in_progress" | "accepted" | "rejected" | "minai";
    /** value asked for while in progress; points awarded once accepted */
    points?: number;
  }
  let vrChallenges = $state<{ aka: VrChallengeData | null; ao: VrChallengeData | null }>({ aka: null, ao: null });
  // Decided requests stay up until every open request is decided, then all clear together
  let vrClearTimer: ReturnType<typeof setTimeout> | null = null;
  // First open (or just decided) request, for single-request consumers
  let activeVrChallenge = $derived(
    vrChallenges.aka?.status === "in_progress" ? vrChallenges.aka
    : vrChallenges.ao?.status === "in_progress" ? vrChallenges.ao
    : vrChallenges.aka ?? vrChallenges.ao
  );
  // Category uses Video Review (as in Ambrilindo Local: controls + board logo only then)
  let vrEnabled = $derived(!!baganInfo?.has_vr);

  const VR_POINT_NAME: Record<number, string> = { 1: "YUKO", 2: "WAZA-ARI", 3: "IPPON" };
  function vrReason(points?: number): string {
    return points && VR_POINT_NAME[points] ? t("{name} ({n} POIN)", { name: VR_POINT_NAME[points], n: points }) : "";
  }

  function setVrChallenge(side: VrSide, value: VrChallengeData | null) {
    vrChallenges = { ...vrChallenges, [side]: value };
    scheduleVrClear();
  }

  /**
   * While any corner is still under review, decided results stay on screen.
   * Once none is open, all results clear together a few seconds later.
   */
  function scheduleVrClear() {
    if (vrClearTimer) clearTimeout(vrClearTimer);
    vrClearTimer = null;
    const list = [vrChallenges.aka, vrChallenges.ao];
    if (list.some((c) => c?.status === "in_progress") || !list.some(Boolean)) return;
    vrClearTimer = setTimeout(() => {
      vrClearTimer = null;
      vrChallenges = { aka: null, ao: null };
      broadcastLiveState();
    }, 3000);
  }

  function clearVrChallenges() {
    if (vrClearTimer) clearTimeout(vrClearTimer);
    vrClearTimer = null;
    vrChallenges = { aka: null, ao: null };
  }

  /** Card status as stored on the match (true = card still held) */
  // (only shown / saved when the category uses VR, so this does not depend on baganInfo being loaded yet)
  function vrUsedFromRecord(held: boolean | null | undefined) {
    return !held;
  }

  function isVrCardUsed(side: VrSide) {
    return side === "aka" ? hasVr1 : hasVr2;
  }

  /** Open a review for a corner (from the operator, or the coach's tablet) */
  // The timer keeps running: stopping it stays the operator's call.
  // Every new request sounds the warning alarm (same sound as the 15 s warning),
  // whether the coach or the operator asked for it.
  function startVrChallenge(side: VrSide, points?: number, reason?: string) {
    if (vrChallenges[side]?.status !== "in_progress") playWarningChime();
    setVrChallenge(side, {
      side,
      reason: reason || vrReason(points),
      timestamp: Date.now(),
      status: "in_progress",
      points: points && points >= 1 && points <= 3 ? points : undefined,
    });
    broadcastLiveState();
  }

  // Operator asks for a review (same as "Request Review" in Ambrilindo Local)
  function requestVr(side: VrSide, points?: number) {
    startVrChallenge(side, points);
    recordAdminAction(side, points ? t("Minta VR ({n} poin)", { n: points }) : t("Minta VR", { ctx: "riwayat" }));
  }

  /**
   * Apply a decision to a corner's open review:
   * - "accept" (value, default the value asked for): card kept. The score is NOT
   *   added here; the operator adds it on the scoring buttons.
   * - "decline": card lost (hangus)
   * - "minai": inconclusive, card kept
   * - "cancel": withdrawn, nothing changes
   */
  function applyVrDecision(side: VrSide, decision: "accept" | "decline" | "minai" | "cancel", points?: number) {
    const current = vrChallenges[side];
    if (!current || current.status !== "in_progress") return;
    if (decision === "cancel") {
      setVrChallenge(side, null);
      recordAdminAction(side, t("VR Dibatalkan"));
      broadcastLiveState();
      return;
    }
    const awarded = decision === "accept" ? (points && points > 0 ? points : current.points || 0) : 0;
    if (decision === "decline") {
      if (side === "aka") hasVr1 = true;
      else hasVr2 = true;
    }
    setVrChallenge(side, {
      ...current,
      timestamp: Date.now(),
      status: decision === "accept" ? "accepted" : decision === "decline" ? "rejected" : "minai",
      points: decision === "accept" ? awarded || undefined : current.points,
    });
    if (decision === "accept") {
      recordAdminAction(side, awarded ? t("VR diterima ({n} poin)", { n: awarded }) : t("VR diterima"));
    } else if (decision === "decline") {
      recordAdminAction(side, t("VR ditolak (kartu hangus)"));
    } else {
      recordAdminAction(side, t("VR Minai"));
    }
    broadcastLiveState();
  }

  /** Operator decides here; the coach and VR tablets are told too */
  function resolveVr(side: VrSide, decision: "accept" | "decline" | "minai" | "cancel", points?: number) {
    const current = vrChallenges[side];
    if (!current || current.status !== "in_progress") return;
    const awarded = decision === "accept" ? (points && points > 0 ? points : current.points || 0) : undefined;
    applyVrDecision(side, decision, points);
    // Contract with the coach / VR devices: accepted | rejected | minai | cancelled
    const wire = decision === "accept" ? "accepted" : decision === "decline" ? "rejected" : decision === "minai" ? "minai" : "cancelled";
    const msg = { type: "vr_challenge_resolved", tatami: activeTatami, side, decision: wire, points: awarded, timestamp: Date.now() };
    if (liveBroadcastChannel) liveBroadcastChannel.postMessage(msg);
    fetch(`${getHostBaseUrl()}/api/vr/resolve`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ tatami: activeTatami, side, decision: wire, points: awarded }),
    }).catch(() => {});
  }

  function isStaleMatchMessage(data: any): boolean {
    const msgMatchId = Number(data?.match_id ?? data?.matchId ?? 0);
    return msgMatchId > 0 && match.id > 0 && msgMatchId !== match.id;
  }

  // A request from the coach's tablet (via the server or, on the same machine, BroadcastChannel)
  function applyRemoteVrStarted(data: any) {
    if (isStaleMatchMessage(data)) return;
    const side: VrSide = data.side === "ao" ? "ao" : "aka";
    if (!vrEnabled || isKata || isVrCardUsed(side)) return;
    const current = vrChallenges[side];
    const points = Number(data.points) || undefined;
    // Same request arriving twice (server + BroadcastChannel): only update the value
    if (current?.status === "in_progress") {
      if (points && current.points !== points) {
        setVrChallenge(side, { ...current, points, reason: vrReason(points) });
        broadcastLiveState();
      }
      return;
    }
    // New request from the coach (startVrChallenge sounds the alarm)
    startVrChallenge(side, points, data.reason);
  }

  // A decision made on another device (VR referee tablet, or the coach cancelling).
  // Our own decisions come back from the server too; once the request is no longer
  // open they are ignored, so the echo can never apply a decision twice.
  function applyRemoteVrResolved(data: any) {
    if (isStaleMatchMessage(data)) return;
    const side: VrSide = data.side === "ao" ? "ao" : "aka";
    const decision = String(data.decision || "");
    const points = Number(data.points) || undefined;
    if (decision === "cancelled") applyVrDecision(side, "cancel");
    else if (decision === "accepted") applyVrDecision(side, "accept", points);
    else if (decision === "minai") applyVrDecision(side, "minai");
    else if (decision === "rejected") applyVrDecision(side, "decline");
  }

  // Manual correction of a corner's card (e.g. restored after an operator mistake)
  function toggleVrCard(side: "aka" | "ao") {
    if (side === "aka") hasVr1 = !hasVr1;
    else hasVr2 = !hasVr2;
    const used = side === "aka" ? hasVr1 : hasVr2;
    recordAdminAction(side, used ? t("Kartu VR hangus") : t("Kartu VR dikembalikan"));
    broadcastLiveState();
  }

  // Reactive Sync when match prop changes (switching bouts in team kumite or festival pairs)
  let lastLoadedMatchId = $state<number | null>(null);
  let lastLoadedMetaKey = $state<string>("");

  function parsePenalties(raw?: string | null) {
    const base = { c1: false, c2: false, c3: false, hc: false, h: false };
    if (!raw) return base;
    try {
      const parsed = JSON.parse(raw);
      if (parsed && typeof parsed === "object") {
        return {
          c1: !!parsed.c1,
          c2: !!parsed.c2,
          c3: !!parsed.c3,
          hc: !!parsed.hc,
          h: !!parsed.h,
        };
      }
    } catch {}
    return base;
  }

  // Kata: muat skor juri yang sudah tersimpan untuk partai ini
  function parseRawJudgeArray(raw: unknown): string[] | null {
    if (typeof raw !== "string" || !raw) return null;
    try {
      const arr = JSON.parse(raw);
      if (!Array.isArray(arr)) return null;
      return arr.map((v) => (v == null ? "" : String(v)));
    } catch {
      return null;
    }
  }

  async function loadSavedJudgeScores(matchId: number) {
    try {
      const res: any = await invoke("get_match_juri_scores", { matchId });
      // Ignore if the operator already moved on, or started typing scores
      if (match.id !== matchId) return;
      if ([...akaJudgeScores, ...aoJudgeScores].some((s) => s.trim() !== "")) return;
      const rawAka = parseRawJudgeArray(res?.juri_scores1);
      const rawAo = parseRawJudgeArray(res?.juri_scores2);
      if (!rawAka && !rawAo) return;
      const savedLen = Math.max(rawAka?.length ?? 0, rawAo?.length ?? 0);
      if (KATA_JUDGE_OPTIONS.includes(savedLen) && savedLen !== kataJudgeCount) {
        kataJudgeCount = savedLen;
      }
      const targetLen = KATA_JUDGE_OPTIONS.includes(savedLen) ? savedLen : kataJudgeCount;
      if (rawAka) {
        akaJudgeScores = Array.from({ length: targetLen }, (_, i) => rawAka[i] ?? "");
        akaJudgeScores.forEach((v, i) => lastCommittedJudgeScore.set(`aka-${i}`, v));
      }
      if (rawAo) {
        aoJudgeScores = Array.from({ length: targetLen }, (_, i) => rawAo[i] ?? "");
        aoJudgeScores.forEach((v, i) => lastCommittedJudgeScore.set(`ao-${i}`, v));
      }
      manualFlags = null;
      broadcastLiveState();
    } catch (err) {
      console.warn("Gagal memuat skor juri tersimpan:", err);
    }
  }

  function syncFromMatch(m: DetailBaganItem) {
    stopTimerTicker();
    isTimerRunning = false;
    if (m.id > 0) {
      manualDiscipline = null;
    }
    showTeamResultBanner = false;
    isFinishTeamModalOpen = false;
    isResetTeamModalOpen = false;
    isRosterModalOpen = false;

    matchWinner = m.pemenang || "";
    winReason = m.win_reason || "";
    panelNotice = "";
    hideWinnerBanner();
    stopPrepCountdown(false);
    clearStickState();
    clearVrChallenges();
    lastCommittedJudgeScore.clear();
    adminHistory = m.id > 0 ? loadAdminScoreHistory(m.id) : [];
    if (!isKata) loadSavedStickHistory(m.id, activeTatami);
    isMatchFinished = m.selesai || false;
    hasVr1 = vrUsedFromRecord(m.vr1);
    hasVr2 = vrUsedFromRecord(m.vr2);
    isHantei = m.hantei || false;

    akaScore = parseInt(m.score1 || "0", 10) || 0;
    aoScore = parseInt(m.score2 || "0", 10) || 0;
    akaTechniques = parseTechniques(m.techniques1);
    aoTechniques = parseTechniques(m.techniques2);

    kataAkaName = m.kata1 || "";
    kataAoName = m.kata2 || "";
    kataFromLo = { aka: false, ao: false };

    // Reset judges scores and overlays for new match, then restore any saved ones
    akaJudgeScores = emptyJudges();
    aoJudgeScores = emptyJudges();
    showKataScoreOnBoard = false;
    if (isKata && m.id) loadSavedJudgeScores(m.id);

    akaPenalties = parsePenalties(m.penalties1);
    aoPenalties = parsePenalties(m.penalties2);
    akaSenshu = m.senshu === "1";
    aoSenshu = m.senshu === "2";

    if (m.score1 || m.score2 || m.pemenang || m.selesai) {
      boardAkaScore = parseInt(m.score1 || "0", 10) || 0;
      boardAoScore = parseInt(m.score2 || "0", 10) || 0;
      isScorePublished = true;
      manualFlags = isKata ? { aka: boardAkaScore, ao: boardAoScore } : null;
    } else {
      boardAkaScore = 0;
      boardAoScore = 0;
      isScorePublished = false;
      manualFlags = null;
    }

    selectedPresetSeconds = readStoredPreset(isKata);
    timerMs = selectedPresetSeconds * 1000;
    resetAlarmTriggerFlags();

    restoreDraft(m);
    adoptAutoWinner();
  }

  /** A running score kept on this computer (panel closed by accident, app crash): pick it up
   *  where it stopped, timer paused. A bout already finished in the DB drops its draft. */
  function restoreDraft(m: DetailBaganItem) {
    restoredDraftAt = null;
    if (m.selesai) {
      clearLiveDraft(m.id);
    } else {
      const d = loadLiveDraft(m.id);
      const initialVr = { vr1: vrUsedFromRecord(m.vr1), vr2: vrUsedFromRecord(m.vr2) };
      if (d && draftHasProgress(d, selectedPresetSeconds * 1000, initialVr)) {
        isTimerRunning = false;
        akaScore = d.akaScore;
        aoScore = d.aoScore;
        akaTechniques = [...(d.akaTechniques ?? [])];
        aoTechniques = [...(d.aoTechniques ?? [])];
        akaSenshu = d.akaSenshu;
        aoSenshu = d.aoSenshu;
        akaPenalties = { ...akaPenalties, ...d.akaPenalties };
        aoPenalties = { ...aoPenalties, ...d.aoPenalties };
        hasVr1 = d.hasVr1;
        hasVr2 = d.hasVr2;
        isHantei = d.isHantei;
        matchWinner = d.matchWinner || "";
        winReason = d.winReason || "";
        timerMs = d.timerMs;
        if (d.kataAkaName) kataAkaName = d.kataAkaName;
        if (d.kataAoName) kataAoName = d.kataAoName;
        const draftLen = Math.max(d.akaJudgeScores?.length ?? 0, d.aoJudgeScores?.length ?? 0);
        const draftHasJudges = [...(d.akaJudgeScores || []), ...(d.aoJudgeScores || [])].some((s) => (s || "").trim() !== "");
        if (draftHasJudges && KATA_JUDGE_OPTIONS.includes(draftLen) && draftLen !== kataJudgeCount) {
          kataJudgeCount = draftLen;
        }
        const targetLen = KATA_JUDGE_OPTIONS.includes(draftLen) && draftHasJudges ? draftLen : kataJudgeCount;
        if (d.akaJudgeScores?.length) akaJudgeScores = Array.from({ length: targetLen }, (_, i) => d.akaJudgeScores[i] ?? "");
        if (d.aoJudgeScores?.length) aoJudgeScores = Array.from({ length: targetLen }, (_, i) => d.aoJudgeScores[i] ?? "");
        boardAkaScore = d.boardAkaScore;
        boardAoScore = d.boardAoScore;
        isScorePublished = d.isScorePublished;
        manualFlags = d.manualFlags;
        restoredDraftAt = d.savedAt;
      }
    }
  }

  /** When the running score was picked up from this computer's draft (shown to the operator). */
  let restoredDraftAt = $state<number | null>(null);
  // The notice goes away by itself after a few seconds (it can also be closed)
  $effect(() => {
    if (!restoredDraftAt) return;
    const t = setTimeout(() => (restoredDraftAt = null), 8000);
    return () => clearTimeout(t);
  });

  $effect(() => {
    const metaKey = [
      match.id,
      match.atlet1_nama || "",
      match.atlet2_nama || "",
      match.kata1 || "",
      match.kata2 || "",
      match.atlet1_kontingen || "",
      match.atlet2_kontingen || "",
      baganInfo?.has_vr ? "1" : "0",
      match.vr1 ? "1" : "0",
      match.vr2 ? "1" : "0",
      teamMatchInfo?.team_aka_score ?? "",
      teamMatchInfo?.team_ao_score ?? "",
      teamMatchInfo?.team_aka_points ?? "",
      teamMatchInfo?.team_ao_points ?? "",
      teamMatchInfo?.bouts.length ?? "",
    ].join("_");
    if (match.id !== lastLoadedMatchId) {
      lastLoadedMatchId = match.id;
      lastLoadedMetaKey = metaKey;
      // Every match starts with both corners on the board
      if (boardView.solo) boardView = { ...boardView, solo: null };
      syncFromMatch(match);
      broadcastLiveState();
    } else if (metaKey !== lastLoadedMetaKey) {
      lastLoadedMetaKey = metaKey;
      if (match.kata1 && !kataAkaName) kataAkaName = match.kata1;
      if (match.kata2 && !kataAoName) kataAoName = match.kata2;
      broadcastLiveState();
    }
  });

  // Team Kumite Modal States
  // Atur atlet partai (kumite beregu): pick from the athletes registered for this
  // team category and kontingen (team members first), as in Ambrilindo Local.
  // Can target ANY bout (P1..PN) and works even before referees / Chief Referee approval.
  let isRosterModalOpen = $state(false);
  let rosterBoutId = $state<number | null>(null);
  let rosterAkaId = $state<number | null>(null);
  let rosterAoId = $state<number | null>(null);
  let isSavingRoster = $state(false);
  let rosterTargetBout = $derived(
    teamMatchInfo?.bouts.find((b) => b.bout_id === (rosterBoutId ?? match.id)) ?? null
  );
  let rosterNextBout = $derived.by(() => {
    const bouts = teamMatchInfo?.bouts ?? [];
    const idx = bouts.findIndex((b) => b.bout_id === (rosterBoutId ?? match.id));
    return idx >= 0 && idx + 1 < bouts.length ? bouts[idx + 1] : null;
  });

  function openRosterModal(targetBoutId?: number) {
    const resolvedId = targetBoutId ?? match.id;
    const target = teamMatchInfo?.bouts.find((b) => b.bout_id === resolvedId) ?? null;
    rosterBoutId = target ? target.bout_id : resolvedId;
    rosterAkaId = target ? target.atlet1_id : match.atlet1_id;
    rosterAoId = target ? target.atlet2_id : match.atlet2_id;
    isRosterModalOpen = true;
  }

  function selectRosterBout(boutId: number) {
    const target = teamMatchInfo?.bouts.find((b) => b.bout_id === boutId);
    if (!target) return;
    rosterBoutId = target.bout_id;
    rosterAkaId = target.atlet1_id;
    rosterAoId = target.atlet2_id;
  }

  /** Bouts (other than the one being edited) where an athlete already fought for that corner */
  function rosterPlayedIn(side: "aka" | "ao", atletId: number): number[] {
    if (!teamMatchInfo) return [];
    const editingId = rosterBoutId ?? match.id;
    return teamMatchInfo.bouts
      .filter((b) => b.bout_id !== editingId && (side === "aka" ? b.atlet1_id : b.atlet2_id) === atletId)
      .map((b) => b.round);
  }

  async function handleSaveRoster(advanceNext = false) {
    if (isSavingRoster) return;
    isSavingRoster = true;
    try {
      const savedBoutId = rosterBoutId ?? match.id;
      const bouts = teamMatchInfo?.bouts ?? [];
      const curIdx = bouts.findIndex((b) => b.bout_id === savedBoutId);
      const nextBout = advanceNext && curIdx >= 0 && curIdx + 1 < bouts.length ? bouts[curIdx + 1] : null;
      await onAssignBoutAthletes({
        bout_id: savedBoutId,
        aka_atlet_id: rosterAkaId,
        ao_atlet_id: rosterAoId,
        aka_custom_name: null,
        ao_custom_name: null,
      });
      if (nextBout) {
        selectRosterBout(nextBout.bout_id);
      } else {
        isRosterModalOpen = false;
      }
    } finally {
      isSavingRoster = false;
    }
  }

  // Dedicated Kumite Beregu winner / draw banner (auto-shown when bouts are exhausted or 0 bouts)
  let showTeamResultBanner = $state<boolean>(false);
  let teamOutcome = $derived(teamMatchInfo?.is_team_match ? evaluateTeamOutcome(teamMatchInfo) : null);
  let teamResultBannerPayload = $derived.by<TeamResultBannerPayload | null>(() => {
    if (!showTeamResultBanner || !teamMatchInfo?.is_team_match || !teamOutcome) return null;
    return {
      winner: teamOutcome.winner,
      reason: teamOutcome.reason,
      akaName: teamMatchInfo.team_aka_name,
      aoName: teamMatchInfo.team_ao_name,
      akaUtusan: teamMatchInfo.team_aka_utusan,
      aoUtusan: teamMatchInfo.team_ao_utusan,
      akaLogo: teamMatchInfo.team_aka_logo ? (logoMap[teamMatchInfo.team_aka_logo] || teamMatchInfo.team_aka_logo) : null,
      aoLogo: teamMatchInfo.team_ao_logo ? (logoMap[teamMatchInfo.team_ao_logo] || teamMatchInfo.team_ao_logo) : null,
      akaWins: teamOutcome.akaWins,
      aoWins: teamOutcome.aoWins,
      draws: teamOutcome.draws,
      akaPoints: teamOutcome.akaSmallScore,
      aoPoints: teamOutcome.aoSmallScore,
      finishedBouts: teamOutcome.finishedBouts,
      totalBouts: teamOutcome.totalBouts,
    };
  });

  function toggleTeamResultBanner(force?: boolean) {
    if (!teamMatchInfo?.is_team_match) return;
    const next = force ?? !showTeamResultBanner;
    showTeamResultBanner = next;
    if (next) {
      if (isTimerRunning) pauseTimer();
      showWinnerBanner = false;
    }
    broadcastLiveState();
  }

  // Auto-show SERI banner if an unlocked Kumite Beregu opens with 0 bouts at all; dismiss if bouts are added back
  let lastTeamParentId: number | null = null;
  $effect(() => {
    const isTeam = !!teamMatchInfo?.is_team_match;
    const parentId = teamMatchInfo?.parent_match_id ?? null;
    const total = teamOutcome?.totalBouts ?? 0;
    const exhausted = teamOutcome?.isExhausted ?? false;
    const locked = approvalLocked;
    untrack(() => {
      if (!isTeam) {
        if (showTeamResultBanner) {
          showTeamResultBanner = false;
          broadcastLiveState();
        }
        lastTeamParentId = null;
        return;
      }
      if (parentId !== lastTeamParentId) {
        lastTeamParentId = parentId;
        if (!locked && total === 0) {
          showTeamResultBanner = true;
          showWinnerBanner = false;
          broadcastLiveState();
        }
      } else if (!locked && total === 0 && !showTeamResultBanner) {
        // Unlocked right into a 0-bout team match -> show SERI banner
        showTeamResultBanner = true;
        showWinnerBanner = false;
        broadcastLiveState();
      } else if (!exhausted && showTeamResultBanner) {
        // Extra bout added: dismiss team result banner automatically
        showTeamResultBanner = false;
        broadcastLiveState();
      }
    });
  });

  async function handleSwitchBoutAction(boutId: number) {
    if (showTeamResultBanner) {
      showTeamResultBanner = false;
    }
    await onSwitchBout(boutId);
  }

  async function handleAddBoutAction() {
    showTeamResultBanner = false;
    await onAddBout();
    broadcastLiveState();
  }

  async function handleDeleteBoutAction(boutId: number) {
    await onDeleteBout(boutId);
    await tick();
    // If deleting this bout left all remaining bouts finished (or 0 bouts) on an active match, show team banner
    if (!approvalLocked && teamMatchInfo?.is_team_match && teamOutcome?.isExhausted) {
      showWinnerBanner = false;
      showTeamResultBanner = true;
    }
    broadcastLiveState();
  }

  let isFinishTeamModalOpen = $state(false);
  let selectedTeamWinner = $state<"1" | "2" | "">("");
  // Bouts not played yet that could still turn the result: finishing needs the operator to
  // confirm they will not be fought (kiken / disqualification).
  let allowUnplayed = $state(false);
  let finishTeamError = $state("");
  let isFinishingTeam = $state(false);
  let unplayedBouts = $derived(teamMatchInfo ? teamMatchInfo.bouts.filter((b) => !b.selesai).map((b) => b.round) : []);
  let teamUndecided = $derived(
    !!teamMatchInfo &&
      unplayedBouts.length > 0 &&
      Math.abs(teamMatchInfo.team_aka_score - teamMatchInfo.team_ao_score) <= unplayedBouts.length
  );

  // "Reset control panel" (team match): confirmed in a warning modal
  let isResetTeamModalOpen = $state(false);
  let isResettingTeam = $state(false);
  let resetTeamError = $state("");
  async function handleConfirmResetTeam() {
    isResettingTeam = true;
    resetTeamError = "";
    try {
      await onResetTeamMatch();
      resetAllMatchData();
      isResetTeamModalOpen = false;
    } catch (err: any) {
      resetTeamError = reason(err);
    } finally {
      isResettingTeam = false;
    }
  }

  function openFinishTeamModal() {
    if (!teamMatchInfo) return;
    if (teamMatchInfo.team_aka_score > teamMatchInfo.team_ao_score) {
      selectedTeamWinner = "1";
    } else if (teamMatchInfo.team_ao_score > teamMatchInfo.team_aka_score) {
      selectedTeamWinner = "2";
    } else if (teamMatchInfo.team_aka_points > teamMatchInfo.team_ao_points) {
      selectedTeamWinner = "1";
    } else if (teamMatchInfo.team_ao_points > teamMatchInfo.team_aka_points) {
      selectedTeamWinner = "2";
    } else {
      selectedTeamWinner = "";
    }
    allowUnplayed = false;
    finishTeamError = "";
    isFinishTeamModalOpen = true;
  }

  async function handleConfirmFinishTeam() {
    if (!selectedTeamWinner) {
      finishTeamError = t("Pilih dulu tim pemenangnya, AKA atau AO.");
      return;
    }
    if (teamUndecided && !allowUnplayed) {
      finishTeamError = t("Hasil belum pasti: mainkan sisa partai, atau centang bahwa sisa partai tidak dimainkan.");
      return;
    }
    isFinishingTeam = true;
    finishTeamError = "";
    try {
      await onFinishTeamMatch(selectedTeamWinner, teamUndecided && allowUnplayed);
      isFinishTeamModalOpen = false;
    } catch (err: any) {
      finishTeamError = reason(err);
    } finally {
      isFinishingTeam = false;
    }
  }

  // Kumite Score State
  let akaScore = $state<number>(0);
  let aoScore = $state<number>(0);
  // Yuko / Waza-ari / Ippon behind each score, saved with the bout for the round-robin statistics
  let akaTechniques = $state<Techniques>([]);
  let aoTechniques = $state<Techniques>([]);
  let akaSenshu = $state<boolean>(false);
  let aoSenshu = $state<boolean>(false);
  let akaPenalties = $state({ c1: false, c2: false, c3: false, hc: false, h: false });
  let aoPenalties = $state({ c1: false, c2: false, c3: false, hc: false, h: false });

  // Kata judges: 3, 5 or 7 per tatami, chosen in ⚙ and remembered on this device
  // (the next match keeps it). The scoreboard pop up and jury tablets follow it.
  const KATA_JUDGE_OPTIONS = [3, 5, 7];
  const JUDGE_COUNT_KEY = "ambrilindo.kataJudgeCount";
  function loadJudgeCount(): number {
    try {
      const v = Number(localStorage.getItem(JUDGE_COUNT_KEY));
      return KATA_JUDGE_OPTIONS.includes(v) ? v : 5;
    } catch {
      return 5;
    }
  }
  let kataJudgeCount = $state<number>(loadJudgeCount());
  let judgeIdx = $derived(Array.from({ length: kataJudgeCount }, (_, i) => i));
  function emptyJudges(fill = ""): string[] {
    return Array.from({ length: kataJudgeCount }, () => fill);
  }
  function fitJudges(arr: string[]): string[] {
    return Array.from({ length: kataJudgeCount }, (_, i) => arr[i] ?? "");
  }
  function setKataJudgeCount(n: number) {
    if (!KATA_JUDGE_OPTIONS.includes(n) || n === kataJudgeCount) return;
    kataJudgeCount = n;
    try {
      localStorage.setItem(JUDGE_COUNT_KEY, String(n));
    } catch {}
    akaJudgeScores = fitJudges(akaJudgeScores);
    aoJudgeScores = fitJudges(aoJudgeScores);
    if (activeJudgePicker !== null && activeJudgePicker >= n) activeJudgePicker = null;
    // Flags can never exceed the number of judges
    if (manualFlags) {
      const aka = Math.min(manualFlags.aka, n);
      manualFlags = { aka, ao: n - aka };
    }
    broadcastLiveState();
  }

  // Kata Judges Comparative Scoring State
  let kataAkaName = $state<string>("");
  let kataAoName = $state<string>("");
  // Kata filled in by the LO Kata tablet (badge "LO"); flash bumps to highlight a new one
  let kataFromLo = $state<{ aka: boolean; ao: boolean }>({ aka: false, ao: false });
  let kataLoFlash = $state<{ aka: number; ao: number }>({ aka: 0, ao: 0 });
  let akaJudgeScores = $state<string[]>(emptyJudges());
  let aoJudgeScores = $state<string[]>(emptyJudges());
  let showKataScoreOnBoard = $state<boolean>(false);

  // Kata Bendera (flags) — Ambrilindo Local standard.
  // Each corner's flags are the judges who gave it the higher score, counted per corner:
  // a tied or not-yet-entered judge gives no flag to either side (so AO is NOT simply
  // "judges − AKA"). The operator can override with the flag selector (chief referee
  // flags without scores); any judge score entered afterwards returns to counting.
  // A saved result without judge scores is restored as an override with its own totals.
  let manualFlags = $state<{ aka: number; ao: number } | null>(null);
  let hasJudgeInput = $derived(
    akaJudgeScores.some((s) => s?.trim() !== "") || aoJudgeScores.some((s) => s?.trim() !== "")
  );

  let effectiveAkaPoints = $derived.by(() => (manualFlags ? manualFlags.aka : judgeComparisons.akaPoints));
  let effectiveAoPoints = $derived.by(() => (manualFlags ? manualFlags.ao : judgeComparisons.aoPoints));

  // Shown in the flag column ("-" = nothing entered yet)
  let akaBendera = $derived.by(() => (manualFlags || hasJudgeInput ? String(effectiveAkaPoints) : "-"));
  let aoBendera = $derived.by(() => (manualFlags || hasJudgeInput ? String(effectiveAoPoints) : "-"));

  function handleAkaBenderaChange(val: string) {
    if (val === "-") {
      // Picking flags put them on the board at once, so "-" takes them off again: the board
      // reads 0 for both. Judge scores already entered wait for "Tampilkan Skor".
      manualFlags = null;
      boardAkaScore = 0;
      boardAoScore = 0;
      isScorePublished = false;
      recordAdminAction("neutral", t("Reset bendera manual"));
      broadcastLiveState();
      return;
    }
    const aka = Math.max(0, Math.min(kataJudgeCount, parseInt(val, 10) || 0));
    manualFlags = { aka, ao: kataJudgeCount - aka };
    recordAdminAction("neutral", t("Bendera manual ({aka}-{ao})", { aka, ao: kataJudgeCount - aka }));
    // Automatically output score to arena scoreboard when using manual bendera!
    publishScoresToBoard();
  }

  // Last live payload, drawn by the same ScoreboardDisplay template the TV uses
  let previewState = $state.raw<any>(null);

  // Board Published Score State (Do NOT output scores to scoreboard while inputting!)
  let boardAkaScore = $state<number>(0);
  let boardAoScore = $state<number>(0);
  let isScorePublished = $state<boolean>(false);
  let publishFeedbackActive = $state<boolean>(false);
  let publishFeedbackTimer: ReturnType<typeof setTimeout> | null = null;

  // Button 1: Tampilkan Skor di Board (Versi tanpa pop up)
  function publishScoresToBoard() {
    boardAkaScore = effectiveAkaPoints;
    boardAoScore = effectiveAoPoints;
    isScorePublished = true;
    publishFeedbackActive = true;
    broadcastLiveState();
    if (publishFeedbackTimer) clearTimeout(publishFeedbackTimer);
    publishFeedbackTimer = setTimeout(() => {
      publishFeedbackTimer = null;
      publishFeedbackActive = false;
    }, 1500);
  }

  // Button 1 sebagai toggle: tampilkan / sembunyikan skor besar kata di board
  // (saat disembunyikan, board menampilkan 0). Menampilkan selalu mengirim nilai terbaru.
  // (Input bendera manual & kiken tetap langsung menampilkan skor lewat publishScoresToBoard.)
  function toggleBoardScore() {
    if (isScorePublished) {
      isScorePublished = false;
      recordAdminAction("neutral", t("Sembunyikan skor"));
      broadcastLiveState();
    } else {
      publishScoresToBoard();
      recordAdminAction("neutral", t("Tampilkan skor"));
    }
  }

  // Button 2: Pop Up Skor Juri. Membuka pop up juga memaksa skor besar tampil
  // (scoreboard baru memunculkannya setelah 5 skor juri selesai muncul).
  // Menutup pop up tidak menyembunyikan skor besar; itu lewat tombol 1.
  function toggleKataScorePopup() {
    showKataScoreOnBoard = !showKataScoreOnBoard;
    if (showKataScoreOnBoard) {
      boardAkaScore = effectiveAkaPoints;
      boardAoScore = effectiveAoPoints;
      isScorePublished = true;
    }
    recordAdminAction("neutral", showKataScoreOnBoard ? t("Buka jendela skor juri") : t("Tutup jendela skor juri"));
    broadcastLiveState();
  }

  // Quick Score Picker Popover State (Clean, AKA atas, AO bawah, Horizontal scroll)
  let activeJudgePicker = $state<number | null>(null);
  // Alarm / bel popover under the timer (kata and kumite)
  let showTimerSettings = $state<boolean>(false);

  // ==================== RIWAYAT INPUT SCORING ADMIN ====================
  // Collapsible dual-history dropdown (Input Admin + Mouse Stick) in cockpit header.
  let adminHistory = $state<AdminScoreLogEntry[]>([]);
  let showHistoryDropdown = $state<boolean>(false);
  let historyTab = $state<"admin" | "stick">("admin");
  const lastCommittedJudgeScore = new Map<string, string>();

  function currentScoreSnapshot(): string {
    if (isKata) return `AKA ${effectiveAkaPoints} - ${effectiveAoPoints} AO`;
    return `AKA ${akaScore} - ${aoScore} AO`;
  }

  function recordAdminAction(side: AdminLogSide, action: string) {
    const entry = createAdminScoreEntry({
      matchClock: timerFormatted.mmss,
      side,
      action,
      snapshot: currentScoreSnapshot(),
    });
    adminHistory = appendAdminScoreEntry(adminHistory, entry);
    if (match.id > 0) saveAdminScoreHistory(match.id, adminHistory);
  }

  function handleClearAdminHistory() {
    adminHistory = [];
    if (match.id > 0) clearAdminScoreHistory(match.id);
  }

  // ==================== TIMER POP UP: PERSIAPAN KATA / MEDIS / WAKTU TUNGGU ====================
  // Board countdown pop up:
  //   - "kata": kata preparation (35 s, colored by corner)
  //   - "medis": kumite medical / injury time (1, 2, 3 min, colored by corner)
  //   - "waiting": neutral waiting timer (1, 1.5, 2, 2.5, 3 min, monochrome)
  type PrepKind = "kata" | "medis" | "waiting";
  const KATA_PREP_MS = 35000;
  let prepCountdown = $state<{
    id: number;
    side: "aka" | "ao" | "neutral";
    kind: PrepKind;
    durationMs: number;
    startedAt: number;
  } | null>(null);
  let prepRemainingMs = $state<number>(0);
  let prepTicker: ReturnType<typeof setInterval> | null = null;

  function prepRemaining(): number {
    if (!prepCountdown) return 0;
    return Math.max(0, prepCountdown.durationMs - (performance.now() - prepCountdown.startedAt));
  }

  function startPrepTicker() {
    if (prepTicker) clearInterval(prepTicker);
    prepTicker = setInterval(() => {
      prepRemainingMs = prepRemaining();
      if (prepRemainingMs <= 0 && prepTicker) {
        clearInterval(prepTicker);
        prepTicker = null;
      }
    }, 100);
  }

  function startCountdown(kind: PrepKind, side: "aka" | "ao" | "neutral", durationMs: number) {
    prepCountdown = { id: Date.now(), side, kind, durationMs, startedAt: performance.now() };
    prepRemainingMs = durationMs;
    startPrepTicker();
    broadcastLiveState();
  }

  function startKataPrep(side: "aka" | "ao") {
    startCountdown("kata", side, KATA_PREP_MS);
  }

  /** Medical and waiting presets: pressing the running one stops it, another one restarts */
  function togglePresetCountdown(kind: "medis" | "waiting", side: "aka" | "ao" | "neutral", durationMs: number) {
    const p = prepCountdown;
    if (p?.kind === kind && p.side === side && p.durationMs === durationMs) stopPrepCountdown();
    else startCountdown(kind, side, durationMs);
  }

  function stopPrepCountdown(broadcast = true) {
    if (prepTicker) clearInterval(prepTicker);
    prepTicker = null;
    prepCountdown = null;
    prepRemainingMs = 0;
    if (broadcast) broadcastLiveState();
  }
  const KATA_SCORE_LIST = [
    "0.0",
    ...Array.from({ length: 51 }, (_, i) => (5.0 + i * 0.1).toFixed(1))
  ];

  // Kata Discord-style Selection Modal State
  let isKataModalOpen = $state<boolean>(false);
  let kataModalTarget = $state<"aka" | "ao">("aka");
  let kataSearchQuery = $state<string>("");
  let kataModalSelectedIndex = $state<number>(0);
  let searchInputEl = $state<HTMLInputElement | null>(null);
  let kataSearchFocusTimer: ReturnType<typeof setTimeout> | null = null;

  let filteredKataList = $derived.by(() => {
    const q = kataSearchQuery.trim().toLowerCase();
    if (!q) return KATA_ENTRIES;
    return KATA_ENTRIES.filter(
      (k) =>
        k.code.includes(q) ||
        k.name.toLowerCase().includes(q) ||
        k.label.toLowerCase().includes(q)
    );
  });

  function openKataModal(target: "aka" | "ao") {
    kataModalTarget = target;
    kataSearchQuery = "";
    kataModalSelectedIndex = 0;
    isKataModalOpen = true;
    if (kataSearchFocusTimer) clearTimeout(kataSearchFocusTimer);
    kataSearchFocusTimer = setTimeout(() => {
      kataSearchFocusTimer = null;
      searchInputEl?.focus();
    }, 50);
  }

  function selectKataItem(item: KataItem) {
    if (kataModalTarget === "aka") {
      kataAkaName = item.label;
    } else {
      kataAoName = item.label;
    }
    kataFromLo = { ...kataFromLo, [kataModalTarget]: false };
    isKataModalOpen = false;
    broadcastLiveState();
  }

  function handleKataModalKeydown(e: KeyboardEvent) {
    if (!isKataModalOpen || isAsking()) return;
    if (e.key === "Escape") {
      isKataModalOpen = false;
      return;
    }
    if (e.key === "ArrowDown") {
      e.preventDefault();
      if (filteredKataList.length > 0) {
        kataModalSelectedIndex = (kataModalSelectedIndex + 1) % filteredKataList.length;
      }
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      if (filteredKataList.length > 0) {
        kataModalSelectedIndex =
          (kataModalSelectedIndex - 1 + filteredKataList.length) % filteredKataList.length;
      }
    } else if (e.key === "Enter") {
      e.preventDefault();
      if (filteredKataList[kataModalSelectedIndex]) {
        selectKataItem(filteredKataList[kataModalSelectedIndex]);
      }
    }
  }

  // ==================== MATCH TIMER STATE & PRESETS (MILLISECONDS) ====================
  const TIMER_PRESETS = [30, 60, 90, 120, 150, 180, 300];

  // Preset waktu terakhir diingat per disiplin (kata / kumite), jadi partai
  // berikutnya langsung memakai waktu yang sama tanpa diatur ulang.
  function presetStorageKey(kata: boolean) {
    return `ambrilindo.timerPreset.${kata ? "kata" : "kumite"}`;
  }
  function readStoredPreset(kata: boolean): number {
    try {
      const v = Number(localStorage.getItem(presetStorageKey(kata)));
      if (Number.isFinite(v) && v > 0) return v;
    } catch {}
    return 120;
  }
  function storePreset(kata: boolean, seconds: number) {
    try {
      localStorage.setItem(presetStorageKey(kata), String(seconds));
    } catch {}
  }

  const initialPresetSeconds = readStoredPreset(untrack(() => isKata));
  let selectedPresetSeconds = $state<number>(initialPresetSeconds);
  let timerMs = $state<number>(initialPresetSeconds * 1000);
  let isTimerRunning = $state<boolean>(false);
  // Match clock tick: a worker-driven ticker, so the clock, the board updates and the end
  // buzzer keep going while this window is minimized or behind another window.
  let timerTicker: Ticker | null = null;
  function stopTimerTicker() {
    timerTicker?.stop();
    timerTicker = null;
  }
  let lastTickTimestamp: number = 0;
  let lastBroadcastTimestamp: number = 0;
  let liveBroadcastChannel: BroadcastChannel | null = null;

  let timerFormatted = $derived.by(() => {
    const safeMs = Math.max(0, Math.floor(timerMs));
    const totalSec = Math.floor(safeMs / 1000);
    const m = Math.floor(totalSec / 60);
    const s = totalSec % 60;
    const hundredths = Math.floor((safeMs % 1000) / 10);
    const mStr = m < 10 ? `0${m}` : `${m}`;
    const sStr = s < 10 ? `0${s}` : `${s}`;
    const msStr = hundredths < 10 ? `0${hundredths}` : `${hundredths}`;
    return {
      mStr,
      sStr,
      msStr,
      mmss: `${mStr}:${sStr}`,
      full: `${mStr}:${sStr}.${msStr}`,
    };
  });

  // Consistent digital timer format (m:ss e.g. 0:30, 1:00, 1:30, 2:00, 3:00, 5:00)
  function formatPresetLabel(preset: number): string {
    const m = Math.floor(preset / 60);
    const s = preset % 60;
    return `${m}:${s < 10 ? "0" + s : s}`;
  }

  function runTimerLoop() {
    if (!isTimerRunning) return;
    const now = performance.now();
    const delta = now - lastTickTimestamp;
    lastTickTimestamp = now;

    const prevMs = timerMs;
    timerMs = Math.max(0, timerMs - delta);

    // Alarm thresholds checking with auto-rearm if time increases
    if (alarm30sEnabled && prevMs > 30000 && timerMs <= 30000 && !alarmTriggered30s) {
      playWarningChime(30);
      alarmTriggered30s = true;
    } else if (timerMs > 30000) {
      alarmTriggered30s = false;
    }

    if (alarm15sEnabled && prevMs > 15000 && timerMs <= 15000 && !alarmTriggered15s) {
      playWarningChime(15);
      alarmTriggered15s = true;
    } else if (timerMs > 15000) {
      alarmTriggered15s = false;
    }

    if (alarm0sEnabled && prevMs > 0 && timerMs <= 0 && !alarmTriggered0s) {
      playEndBuzzerSound();
      alarmTriggered0s = true;
    } else if (timerMs > 0) {
      alarmTriggered0s = false;
    }

    // Periodic live sync pulse (every 150ms) to sync scoreboard without flooding IPC
    if (now - lastBroadcastTimestamp > 150) {
      lastBroadcastTimestamp = now;
      broadcastLiveState();
    }

    if (timerMs <= 0) {
      timerMs = 0;
      isTimerRunning = false;
      stopTimerTicker();
      applyAutoWinner();
      broadcastLiveState();
    }
  }

  function selectTimerPreset(seconds: number) {
    selectedPresetSeconds = seconds;
    storePreset(isKata, seconds);
    timerMs = seconds * 1000;
    resetAlarmTriggerFlags();
    if (isTimerRunning) {
      stopTimerTicker();
      isTimerRunning = false;
    }
    applyAutoWinner();
    broadcastLiveState();
  }

  function pauseTimer() {
    if (isTimerRunning) {
      stopTimerTicker();
      isTimerRunning = false;
      broadcastLiveState();
    }
  }

  let lastToggleTimestamp = 0;

  function toggleTimer() {
    const now = performance.now();
    if (now - lastToggleTimestamp < 250) {
      return; // Debounce rapid accidental double-toggle / key-repeat bouncing
    }
    lastToggleTimestamp = now;

    if (isTimerRunning) {
      stopTimerTicker();
      isTimerRunning = false;
      broadcastLiveState();
    } else {
      if (timerMs <= 0) {
        // Do not auto-reset or jump to preset when timer is already at 00:00:00
        return;
      }
      // Space pressed just after a rule stopped the clock must not run it behind the banner
      if (!isKata && matchWinner && (showWinnerBanner || winnerBannerTimer)) {
        const button = matchWinner === "1" ? t("AKA menang") : matchWinner === "2" ? t("AO menang") : t("Hikiwake");
        showPanelNotice(t("Waktu tidak dijalankan karena pemenang sudah ada. Matikan dulu tombol \"{button}\" untuk melanjutkan partai.", { button }));
        return;
      }
      isTimerRunning = true;
      lastTickTimestamp = performance.now();
      lastBroadcastTimestamp = lastTickTimestamp;
      broadcastLiveState();
      stopTimerTicker();
      timerTicker = startTicker(runTimerLoop);
    }
  }

  function resetTimer() {
    if (isTimerRunning) {
      stopTimerTicker();
      isTimerRunning = false;
    }
    timerMs = selectedPresetSeconds * 1000;
    resetAlarmTriggerFlags();
    applyAutoWinner();
    broadcastLiveState();
  }

  function adjustTimer(deltaMs: number) {
    timerMs = Math.max(0, timerMs + deltaMs);
    resetAlarmTriggerFlags();
    applyAutoWinner();
    broadcastLiveState();
  }

  // ==================== RESET ALL MATCH DATA (KATA & KUMITE) ====================
  // The top Reset clears the whole bout: ask first when there is something to lose.
  async function confirmResetAllMatchData() {
    const penaltiesSet = Object.values(akaPenalties).some(Boolean) || Object.values(aoPenalties).some(Boolean);
    const hasData =
      akaScore > 0 || aoScore > 0 || akaSenshu || aoSenshu || penaltiesSet || !!matchWinner ||
      hasJudgeInput || !!manualFlags || timerMs !== selectedPresetSeconds * 1000;
    if (hasData) {
      const yes = await ask({
        title: t("Ulangi partai ini dari awal?"),
        lines: [t("Semua skor, pelanggaran, dan waktunya dikosongkan.")],
        yes: t("Ya, kosongkan"),
        no: t("Batal"),
        danger: true,
      });
      if (!yes || !holdsTatami()) return;
    }
    resetAllMatchData();
  }

  function resetAllMatchData() {
    // 1. Reset timer to current selected preset
    if (isTimerRunning) {
      stopTimerTicker();
      isTimerRunning = false;
    }
    timerMs = selectedPresetSeconds * 1000;

    // 2. Reset Kumite scores & penalties
    akaScore = 0;
    aoScore = 0;
    akaTechniques = [];
    aoTechniques = [];
    akaSenshu = false;
    aoSenshu = false;
    akaPenalties = { c1: false, c2: false, c3: false, hc: false, h: false };
    aoPenalties = { c1: false, c2: false, c3: false, hc: false, h: false };

    // 3. Reset Kata judge scores & bendera
    akaJudgeScores = emptyJudges();
    aoJudgeScores = emptyJudges();
    manualFlags = null;
    boardAkaScore = 0;
    boardAoScore = 0;
    isScorePublished = false;
    showKataScoreOnBoard = false;

    // 4. Reset match decision flags
    matchWinner = "";
    winReason = "";
    panelNotice = "";
    hideWinnerBanner();
    showTeamResultBanner = false;
    stopPrepCountdown(false);
    clearStickState({ keepHistory: true });
    clearVrChallenges();
    isMatchFinished = false;
    hasVr1 = false;
    hasVr2 = false;
    isHantei = false;
    adoptAutoWinner();
    clearLiveDraft(match.id);
    lastCommittedJudgeScore.clear();
    recordAdminAction("neutral", t("Reset partai"));

    // 5. Broadcast reset state to arena scoreboard immediately
    broadcastLiveState();
  }

  // ==================== KATA JUDGES COMPARATIVE SCORING (3 / 5 / 7) ====================
  let judgeComparisons = $derived.by(() => evaluateKataJudges(akaJudgeScores, aoJudgeScores, kataJudgeCount));

  // Split-Second Scoreboard Banner Notification State
  interface LiveBannerEntry {
    side: "aka" | "ao";
    title: string;
    subtitle: string;
    /** judge flags to draw (judge stick points) */
    judges?: number;
  }
  interface LiveScoreBanner extends LiveBannerEntry {
    id: number;
    durationMs: number;
    /** one or two corners shown side by side (judge sticks: AKA and AO in the same exchange) */
    entries?: LiveBannerEntry[];
  }
  let activeBanner = $state<LiveScoreBanner | null>(null);
  let bannerClearTimeout: any = null;
  let lastBannerId = 0;

  function triggerScoreBanner(
    side: "aka" | "ao",
    title: string,
    subtitle: string,
    durationMs = 1300,
    extra: { judges?: number; entries?: LiveBannerEntry[] } = {}
  ) {
    if (bannerClearTimeout) {
      clearTimeout(bannerClearTimeout);
      bannerClearTimeout = null;
    }
    // Unique, increasing id: the board only redraws a banner whose id changed, and
    // judge sticks can fire several updates within the same millisecond
    lastBannerId = Math.max(Date.now(), lastBannerId + 1);
    activeBanner = {
      id: lastBannerId,
      side,
      title,
      subtitle,
      durationMs,
      ...extra,
    };
    broadcastLiveState();

    // durationMs 0 = stays until the operator scores or closes it (judge stick banner)
    if (durationMs > 0) {
      bannerClearTimeout = setTimeout(() => {
        activeBanner = null;
        broadcastLiveState();
      }, durationMs);
    }
  }

  function dismissScoreBanner() {
    if (bannerClearTimeout) {
      clearTimeout(bannerClearTimeout);
      bannerClearTimeout = null;
    }
    activeBanner = null;
    broadcastLiveState();
  }

  // Guardrails & Input Validation for Kata Judge Score
  function sanitizeScore(val: string): string {
    const trimmed = val.trim();
    if (!trimmed) return "";
    const num = parseFloat(trimmed);
    if (isNaN(num)) return "";
    if (num === 0) return "0.0"; // Valid Kiken
    // Guardrail: cannot be less than 5.0
    let clamped = num;
    if (clamped < 5.0) clamped = 5.0;
    if (clamped > 10.0) clamped = 10.0;
    return clamped.toFixed(1);
  }

  function updateJudgeScore(side: "aka" | "ao", judgeIdx: number, val: string) {
    if (side === "aka") {
      akaJudgeScores[judgeIdx] = val;
      akaJudgeScores = [...akaJudgeScores];
    } else {
      aoJudgeScores[judgeIdx] = val;
      aoJudgeScores = [...aoJudgeScores];
    }
    // A judge score was entered: flags follow the judges again
    manualFlags = null;
    // Notice: Do NOT output to scoreboard while operator is inputting scores!
  }

  function commitJudgeScoreLog(side: "aka" | "ao", judgeIdx: number, cleaned: string) {
    const key = `${side}-${judgeIdx}`;
    const prev = lastCommittedJudgeScore.get(key) ?? "";
    if (cleaned === prev) return;
    lastCommittedJudgeScore.set(key, cleaned);
    recordAdminAction(side, cleaned ? t("Juri {n}: {score}", { n: judgeIdx + 1, score: cleaned }) : t("Juri {n}: kosong", { n: judgeIdx + 1 }));
  }

  function pickJudgeScore(side: "aka" | "ao", judgeIdx: number, val: string) {
    updateJudgeScore(side, judgeIdx, val);
    commitJudgeScoreLog(side, judgeIdx, val);
  }

  function handleScoreInputBlur(side: "aka" | "ao", judgeIdx: number, val: string) {
    const cleaned = sanitizeScore(val);
    updateJudgeScore(side, judgeIdx, cleaned);
    commitJudgeScoreLog(side, judgeIdx, cleaned);
  }

  // Kiken Handlers (Chief Referee Override)
  function applyKiken(side: "aka" | "ao") {
    if (side === "aka") {
      akaJudgeScores = emptyJudges("0.0");
      aoJudgeScores = fitJudges(aoJudgeScores).map((s) => (s && s !== "0.0" ? s : "8.0"));
      manualFlags = null;
      matchWinner = "2";
    } else {
      aoJudgeScores = emptyJudges("0.0");
      akaJudgeScores = fitJudges(akaJudgeScores).map((s) => (s && s !== "0.0" ? s : "8.0"));
      manualFlags = null;
      matchWinner = "1";
    }
    winReason = "kiken";
    showWinnerBanner = true;
    recordAdminAction(side, t("KIKEN (semua juri 0.0)"));
    publishScoresToBoard();
  }

  async function applyKumiteForfeit(side: "aka" | "ao", reason: "kiken" | "shikkaku") {
    const label = reason === "kiken" ? "KIKEN" : "SHIKKAKU";
    const cornerLabel = side === "aka" ? "AKA" : "AO";
    const opponent = side === "aka" ? "AO" : "AKA";
    const yes = await ask({
      title: t("Nyatakan {corner} {label}?", { corner: cornerLabel, label }),
      lines: [t("{opponent} menang. Skor tetap AO {aoScore} – {akaScore} AKA.", { opponent, aoScore, akaScore })],
      yes: t("Ya, {opponent} menang", { opponent }),
      no: t("Batal"),
    });
    if (!yes || !holdsTatami()) return;
    pauseTimer();
    // The score stays as it is: the bracket and the web show the kiken / shikkaku itself
    matchWinner = side === "aka" ? "2" : "1";
    winReason = reason;
    adoptAutoWinner();
    announceWinner();
    recordAdminAction(side, t("{label} ({opponent} menang)", { label, opponent }));
    triggerScoreBanner(side, reason === "kiken" ? t("MENGUNDURKAN DIRI") : t("DISKUALIFIKASI"), label, 1500);
  }

  // ==================== KUMITE SCORING ====================
  // Winner the rules decided (hansoku, 8-point lead, time up). It takes the crown at once and
  // its banner follows by itself; the operator can still override or cancel it. Undoing the
  // cause (point, penalty, time) undoes the winner too.
  let autoWinner: "1" | "2" | null = null;
  // Last decision handled, so an operator's override is only replaced by a NEW decision
  let lastDecisionKey = "";
  // Long enough to see the last point / penalty banner and the winner's score blink
  const WINNER_BANNER_DELAY_MS = 2200;
  let winnerBannerTimer: ReturnType<typeof setTimeout> | null = null;

  function isForfeit(): boolean {
    return winReason === "kiken" || winReason === "shikkaku";
  }

  function kumiteDecision(timeUp: boolean): KumiteDecision | null {
    return decideKumite({
      akaScore, aoScore, akaSenshu, aoSenshu,
      akaHansoku: akaPenalties.h,
      aoHansoku: aoPenalties.h,
      timeUp,
    });
  }

  function currentDecision(): KumiteDecision | null {
    if (isKata || isForfeit()) return null;
    // Hantei on: the judges decide, not the clock
    return kumiteDecision(timerMs <= 0 && !isHantei);
  }

  function decisionKey(d: KumiteDecision | null): string {
    return d ? `${d.winner}:${d.reason}` : "";
  }

  /** The winner came from elsewhere (saved bout, draft, operator): follow the rules from here,
   *  without announcing anything. */
  function adoptAutoWinner() {
    const d = currentDecision();
    lastDecisionKey = decisionKey(d);
    autoWinner = d && matchWinner === d.winner ? d.winner : null;
  }

  function hideWinnerBanner() {
    if (winnerBannerTimer) clearTimeout(winnerBannerTimer);
    winnerBannerTimer = null;
    showWinnerBanner = false;
  }

  /** Show the winner banner once the point / penalty banner and any video review are done */
  function announceWinner(delayMs = WINNER_BANNER_DELAY_MS) {
    hideWinnerBanner();
    winnerBannerTimer = setTimeout(() => {
      winnerBannerTimer = null;
      if (!matchWinner || showTeamResultBanner) return;
      // An open review or a judges' point still waiting for the operator can change the result
      if (activeBanner || vrChallenges.aka || vrChallenges.ao) {
        announceWinner(300);
        return;
      }
      showWinnerBanner = true;
      broadcastLiveState();
    }, delayMs);
  }

  function applyAutoWinner() {
    if (isKata || isForfeit()) return;
    const d = currentDecision();
    const isNew = decisionKey(d) !== lastDecisionKey;
    lastDecisionKey = decisionKey(d);
    if (!d) {
      if (autoWinner && matchWinner === autoWinner) {
        matchWinner = "";
        hideWinnerBanner();
      }
      autoWinner = null;
      return;
    }
    if (matchWinner && matchWinner !== autoWinner) {
      // The operator's own pick stands, unless a hansoku or 8-point lead came after it, or
      // it was a draw and the score is no longer level
      const overrides = isNew && (d.reason === "hansoku" || d.reason === "8_point" || matchWinner === "3");
      if (!overrides) return;
    }
    const alreadySet = matchWinner === d.winner;
    matchWinner = d.winner;
    autoWinner = d.winner;
    if (alreadySet) return;
    announceWinner();
    pauseTimer(); // bout is over: stop the clock
  }

  function addKumiteScore(side: "aka" | "ao", pts: number) {
    const prev = side === "aka" ? akaScore : aoScore;
    const next = Math.max(0, prev + pts);
    if (side === "aka") {
      akaScore = next;
      akaTechniques = applyTechnique(akaTechniques, pts);
    } else {
      aoScore = next;
      aoTechniques = applyTechnique(aoTechniques, pts);
    }
    applyAutoWinner();
    if (next !== prev) {
      const actionLabel =
        pts === 1
          ? "+1 YUKO"
          : pts === 2
            ? "+2 WAZA-ARI"
            : pts === 3
              ? "+3 IPPON"
              : t("{sign}{pts} POIN", { sign: pts > 0 ? "+" : "", pts });
      recordAdminAction(side, actionLabel);
    }

    if (pts === 1) {
      triggerScoreBanner(side, "1 - POINT", "YUKO", 1300);
    } else if (pts === 2) {
      triggerScoreBanner(side, "2 - POINT", "WAZA-ARI", 1300);
    } else if (pts === 3) {
      triggerScoreBanner(side, "3 - POINT", "IPPON", 1300);
    } else if (pts < 0) {
      dismissScoreBanner();
    } else {
      broadcastLiveState();
    }
  }

  function toggleSenshu(side: "aka" | "ao") {
    if (side === "aka") {
      akaSenshu = !akaSenshu;
      if (akaSenshu) aoSenshu = false;
      applyAutoWinner();
      recordAdminAction("aka", akaSenshu ? "SENSHU ON" : "SENSHU OFF");
      if (akaSenshu) {
        triggerScoreBanner("aka", t("KEUNGGULAN"), "SENSHU", 1300);
      } else {
        dismissScoreBanner();
      }
    } else {
      aoSenshu = !aoSenshu;
      if (aoSenshu) akaSenshu = false;
      applyAutoWinner();
      recordAdminAction("ao", aoSenshu ? "SENSHU ON" : "SENSHU OFF");
      if (aoSenshu) {
        triggerScoreBanner("ao", t("KEUNGGULAN"), "SENSHU", 1300);
      } else {
        dismissScoreBanner();
      }
    }
  }

  // Penalties are cumulative steps: C1 → C2 → C3 → HC → H.
  // Clicking a step sets the level to it (all lower steps on, higher off);
  // clicking the current top step takes it back one step.
  const PENALTY_STEPS = ["c1", "c2", "c3", "hc", "h"] as const;
  const PENALTY_LABEL: Record<(typeof PENALTY_STEPS)[number], string> = {
    c1: "CHUI 1",
    c2: "CHUI 2",
    c3: "CHUI 3",
    hc: "HANSOKU CHUI",
    h: "HANSOKU",
  };

  function togglePenalty(side: "aka" | "ao", code: "c1" | "c2" | "c3" | "hc" | "h") {
    const current = side === "aka" ? akaPenalties : aoPenalties;
    const currentLevel = PENALTY_STEPS.filter((p) => current[p]).length;
    const idx = PENALTY_STEPS.indexOf(code);
    const newLevel = currentLevel === idx + 1 ? idx : idx + 1;

    const next = { c1: false, c2: false, c3: false, hc: false, h: false };
    PENALTY_STEPS.forEach((p, i) => (next[p] = i < newLevel));
    if (side === "aka") akaPenalties = next;
    else aoPenalties = next;

    // WKF Atoshibaraku (<= 15s): a penalty revokes that athlete's Senshu
    let senshuRevoked = false;
    if (!isKata && newLevel > currentLevel && timerMs <= 15000) {
      const penName = PENALTY_LABEL[PENALTY_STEPS[newLevel - 1]];
      if (side === "aka" && akaSenshu) {
        akaSenshu = false;
        senshuRevoked = true;
        showPanelNotice(t("15 detik terakhir: senshu AKA dicabut ({penalty}).", { penalty: penName }));
      } else if (side === "ao" && aoSenshu) {
        aoSenshu = false;
        senshuRevoked = true;
        showPanelNotice(t("15 detik terakhir: senshu AO dicabut ({penalty}).", { penalty: penName }));
      }
    }

    applyAutoWinner();

    if (newLevel > currentLevel) {
      const penLabel = PENALTY_LABEL[PENALTY_STEPS[newLevel - 1]];
      recordAdminAction(side, senshuRevoked ? t("{penalty} (senshu dicabut)", { penalty: penLabel }) : penLabel);
      triggerScoreBanner(
        side,
        t("PELANGGARAN"),
        senshuRevoked ? t("{penalty} · SENSHU DICABUT", { penalty: penLabel }) : penLabel,
        1500
      );
    } else {
      if (newLevel < currentLevel) {
        recordAdminAction(side, t("Batal {penalty}", { penalty: PENALTY_LABEL[PENALTY_STEPS[currentLevel - 1]] }));
      }
      dismissScoreBanner();
    }
  }

  // Non-toggling winner setter (used by mouse hantei): shows the winner banner once
  function setWinner(winner: "1" | "2") {
    if (matchWinner === winner && showWinnerBanner) return;
    hideWinnerBanner();
    matchWinner = winner;
    showWinnerBanner = true;
    adoptAutoWinner();
    broadcastLiveState();
  }

  // ==================== KUMITE: MODE MOUSE (STICK JURI) ====================
  // The 4 judges' mice type a–x (see judgeSticks.ts). Everything is computed in
  // this window; only the resulting banner / check screen goes to the board.
  function readMouseMode(): boolean {
    try {
      return localStorage.getItem("ambrilindo.mouseMode") === "1";
    } catch {
      return false;
    }
  }
  let mouseMode = $state<boolean>(readMouseMode());
  let stickState = $state<StickState | null>(null);
  let stickCheck = $state<boolean>(false);
  let stickTested = $state<string[]>([]);
  let stickLastKey = $state<string | null>(null);
  let stickHistory = $state<StickHistoryRow[]>([]);
  // Unique per control-panel session so persisted incidentIds never collide across reloads
  const stickSessionId =
    typeof crypto !== "undefined" && "randomUUID" in crypto
      ? crypto.randomUUID()
      : `st-${Date.now()}-${Math.random().toString(36).slice(2)}`;
  let stickEventSeq = 0;
  let stickEpoch = 0;
  // Point banner already shown for the current exchange (so it only ever goes up)
  let stickBanner = { incidentId: -1, aka: { level: 0, judges: 0 }, ao: { level: 0, judges: 0 }, bannerId: -1 };
  const stickTracker = new StickTracker(handleStickChange);

  function formatStickWallTime(d = new Date()): string {
    return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}:${String(d.getSeconds()).padStart(2, "0")}`;
  }

  function persistStickEvent(classified: ClassifiedStickEvent, state: StickState, matchClock: string, wallTime: string) {
    const press = classified.lastPress;
    if (!press) return;
    const input: StickLogInput = {
      event_id: baganInfo?.event_id ?? null,
      bagan_id: match.bagan_id || baganInfo?.id || null,
      detail_bagan_id: match.id || 0,
      tatami_number: activeTatami,
      session_id: stickSessionId,
      incident_id: state.incidentId,
      mode: classified.mode,
      match_clock: matchClock,
      wall_time: wallTime,
      timer_running: isTimerRunning,
      judge: press.judge,
      side: press.side,
      level: press.level,
      key_char: press.key,
      votes_json: JSON.stringify(classified.votes),
      result: classified.result,
      tone: classified.tone,
    };
    invoke("record_stick_event", { input }).catch((err) => {
      console.warn("Gagal menyimpan riwayat stick ke database:", err);
    });
  }

  async function loadSavedStickHistory(matchId: number, tatami: number) {
    try {
      const entries = await invoke<StickLogEntry[]>("get_stick_logs", {
        matchId: matchId > 0 ? matchId : null,
        tatamiNumber: tatami,
        limit: 500,
      });
      if (match.id !== matchId || !Array.isArray(entries)) return;
      const loaded = rowsFromStickLogs(entries);
      if (loaded.length === 0) return;
      // Preserve any live rows recorded in this session before the DB fetch finished
      const liveRows = stickHistory.filter((r) => !r.uid.startsWith("db-"));
      stickHistory = [...liveRows, ...loaded].slice(0, 500);
    } catch (err) {
      console.warn("Gagal memuat riwayat stick tersimpan:", err);
    }
  }

  function setMouseMode(on: boolean) {
    mouseMode = on;
    try {
      localStorage.setItem("ambrilindo.mouseMode", on ? "1" : "0");
    } catch {}
    if (!on) {
      clearStickState({ keepHistory: true, keepHantei: true });
      broadcastLiveState();
    }
  }

  /**
   * The judge stick monitor as this control panel computed it, for the Admin Control page
   * on other devices (same numbers: nothing is recomputed there).
   */
  function broadcastStickMonitor() {
    if (claimStatus !== "owned" || isKata) return;
    const msg = {
      type: "stick_monitor",
      tatami: activeTatami,
      payload: $state.snapshot({
        matchId: match.id,
        mouseMode,
        votes: stickState?.votes ?? [null, null, null, null],
        aka: stickState?.aka ?? null,
        ao: stickState?.ao ?? null,
        hantei: isHantei,
        hanteiTally,
        timerRunning: isTimerRunning,
        checkMode: stickCheck,
        tested: stickTested,
        lastKey: stickLastKey,
        history: stickHistory.slice(0, 100),
        at: Date.now(),
      }),
    };
    // Socket only: other windows on this machine treat every BroadcastChannel message as
    // live state (scoreboard) or a refresh trigger (tatami manager). The host relays the
    // socket message to every device of this tatami, this machine included.
    tatamiSocket?.send({ ...msg, origin: isHostUi() ? "host" : undefined });
  }
  // Every change of the monitor goes out at once (one message per microtask)
  let stickMonitorQueued = false;
  $effect(() => {
    void [stickState, stickHistory, stickCheck, stickTested, stickLastKey, isHantei, hanteiTally, isTimerRunning, mouseMode];
    if (stickMonitorQueued) return;
    stickMonitorQueued = true;
    queueMicrotask(() => {
      stickMonitorQueued = false;
      untrack(() => broadcastStickMonitor());
    });
  });

  function clearStickState(opts: { keepHistory?: boolean; keepHantei?: boolean } = {}) {
    if (!opts.keepHantei) {
      clearHanteiDecision();
      hanteiWinner = null;
    }
    stickEpoch++;
    stickTracker.reset();
    stickState = null;
    if (!opts.keepHistory) {
      stickHistory = [];
    }
    stickCheck = false;
    stickTested = [];
    stickLastKey = null;
    stickBanner = { incidentId: -1, aka: { level: 0, judges: 0 }, ao: { level: 0, judges: 0 }, bannerId: -1 };
  }

  function toggleStickCheck() {
    stickCheck = !stickCheck;
    stickTested = [];
    stickLastKey = null;
    stickEpoch++;
    stickTracker.reset();
    stickState = null;
    broadcastLiveState();
  }

  function resetStickCheck() {
    stickTested = [];
    stickLastKey = null;
    broadcastLiveState();
  }

  function recordStickHistory(state: StickState, classified: ClassifiedStickEvent) {
    const matchClock = timerFormatted.full;
    const wallTime = formatStickWallTime();
    const row: StickHistoryRow = {
      uid:
        classified.mode === "check"
          ? `${stickSessionId}:chk:${++stickEventSeq}`
          : `${stickSessionId}:e${stickEpoch}:${classified.mode}:${state.incidentId}`,
      incidentId: state.incidentId,
      time: matchClock,
      wallTime,
      mode: classified.mode,
      votes: classified.votes,
      result: classified.result,
      tone: classified.tone,
      isHantei: classified.isHantei,
      lastPress: classified.lastPress,
    };

    if (
      classified.mode !== "check" &&
      stickHistory[0]?.uid === row.uid
    ) {
      stickHistory = [row, ...stickHistory.slice(1)];
    } else {
      stickHistory = [row, ...stickHistory].slice(0, 500);
    }

    // Persist every keypress immediately in SQLite (works during live match, YAME, Hantei, and Uji Stick)
    persistStickEvent(classified, state, matchClock, wallTime);
  }

  function handleStickChange(state: StickState) {
    stickState = state;

    // Expiring votes never change what is already decided or recorded
    if (state.isDecay) return;

    // Stick test (Uji Stick): record which buttons work AND save every keypress to history & DB
    if (stickCheck) {
      if (state.lastKey) {
        if (!stickTested.includes(state.lastKey)) stickTested = [...stickTested, state.lastKey];
        stickLastKey = state.lastKey;
        const classified = classifyStickEvent(state, { checkMode: true, timerRunning: isTimerRunning });
        if (classified) recordStickHistory(state, classified);
        broadcastLiveState();
      }
      return;
    }

    if (isHantei) {
      handleHanteiVotes(state);
      return;
    }

    // Always log & save every judge keypress (even 1 judge alone without forming a score)
    const classified = classifyStickEvent(state, { timerRunning: isTimerRunning });
    if (classified) {
      recordStickHistory(state, classified);
    }

    const akaLv = state.aka.level;
    const aoLv = state.ao.level;

    // Point banner on the board only while the match clock runs (no output on YAME)
    if (!isTimerRunning || (!akaLv && !aoLv)) return;

    // The board follows the judges' current votes on every press: a judge who
    // switches corner moves their flag (4 AKA, then 2 of them press AO → 2 AKA + 2 AO).
    // Votes that merely expire (isDecay, handled above) never change the board.
    const nextAka = { level: state.aka.level, judges: state.aka.level ? state.aka.judges : 0 };
    const nextAo = { level: state.ao.level, judges: state.ao.level ? state.ao.judges : 0 };
    // Re-send when the result changed, or when our banner is no longer on the
    // board (closed with Esc, or replaced by the operator's own score banner):
    // the same combination pressed again must show again.
    const ourBannerShowing = activeBanner !== null && activeBanner.id === stickBanner.bannerId;
    const changed =
      !ourBannerShowing ||
      stickBanner.incidentId !== state.incidentId ||
      nextAka.level !== stickBanner.aka.level || nextAka.judges !== stickBanner.aka.judges ||
      nextAo.level !== stickBanner.ao.level || nextAo.judges !== stickBanner.ao.judges;
    if (!changed) return;

    // AKA and AO in the same exchange are shown side by side, each with its judge flags
    const entries = (
      [
        ["ao", nextAo],
        ["aka", nextAka],
      ] as const
    )
      .filter(([, r]) => r.level > 0)
      .map(([side, r]) => {
        const [title, subtitle] = LEVEL_LABEL[r.level as 1 | 2 | 3];
        return { side, title, subtitle, judges: r.judges };
      });
    const top = [...entries].sort((x, y) => levelRank(y.subtitle) - levelRank(x.subtitle))[0];
    // Alert the operator (same sound as the 15 s warning) when a new score comes in,
    // not when a judge only moves a flag within the same exchange
    if (!ourBannerShowing || stickBanner.incidentId !== state.incidentId) playWarningChime();
    // Stays up until the operator adds the score (its own banner replaces it) or closes it
    triggerScoreBanner(top.side, top.title, top.subtitle, 0, { judges: top.judges, entries });
    stickBanner = { incidentId: state.incidentId, aka: nextAka, ao: nextAo, bannerId: activeBanner?.id ?? -1 };
  }

  function levelRank(subtitle: string): number {
    return subtitle === "IPPON" ? 3 : subtitle === "WAZA-ARI" ? 2 : 1;
  }

  // ==================== HANTEI (judges' decision, as in Ambrilindo Local) ====================
  // Hantei on: the board shows "HANTEI". The flags come from the sticks (each judge presses
  // any button of AKA or AO, their last press counts, votes do not expire, nothing is shown
  // until all 4 have voted) or from the operator, who picks how many flags went up. Then the
  // flags per corner go on the board and the winner follows a few seconds later. 2–2 stays on
  // the board until the operator enters the referee's choice.
  const HANTEI_WINNER_DELAY_MS = 4000;
  let hanteiResult = $state<{ aka: number; ao: number; manual: boolean } | null>(null);
  let hanteiTally = $derived(hanteiResult ?? stickState?.hantei ?? { aka: 0, ao: 0 });
  let hanteiTied = $derived(!!hanteiResult && !hanteiWinnerOf(hanteiResult.aka, hanteiResult.ao));
  let hanteiWinnerTimer: ReturnType<typeof setTimeout> | null = null;
  // Winner picked by the hantei vote (undone when Hantei is turned off to vote again)
  let hanteiWinner: "1" | "2" | null = null;

  function clearHanteiDecision() {
    hanteiResult = null;
    if (hanteiWinnerTimer) clearTimeout(hanteiWinnerTimer);
    hanteiWinnerTimer = null;
  }

  /** Forget the flags, their banner and the winner they gave: the next vote starts fresh */
  function undoHantei() {
    clearHanteiDecision();
    if (hanteiWinner && matchWinner === hanteiWinner) {
      matchWinner = "";
      hideWinnerBanner();
    }
    hanteiWinner = null;
    stickEpoch++;
    stickTracker.reset();
    stickState = null;
    if (bannerClearTimeout) clearTimeout(bannerClearTimeout);
    bannerClearTimeout = null;
    activeBanner = null;
  }

  // Turning Hantei off (e.g. after a wrong press) and on again starts a fresh vote
  function setHantei(on: boolean) {
    isHantei = on;
    undoHantei();
    applyAutoWinner();
    stickTracker.setHold(on);
    recordAdminAction("neutral", on ? t("Hantei dinyalakan") : t("Hantei dimatikan"));
    broadcastLiveState();
  }

  // Votes stay put while Hantei is on (also when a saved hantei match is reopened)
  $effect(() => {
    stickTracker.setHold(isHantei && !isKata);
  });

  function handleHanteiVotes(state: StickState) {
    const { aka, ao } = state.hantei;
    const total = aka + ao;
    if (total === 0) return;
    const classified = classifyStickEvent(state, { isHantei: true, timerRunning: isTimerRunning });
    if (classified) recordStickHistory(state, classified);
    // Wait for all 4 judges; once decided it stays (turn Hantei off/on to vote again)
    if (hanteiResult || total < HANTEI_JUDGES) return;
    playWarningChime();
    resolveHantei(aka, ao, false);
  }

  /** All flags are in: show them on the board, then the winner (2–2 waits for the referee) */
  function resolveHantei(aka: number, ao: number, manual: boolean) {
    hanteiResult = { aka, ao, manual };
    const entries: LiveBannerEntry[] = [
      { side: "ao", title: "HANTEI", subtitle: t("{n} JURI", { n: ao }), judges: ao },
      { side: "aka", title: "HANTEI", subtitle: t("{n} JURI", { n: aka }), judges: aka },
    ];
    const top = aka >= ao ? "aka" : "ao";
    const topVotes = top === "aka" ? aka : ao;
    triggerScoreBanner(top, "HANTEI", t("{n} JURI", { n: topVotes }), 0, { judges: topVotes, entries });
    const winner = hanteiWinnerOf(aka, ao);
    if (!winner) return;
    const winnerBefore = matchWinner;
    hanteiWinnerTimer = setTimeout(() => {
      hanteiWinnerTimer = null;
      // Decided meanwhile by the operator or a hansoku: that stands
      if (!isHantei || matchWinner !== winnerBefore || currentDecision()) return;
      hanteiWinner = winner;
      setWinner(winner);
    }, HANTEI_WINNER_DELAY_MS);
  }

  /** Operator enters the raised flags; the same choice again takes it back */
  function pickHanteiFlags(aka: number, ao: number) {
    const cancel = !!hanteiResult && hanteiResult.aka === aka && hanteiResult.ao === ao;
    undoHantei();
    if (cancel) {
      recordAdminAction("neutral", t("Bendera hantei dibatalkan"));
      broadcastLiveState();
      return;
    }
    const winner = hanteiWinnerOf(aka, ao);
    recordAdminAction(
      winner === "1" ? "aka" : winner === "2" ? "ao" : "neutral",
      t("Hantei manual (AO {ao} - {aka} AKA)", { ao, aka })
    );
    resolveHantei(aka, ao, true);
  }

  /** 2–2: the referee decides. The same choice again takes it back */
  function pickHanteiReferee(winner: "1" | "2") {
    if (matchWinner === winner && showWinnerBanner) {
      matchWinner = "";
      hanteiWinner = null;
      hideWinnerBanner();
      adoptAutoWinner();
      recordAdminAction("neutral", t("Pilihan wasit dibatalkan"));
      broadcastLiveState();
      return;
    }
    hanteiWinner = winner;
    recordAdminAction(winner === "1" ? "aka" : "ao", t("Pilihan wasit {corner} (hantei 2-2)", { corner: winner === "1" ? "AKA" : "AO" }));
    setWinner(winner);
  }

  function selectWinner(winner: "1" | "2" | "3") {
    // First press shows the banner (also when a rule already picked this winner), the next cancels
    const cancel = matchWinner === winner && showWinnerBanner;
    hideWinnerBanner();
    if (isForfeit() && (cancel || matchWinner !== winner)) winReason = "";
    matchWinner = cancel ? "" : winner;
    showWinnerBanner = !cancel;
    adoptAutoWinner();
    if (matchWinner === "1") recordAdminAction("aka", t("AKA dipilih menang"));
    else if (matchWinner === "2") recordAdminAction("ao", t("AO dipilih menang"));
    else if (matchWinner === "3") recordAdminAction("neutral", t("Hikiwake (seri)"));
    else recordAdminAction("neutral", t("Pemenang dibatalkan"));
    broadcastLiveState();
  }

  let isRoundRobinBout = $derived(
    !teamMatchInfo?.is_team_match &&
      deriveBracketMeta(
        baganName || baganInfo?.nama_bagan || "",
        baganInfo?.pool,
        baganInfo?.bagan_kind,
        baganInfo?.round_robin
      ).isRoundRobinBagan
  );
  // A kumite bout inside a team match or a round robin may end in a draw
  let canHikiwake = $derived(!isKata && (!!teamMatchInfo?.is_team_match || isRoundRobinBout));

  function roundName(): string {
    const isTeam = !!(teamMatchInfo && teamMatchInfo.is_team_match);
    const parentRound = isTeam
      ? (allMatchesInBagan.find((m) => m.id === teamMatchInfo?.parent_match_id)?.round ?? null)
      : null;
    const r = parentRound ?? match.round ?? 1;
    const meta = deriveBracketMeta(
      baganName || baganInfo?.nama_bagan || "",
      baganInfo?.pool,
      baganInfo?.bagan_kind,
      baganInfo?.round_robin
    );
    const elimRounds = elimRoundsOf(allMatchesInBagan);
    const hasMatches = elimRounds.length > 0;
    const maxRound = hasMatches ? elimRounds[elimRounds.length - 1][0] : r;

    if (meta.isRoundRobinBagan) {
      return t("ROUND ROBIN · BABAK {r}", { r });
    }
    if (isFestival) {
      if (hasMatches) {
        if (maxRound >= 2) return r >= maxRound ? t("FINAL") : t("SEMIFINAL");
        return t("FESTIVAL");
      }
      return r === 2 ? t("FINAL") : t("FESTIVAL");
    }
    if (meta.isRepechageBagan) {
      return hasMatches && r >= maxRound ? t("FINAL REPECHAGE (JUARA 3)") : t("REPECHAGE BABAK {r}", { r });
    }
    if ((meta.poolCount === 2 || meta.poolCount === 4) && !meta.isFinalBagan) {
      return getRoundTitle(meta, r, elimRounds.length || 4);
    }
    if (hasMatches) {
      const dist = maxRound - r;
      if (dist === 0) return t("FINAL");
      if (dist === 1) return t("SEMIFINAL");
      if (dist === 2) return t("PEREMPAT FINAL");
      if (dist === 3) return t("16 BESAR");
      return t("BABAK {r}", { r });
    }
    return r === 4 ? t("FINAL") : r === 3 ? t("SEMIFINAL") : t("BABAK {r}", { r });
  }
  let roundLabel = $derived.by(roundName);

  // ==================== REALTIME LOCAL IPC BROADCAST ====================
  function broadcastLiveState() {
    const payload = {
      tatami: activeTatami,
      matchId: match.id,
      baganId: match.bagan_id || baganInfo?.id || null,
      eventName: eventName || "",
      category: baganName,
      round: inIndonesian(roundName),
      matchNumber: match.urutan || 1,
      timerMs,
      timerSeconds: Math.ceil(timerMs / 1000),
      isTimerRunning,
      isKata,
      boardLayout: boardView.layout,
      boardSwapped: boardView.swapped,
      boardSolo: boardView.solo,
      // Kata: number of judges (scoreboard pop up columns, jury tablet seats)
      judgeCount: kataJudgeCount,
      aka: {
        name: match.atlet1_nama || t("Sudut merah"),
        contingent: match.atlet1_kontingen || "-",
        kataName: kataAkaName,
        totalPoints: isKata ? boardAkaScore : akaScore,
        judgeScores: akaJudgeScores,
        score: akaScore,
        senshu: akaSenshu,
        penalties: akaPenalties,
        vr: hasVr1,
        logo: match.atlet1_logo ? (logoMap[match.atlet1_logo] || match.atlet1_logo) : null,
      },
      ao: {
        name: match.atlet2_nama || t("Sudut biru"),
        contingent: match.atlet2_kontingen || "-",
        kataName: kataAoName,
        totalPoints: isKata ? boardAoScore : aoScore,
        judgeScores: aoJudgeScores,
        score: aoScore,
        senshu: aoSenshu,
        penalties: aoPenalties,
        vr: hasVr2,
        logo: match.atlet2_logo ? (logoMap[match.atlet2_logo] || match.atlet2_logo) : null,
      },
      winner: isKata ? (isScorePublished ? matchWinner : "") : matchWinner,
      // Video Review dipakai di kategori ini: board menampilkan logo VR untuk sudut
      // yang kartunya masih ada (aka.vr / ao.vr = true berarti kartu sudah hangus)
      vrEnabled: vrEnabled && !isKata,
      // Banner pemenang layar penuh di scoring board: "1" AKA, "2" AO, "3" seri, "" tutup
      winnerBanner: showWinnerBanner ? matchWinner : "",
      // Banner khusus hasil akhir Kumite Beregu saat partai habis (atau 0 partai = seri)
      teamResultBanner: teamResultBannerPayload,
      // Pop up timer persiapan kata (35 detik); board menghitung sendiri dari remainingMs
      // Layar uji stick juri di TV (mode mouse)
      stickCheck: !isKata && mouseMode && stickCheck ? { tested: [...stickTested], last: stickLastKey } : null,
      // "HANTEI" screen on the board while the judges vote (gone once a winner is set)
      hanteiMode: !isKata && isHantei && !matchWinner && !isMatchFinished,
      prepCountdown: prepCountdown
        ? { id: prepCountdown.id, side: prepCountdown.side, kind: prepCountdown.kind, durationMs: prepCountdown.durationMs, remainingMs: prepRemaining() }
        : null,
      isFinished: isMatchFinished,
      showKataScoreOverlay: showKataScoreOnBoard,
      showKataTotal: isKata && isScorePublished,
      isTeamMatch: !!(teamMatchInfo && teamMatchInfo.is_team_match),
      teamAkaName: teamMatchInfo?.team_aka_name || "",
      teamAoName: teamMatchInfo?.team_ao_name || "",
      teamAkaScore: teamMatchInfo?.team_aka_score || 0,
      teamAoScore: teamMatchInfo?.team_ao_score || 0,
      teamDrawCount: teamMatchInfo?.team_draw_count || 0,
      teamAkaPoints: teamMatchInfo?.team_aka_points || 0,
      teamAoPoints: teamMatchInfo?.team_ao_points || 0,
      // the bout on screen (after switching bouts it is not the first unplayed one)
      activeBoutRound: teamMatchInfo?.bouts.find((b) => b.bout_id === match.id)?.round || teamMatchInfo?.active_bout_round || match.urutan || 1,
      totalBouts: teamMatchInfo?.bouts.length || 0,
      activeBanner: activeBanner
        ? {
            id: activeBanner.id,
            side: activeBanner.side,
            title: activeBanner.title,
            subtitle: activeBanner.subtitle,
            durationMs: activeBanner.durationMs,
            judges: activeBanner.judges,
            entries: activeBanner.entries,
          }
        : null,
      // VR requests per corner (both may be open); vrChallenge kept for older screens
      vrChallenges: { aka: vrChallenges.aka, ao: vrChallenges.ao },
      vrChallenge: activeVrChallenge,
      alarmSettings: {
        alarm30s: alarm30sEnabled,
        alarm15s: alarm15sEnabled,
        alarm0s: alarm0sEnabled,
      },
    };

    // The preview in this panel draws exactly what the TV gets, without the network
    previewState = $state.snapshot(payload);

    // A window that does not hold the tatami (or is license-locked) must not overwrite the scoreboard.
    if (claimStatus !== "owned" || licenseBlocked) return;

    // Keep the running score on this computer until it is saved (see liveDraft.ts).
    // Only persist when the bout actually has unsaved progress (and is unlocked), so merely opening
    // an untouched bout never writes a stale draft that can later clobber category VR updates.
    if (!isMatchFinished && !approvalLocked) {
      const draftSnapshot = {
        akaScore, aoScore, akaSenshu, aoSenshu,
        akaTechniques: [...akaTechniques], aoTechniques: [...aoTechniques],
        akaPenalties: { ...akaPenalties }, aoPenalties: { ...aoPenalties },
        hasVr1, hasVr2, isHantei, matchWinner, timerMs,
        kataAkaName, kataAoName,
        akaJudgeScores: [...akaJudgeScores], aoJudgeScores: [...aoJudgeScores],
        boardAkaScore, boardAoScore, isScorePublished,
        manualFlags: manualFlags ? { ...manualFlags } : null,
        winReason,
      };
      const initialVr = { vr1: vrUsedFromRecord(match.vr1), vr2: vrUsedFromRecord(match.vr2) };
      if (draftHasProgress({ ...draftSnapshot, savedAt: 0 }, selectedPresetSeconds * 1000, initialVr)) {
        saveLiveDraft(match.id, draftSnapshot);
      } else {
        clearLiveDraft(match.id);
      }
    }

    // Universal broadcast to local IPC, local BroadcastChannel, and LAN WebSocket relay
    broadcastLiveMatch($state.snapshot(payload));
    if (tatamiSocket) {
      try {
        tatamiSocket.send({
          type: "tatami_live_state",
          origin: isHostUi() ? "host" : undefined,
          payload: $state.snapshot(payload),
        });
      } catch (_) {}
    }
  }

  // ==================== LOAD NEXT MATCH ====================
  let isLoadNextModalOpen = $state(false);
  /** "Sambungkan perangkat" is open: its keys must not score or run the clock. */
  let isDevicesOpen = $state(false);
  let isSwitchingMatch = $state(false);

  let currentParentMatchId = $derived(
    teamMatchInfo?.is_team_match ? teamMatchInfo.parent_match_id : match.id
  );
  let currentParentMatch = $derived(
    teamMatchInfo?.is_team_match
      ? allMatchesInBagan.find((m) => m.id === teamMatchInfo?.parent_match_id) ?? null
      : match
  );
  let canLoadNextMatch = $derived(
    !!onLoadMatch && match.id > 0 && (match.bagan_id || baganInfo?.id || 0) > 0
  );
  let isCurrentMatchFinishedForNext = $derived.by(() => {
    if (teamMatchInfo?.is_team_match) {
      return !!currentParentMatch?.selesai;
    }
    return isMatchFinished && !isTimerRunning;
  });

  let isCurrentMatchUntouched = $derived.by(() => {
    if (isCurrentMatchFinishedForNext || teamMatchInfo?.is_team_match) return false;
    if (isTimerRunning) return false;
    if (matchWinner || detectedScreenWinner) return false;
    if (akaScore > 0 || aoScore > 0 || akaSenshu || aoSenshu) return false;
    if (hasJudgeInput || !!manualFlags) return false;
    if (Object.values(akaPenalties).some(Boolean) || Object.values(aoPenalties).some(Boolean)) return false;
    if (timerMs !== selectedPresetSeconds * 1000) return false;
    return true;
  });

  function detectEffectiveWinner(): string {
    let effectiveWinner = matchWinner || "";
    if (!effectiveWinner) {
      if (isKata) {
        if (effectiveAkaPoints > effectiveAoPoints) effectiveWinner = "1";
        else if (effectiveAoPoints > effectiveAkaPoints) effectiveWinner = "2";
        else if (!manualFlags && judgeComparisons.winner) effectiveWinner = judgeComparisons.winner;
      } else {
        effectiveWinner = kumiteDecision(true)?.winner ?? "";
      }
    }
    return effectiveWinner;
  }

  let detectedScreenWinner = $derived.by(() => detectEffectiveWinner());

  let projectedWinnerAthlete = $derived.by((): ProjectedWinnerAthlete | null => {
    if (isCurrentMatchFinishedForNext || teamMatchInfo?.is_team_match) return null;
    if (detectedScreenWinner === "1" && match.atlet1_id) {
      return {
        id: match.atlet1_id,
        nama: match.atlet1_nama || "AKA",
        kontingen: match.atlet1_kontingen ?? null,
        logo: match.atlet1_logo ?? null,
        is_priority: match.atlet1_is_priority ?? false,
      };
    }
    if (detectedScreenWinner === "2" && match.atlet2_id) {
      return {
        id: match.atlet2_id,
        nama: match.atlet2_nama || "AO",
        kontingen: match.atlet2_kontingen ?? null,
        logo: match.atlet2_logo ?? null,
        is_priority: match.atlet2_is_priority ?? false,
      };
    }
    return null;
  });

  function handleOpenLoadNextMatch() {
    if (!canLoadNextMatch || isSaving || isSwitchingMatch) return;
    isLoadNextModalOpen = true;
  }

  async function handleConfirmLoadNextMatch(targetMatchId: number, targetBaganId: number, saveFirst: boolean) {
    if (!onLoadMatch || isSwitchingMatch) return;
    isSwitchingMatch = true;
    try {
      if (saveFirst) {
        const saved = await handleSaveAndExit({ keepOpen: true });
        if (!saved) return;
      }
      if (isTimerRunning) pauseTimer();
      await onLoadMatch(targetMatchId, targetBaganId);
      isLoadNextModalOpen = false;
    } finally {
      isSwitchingMatch = false;
    }
  }

  // ==================== SAVING & EXIT ====================
  /** Asked again after every question: the panel keeps running while one is open. */
  function holdsTatami(): boolean {
    return claimStatus === "owned" && !stoppedByAdmin;
  }

  async function refuseSave(): Promise<false> {
    // Stopped from the Tatami page: that message is already on the screen
    if (!stoppedByAdmin) await tell(t("Hasil tidak disimpan"), t("Tatami {tatami} sedang dikendalikan {who}.", { tatami: activeTatami, who: claimHolderLabel || t("operator lain") }));
    return false;
  }

  /** What the questions before saving are about. */
  function savedFacts(): string {
    return JSON.stringify([
      match.id, akaScore, aoScore, akaSenshu, aoSenshu, akaPenalties, aoPenalties,
      akaJudgeScores, aoJudgeScores, matchWinner, winReason, isHantei, isMatchFinished,
    ]);
  }

  async function handleSaveAndExit(opts?: { keepOpen?: boolean }): Promise<boolean> {
    if (isSaving) return false;
    if (!holdsTatami()) return refuseSave();
    isSaving = true;

    try {
      const factsBefore = savedFacts();
      // Auto-detect winner if operator did not click winner crown explicitly
      let effectiveWinner = detectEffectiveWinner();

      // In Kumite Beregu and round robin, a tied bout without Senshu is Hikiwake ("3"): offer to
      // save it that way, so the points count (skor kecil of the team, standings of the pool).
      if (
        canHikiwake &&
        !effectiveWinner &&
        akaScore === aoScore &&
        !akaSenshu &&
        !aoSenshu
      ) {
        const saveAsHikiwake = await ask({
          title: t("Simpan sebagai seri?"),
          lines: [
            t("Skornya {aoScore} – {akaScore} dan tidak ada senshu.", { aoScore, akaScore }),
            isRoundRobinBout
              ? t("Kedua atlet mendapat {points} poin klasemen.", { points: akaScore > 0 ? 1 : 0 })
              : t("Poinnya tetap dihitung ke skor kecil tim."),
          ],
          yes: t("Ya, simpan seri"),
          no: t("Bukan seri"),
        });
        if (!holdsTatami()) return refuseSave();
        if (saveAsHikiwake) {
          effectiveWinner = "3";
        }
      }

      // No winner (tie without senshu / hantei): the bout is saved as NOT finished and the
      // bracket does not advance. Say so instead of closing silently.
      if (!effectiveWinner && !isMatchFinished) {
        const ok = await ask({
          title: t("Belum ada pemenang. Tetap simpan?"),
          lines: [
            t("Partai disimpan sebagai belum selesai, dan tidak ada atlet yang maju di bagan."),
            t("Untuk menyelesaikannya, kembali dan pilih pemenang atau Hantei dulu."),
          ],
          yes: t("Simpan, belum selesai"),
          no: t("Kembali"),
        });
        if (!ok) return false;
        if (!holdsTatami()) return refuseSave();
      }
      // Time ran out or a tablet sent something meanwhile: the answer was about other numbers.
      if (savedFacts() !== factsBefore) {
        showPanelNotice(t("Belum disimpan, karena skornya berubah selagi pertanyaan terbuka. Periksa lalu simpan lagi."));
        return false;
      }
      if (effectiveWinner === "3") matchWinner = "3";

      const finalScore1 = isKata ? String(effectiveAkaPoints) : String(akaScore);
      const finalScore2 = isKata ? String(effectiveAoPoints) : String(aoScore);

      const decision = isKata ? null : kumiteDecision(true);
      // Only the reason that really gave this winner (the operator may have overridden it)
      const ruleReason = decision && decision.winner === effectiveWinner ? decision.reason : null;
      let effectiveWinReason = "";
      if (isForfeit()) {
        effectiveWinReason = winReason;
      } else if (effectiveWinner) {
        if (effectiveWinner === "3") {
          effectiveWinReason = "draw";
        } else if (ruleReason === "hansoku" || ruleReason === "8_point") {
          effectiveWinReason = ruleReason;
        } else if (isHantei) {
          effectiveWinReason = "hantei";
        } else if (ruleReason === "senshu") {
          effectiveWinReason = "senshu";
        } else {
          effectiveWinReason = "normal";
        }
      }

      const input: SaveMatchInput = {
        match_id: match.id,
        bagan_id: match.bagan_id || 0,
        score1: finalScore1,
        score2: finalScore2,
        scorekecil1: isKata && judgeComparisons.akaTotal !== null ? judgeComparisons.akaTotal.toFixed(1) : null,
        scorekecil2: isKata && judgeComparisons.aoTotal !== null ? judgeComparisons.aoTotal.toFixed(1) : null,
        pemenang: effectiveWinner || null,
        kata1: kataAkaName || null,
        kata2: kataAoName || null,
        // Stored as "card still held", as in Ambrilindo Local and the bracket
        vr1: vrEnabled && !hasVr1,
        vr2: vrEnabled && !hasVr2,
        hantei: isHantei,
        selesai: isMatchFinished || !!effectiveWinner,
        // Empty string (not null) clears stale DB values because SQL uses COALESCE(?, col)
        senshu: isKata ? "" : (akaSenshu ? "1" : aoSenshu ? "2" : ""),
        penalties1: isKata ? "" : JSON.stringify(akaPenalties),
        penalties2: isKata ? "" : JSON.stringify(aoPenalties),
        win_reason: effectiveWinReason,
        techniques1: isKata ? "" : JSON.stringify(akaTechniques),
        techniques2: isKata ? "" : JSON.stringify(aoTechniques),
      };

      // Kata: simpan juga skor 5 juri per sudut (hanya bila ada yang diisi)
      const hasJudgeScores = [...akaJudgeScores, ...aoJudgeScores].some((s) => s.trim() !== "");
      if (isKata && hasJudgeScores) {
        input.juri_scores1 = JSON.stringify(akaJudgeScores.map((s) => s.trim()));
        input.juri_scores2 = JSON.stringify(aoJudgeScores.map((s) => s.trim()));
      }

      await onSave(input, opts);
      await tick();

      if (opts?.keepOpen) {
        isMatchFinished = input.selesai;
        if (isTimerRunning) pauseTimer();
        broadcastLiveState();
      } else if (teamMatchInfo?.is_team_match) {
        // Team match stays open and advances to the next bout (or displays the Team Result Banner
        // when all bouts are exhausted). NEVER send an `isClosed: true` stub here, because that
        // would clear live_tatami_cache and drop VR on Coach VR / Wasit VR tablets!
        if (teamOutcome?.isExhausted) {
          showWinnerBanner = false;
          showTeamResultBanner = true;
        }
        broadcastLiveState();
      } else {
        // Notify ChannelSidebar, TatamiManager, and other LAN laptops that match is finished
        broadcastLiveMatch({
          tatami: activeTatami,
          matchId: match.id,
          baganId: match.bagan_id || baganInfo?.id || null,
          isFinished: true,
          isClosed: true,
          isTimerRunning: false,
        });
      }
      return true;
    } catch (err: any) {
      console.error("Gagal menyimpan hasil partai:", err);
      return false;
    } finally {
      isSaving = false;
    }
  }

  // Input from venue devices (jury tablets, LO Kata, VR table, LAN scoreboards).
  function handleRemoteInput(data: any, targetTatami?: number) {
    if (!data || claimStatus !== "owned") return;
    if (targetTatami && Number(targetTatami) !== activeTatami) return;

    if (data.type === "request_tatami_state") {
      broadcastLiveState();
      broadcastStickMonitor();
      return;
    }

    if (data.type === "judge_score") {
      if (isStaleMatchMessage(data)) return;
      const juriIdx = (Number(data.juri) || 1) - 1;
      if (juriIdx >= 0 && juriIdx < kataJudgeCount) {
        if (data.score_aka !== undefined && data.score_aka !== null) {
          akaJudgeScores[juriIdx] = String(data.score_aka);
        }
        if (data.score_ao !== undefined && data.score_ao !== null) {
          aoJudgeScores[juriIdx] = String(data.score_ao);
        }
        // Scores from a jury tablet count exactly like typed ones
        manualFlags = null;
        broadcastLiveState();
      }
    } else if (data.type === "lo_kata_broadcast") {
      applyLoKata(data);
    } else if (data.type === "vr_challenge_started") {
      applyRemoteVrStarted(data);
    } else if (data.type === "vr_challenge_resolved") {
      applyRemoteVrResolved(data);
    }
  }

  /** Kata picked on the LO Kata tablet (host IPC, socket or, on this machine, BroadcastChannel) */
  function applyLoKata(data: any) {
    // Only kata for the match open here (an LO tablet may be on another match)
    if (data.match_id && Number(data.match_id) !== match.id) return;
    let changed = false;
    if (data.kata_aka !== undefined && data.kata_aka !== null && String(data.kata_aka) !== kataAkaName) {
      kataAkaName = String(data.kata_aka);
      kataFromLo = { ...kataFromLo, aka: !!kataAkaName };
      kataLoFlash = { ...kataLoFlash, aka: kataLoFlash.aka + 1 };
      changed = true;
    }
    if (data.kata_ao !== undefined && data.kata_ao !== null && String(data.kata_ao) !== kataAoName) {
      kataAoName = String(data.kata_ao);
      kataFromLo = { ...kataFromLo, ao: !!kataAoName };
      kataLoFlash = { ...kataLoFlash, ao: kataLoFlash.ao + 1 };
      changed = true;
    }
    // The same message arrives on several paths: only the first one changes anything
    // (no sound: the LO badge and highlight are enough)
    if (!changed) return;
    broadcastLiveState();
  }

  // Messages from the host over this tatami's socket. The host's own windows already
  // receive device input over Tauri IPC, so they ignore the socket copy.
  function handleSocketMessage(msg: any) {
    if (!msg) return;
    if (msg.type === "tatami_displaced") {
      handleTatamiDisplaced(msg);
      return;
    }
    if (isHostUi()) return;
    if (msg.type === "tatami_stopped") {
      handleStoppedByAdmin(Number(msg.tatami));
      return;
    }
    handleRemoteInput(msg, msg.tatami);
  }

  // The match on this tatami was stopped from the Tatami channel: stop scoring and close.
  let stoppedByAdmin = false;
  async function handleStoppedByAdmin(tatami: number) {
    if (stoppedByAdmin || tatami !== activeTatami) return;
    stoppedByAdmin = true;
    if (isTimerRunning) pauseTimer();
    claimStatus = "blocked";
    claimHolderLabel = t("halaman Tatami");
    dropQuestions();
    await tell(t("Partai di Tatami {tatami} dihentikan", { tatami }), t("Dihentikan dari halaman Tatami. Hasil yang belum disimpan tidak tercatat."));
    onBack();
  }

  function fireCommandOnUnload(cmd: string, args: Record<string, any>) {
    if (isClientMode()) {
      const url = `${getHostBaseUrl()}/api/command/${cmd}`;
      const body = JSON.stringify(args);
      try {
        fetch(url, {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body,
          keepalive: true,
        }).catch(() => {
          try {
            navigator.sendBeacon?.(url, new Blob([body], { type: "application/json" }));
          } catch {}
        });
      } catch {
        try {
          navigator.sendBeacon?.(url, new Blob([body], { type: "application/json" }));
        } catch {}
      }
      return;
    }
    invoke(cmd, args).catch(() => {});
  }

  /** Closing without a finished save: the tatami no longer runs this match. */
  function clearRunningOnLeave() {
    if (stoppedByAdmin || isMatchFinished || !match?.id || match.id <= 0 || claimStatus !== "owned") return;
    fireCommandOnUnload("clear_tatami_running", { tatami: activeTatami, matchId: match.id });
  }

  // Initialize values from match prop
  onMount(() => {
    unlockAudio();
    initLiveSync(hostUrl);

    if (typeof BroadcastChannel !== "undefined") {
      liveBroadcastChannel = new BroadcastChannel("ambrilindo_live_sync");
      liveBroadcastChannel.onmessage = (event) => {
        const data = event.data;
        if (!data) return;
        if (data.tatami && data.tatami != activeTatami) return;
        if (data.type === "vr_challenge_started") {
          applyRemoteVrStarted(data);
        } else if (data.type === "vr_challenge_resolved") {
          applyRemoteVrResolved(data);
        } else if (data.type === "lo_kata_broadcast") {
          applyLoKata(data);
        }
      };
    }

    let unmounted = false;

    // Listen for requests from newly opened scoreboard windows
    let unlistenRequest: (() => void) | undefined;
    listen("request_tatami_state", (event: any) => {
      if (!event.payload?.tatami || event.payload?.tatami === activeTatami) {
        broadcastLiveState();
      }
    }).then((unsub) => {
      if (unmounted) unsub();
      else unlistenRequest = unsub;
    }).catch(() => {});

    // Listen for remote input from mobile venue devices (Jury Panel & LO Kata).
    // On the host these arrive over Tauri IPC; elsewhere over the tatami socket.
    let unlistenRemote: (() => void) | undefined;
    listen("tatami_remote_input", (event: any) => {
      const arenaMsg = event.payload;
      if (!arenaMsg) return;
      const data = arenaMsg.payload || arenaMsg;
      handleRemoteInput(data, arenaMsg.tatami_pk || data.tatami);
    }).then((unsub) => {
      if (unmounted) unsub();
      else unlistenRemote = unsub;
    }).catch(() => {});

    // Stopped from the Tatami channel (on the host this arrives over Tauri IPC)
    let unlistenStopped: (() => void) | undefined;
    listen("tatami_stopped", (event: any) => {
      handleStoppedByAdmin(Number(event.payload?.tatami));
    }).then((unsub) => {
      if (unmounted) unsub();
      else unlistenStopped = unsub;
    }).catch(() => {});

    let unlistenDisplaced: (() => void) | undefined;
    listen("tatami_displaced", (event: any) => {
      handleTatamiDisplaced(event.payload);
    }).then((unsub) => {
      if (unmounted) unsub();
      else unlistenDisplaced = unsub;
    }).catch(() => {});

    const handleKeyDown = (e: KeyboardEvent) => {
      if (isAsking() || isDevicesOpen) return;
      // Ignore OS key-repeat to prevent rapid bouncing
      if (e.repeat) return;
      // Allow closing the Kumite Beregu Roster Modal with Escape even while waiting for Chief Referee
      if (e.key === "Escape" && isRosterModalOpen) {
        e.preventDefault();
        isRosterModalOpen = false;
        return;
      }
      // waiting for chief referee, license lock, or tatami taken over: no hotkeys
      if (approvalLocked || licenseBlocked || claimStatus !== "owned") return;

      // Escape closes active popovers/banners before modal checks
      if (e.key === "Escape") {
        if (showHistoryDropdown) {
          e.preventDefault();
          showHistoryDropdown = false;
          return;
        }
        if (showTimerSettings) {
          e.preventDefault();
          showTimerSettings = false;
          return;
        }
        if (activeJudgePicker !== null) {
          e.preventDefault();
          activeJudgePicker = null;
          return;
        }
        if (showTeamResultBanner) {
          e.preventDefault();
          toggleTeamResultBanner(false);
          return;
        }
        if (activeBanner !== null) {
          e.preventDefault();
          dismissScoreBanner();
          return;
        }
      }

      if (isKataModalOpen || isRosterModalOpen || isFinishTeamModalOpen || isResetTeamModalOpen || isLoadNextModalOpen) return;

      const target = e.target as HTMLElement | null;
      const isEditable =
        target instanceof HTMLInputElement ||
        target instanceof HTMLTextAreaElement ||
        target instanceof HTMLSelectElement ||
        !!target?.isContentEditable;
      const hasModifier = e.ctrlKey || e.altKey || e.metaKey;
      if (isEditable || hasModifier) return;

      // Spacebar for Timer Start/Stop
      if (e.code === "Space") {
        e.preventDefault();
        // Blur active element so button native activation doesn't trigger duplicate click
        if (typeof document !== "undefined" && document.activeElement instanceof HTMLElement) {
          document.activeElement.blur();
        }
        toggleTimer();
        return;
      }
      // Mode Mouse: judge sticks type a–x; scored here on the laptop
      if (mouseMode && !isKata && /^[a-x]$/i.test(e.key)) {
        if (stickTracker.press(e.key)) {
          e.preventDefault();
          return;
        }
      }
      // Kumite Hotkeys (1/2/3 for AO, 7/8/9 for AKA)
      if (!isKata) {
        if (e.key === "1") addKumiteScore("ao", 1);
        if (e.key === "2") addKumiteScore("ao", 2);
        if (e.key === "3") addKumiteScore("ao", 3);
        if (e.key === "7") addKumiteScore("aka", 1);
        if (e.key === "8") addKumiteScore("aka", 2);
        if (e.key === "9") addKumiteScore("aka", 3);
      }
    };

    window.addEventListener("keydown", handleKeyDown);
    return () => {
      unmounted = true;
      window.removeEventListener("keydown", handleKeyDown);
      stopTimerTicker();
      if (vrClearTimer) clearTimeout(vrClearTimer);
      vrClearTimer = null;
      if (bannerClearTimeout) clearTimeout(bannerClearTimeout);
      bannerClearTimeout = null;
      if (hanteiWinnerTimer) clearTimeout(hanteiWinnerTimer);
      hanteiWinnerTimer = null;
      if (winnerBannerTimer) clearTimeout(winnerBannerTimer);
      winnerBannerTimer = null;
      if (publishFeedbackTimer) clearTimeout(publishFeedbackTimer);
      publishFeedbackTimer = null;
      if (kataSearchFocusTimer) clearTimeout(kataSearchFocusTimer);
      kataSearchFocusTimer = null;
      if (panelNoticeTimer) clearTimeout(panelNoticeTimer);
      panelNoticeTimer = null;
      if (unlistenRequest) unlistenRequest();
      if (unlistenRemote) unlistenRemote();
      if (unlistenStopped) unlistenStopped();
      if (unlistenDisplaced) unlistenDisplaced();
      if (claimStatus === "owned") broadcastLiveMatch({
        tatami: activeTatami,
        matchId: match.id,
        baganId: match.bagan_id || baganInfo?.id || null,
        isFinished: true,
        isClosed: true,
        isTimerRunning: false,
      });
      if (liveBroadcastChannel) liveBroadcastChannel.close();
      if (prepTicker) clearInterval(prepTicker);
      stickTracker.dispose();
    };
  });
</script>

<svelte:window onkeydown={handleKataModalKeydown} />

<AskHost />

{#if approvalLocked && approval && claimStatus !== "blocked"}
  {@const rejected = approval.status === "draft" && !!approval.reject_note}
  <!-- Waiting for the chief referee: the panel stays empty, the scoreboard shows the bout -->
  <div class="fixed inset-0 z-[150] bg-[#0d0f12] flex flex-col" role="alertdialog" aria-modal="true" aria-labelledby="approval-title">
    <div class="flex items-center justify-between gap-3 p-3 m-3 mb-0 bg-[#181a20] border border-[#2b2d31] rounded-xl">
      <div class="flex items-center gap-2 min-w-0">
        <PortalExitButton title={t("Keluar dari panel skor?")} />
        <span class="px-2.5 py-1 rounded-lg bg-white/[0.06] text-zinc-200 font-black text-[13px] leading-4 border border-white/10 shrink-0">{t("Tatami {number}", { number: activeTatami })}</span>
        <span class="text-sm font-black text-white uppercase truncate">{baganName}</span>
      </div>
      <span class="text-[13px] leading-4 text-zinc-400 shrink-0">{t("Partai {no}", { no: match.urutan || 1 })}</span>
    </div>
    <div class="flex-1 overflow-y-auto flex flex-col items-center justify-center p-6">
      <div class="w-full max-w-3xl text-center my-auto">
        <div class="flex items-center justify-center gap-3 text-base font-bold text-white mb-6 flex-wrap">
          <span class="px-2 py-0.5 rounded bg-red-600 text-[13px] leading-4 font-black">AKA</span>
          <span>{teamMatchInfo?.is_team_match ? teamMatchInfo.team_aka_name : match.atlet1_nama || "-"}</span>
          <span class="text-zinc-400 text-[13px] leading-4">{t("vs")}</span>
          <span class="px-2 py-0.5 rounded bg-sky-600 text-[13px] leading-4 font-black">AO</span>
          <span>{teamMatchInfo?.is_team_match ? teamMatchInfo.team_ao_name : match.atlet2_nama || "-"}</span>
        </div>
        {#if rejected}
          <h2 id="approval-title" class="text-3xl font-black text-red-300">{t("Wasitnya ditolak chief referee")}</h2>
          <p class="mt-3 text-lg font-semibold text-red-100">{approval.reject_note}</p>
          <p class="mt-3 text-base font-semibold text-white">{t("Tunggu tatami manager mengganti wasitnya")}</p>
        {:else if approval.status === "draft"}
          <h2 id="approval-title" class="text-3xl font-black text-amber-200">{t("Wasit belum ditetapkan")}</h2>
          <p class="mt-3 text-base font-semibold text-white">{t("Tunggu tatami manager menetapkannya")}</p>
        {:else}
          <div class="mx-auto mb-5 w-12 h-12 rounded-full border-4 border-violet-400/30 border-t-violet-300 animate-spin"></div>
          <h2 id="approval-title" class="text-3xl font-black text-violet-100">{t("Menunggu persetujuan chief referee")}</h2>
        {/if}

        {#if teamMatchInfo?.is_team_match}
          <div class="mt-7 rounded-2xl border border-white/10 bg-[#14161c] p-4 text-left shadow-xl">
            <div class="flex items-center justify-between gap-2 flex-wrap pb-3 mb-3 border-b border-white/[0.08]">
              <div>
                <div class="text-[13px] leading-4 font-black text-white">{t("Atlet tiap partai")}</div>
              </div>
              <button
                type="button"
                onclick={handleAddBoutAction}
                class="h-10 px-3 rounded-lg bg-emerald-600/20 hover:bg-emerald-600/35 border border-emerald-500/40 text-emerald-300 text-[13px] leading-4 font-bold transition flex items-center gap-1.5"
              >
                <svg class="w-3.5 h-3.5" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2.5" d="M12 4v16m8-8H4"/></svg>
                <span>{t("Tambah partai")}</span>
              </button>
            </div>

            {#if teamMatchInfo.bouts.length === 0}
              <div class="py-6 text-center text-[13px] leading-4 text-zinc-400">
                {t("Belum ada partai.")}
              </div>
            {:else}
              <div class="flex flex-col gap-2">
                {#each teamMatchInfo.bouts as bout (bout.bout_id)}
                  {@const aoAssigned = !!bout.atlet2_nama && bout.atlet2_nama !== teamMatchInfo.team_ao_name}
                  {@const akaAssigned = !!bout.atlet1_nama && bout.atlet1_nama !== teamMatchInfo.team_aka_name}
                  <div class="rounded-xl border border-white/[0.08] bg-[#181a20] px-3 py-2.5 flex items-center gap-3 flex-wrap sm:flex-nowrap">
                    <span class="px-2 py-1 rounded-lg bg-white/[0.06] border border-white/10 font-black text-[13px] leading-4 text-amber-300 shrink-0">
                      P{bout.round}
                    </span>
                    <div class="flex-1 min-w-0 grid grid-cols-1 sm:grid-cols-2 gap-2 text-[13px] leading-4">
                      <div class="min-w-0 flex items-center gap-1.5">
                        <span class="px-1.5 py-0.5 rounded bg-blue-600 text-white font-black text-[13px] leading-4 shrink-0">AO</span>
                        <span class="truncate font-bold {aoAssigned ? 'text-white' : 'text-zinc-400 italic'}">
                          {bout.atlet2_nama || teamMatchInfo.team_ao_name}
                        </span>
                        {#if !aoAssigned}
                          <span class="text-[13px] leading-4 px-1 py-0 rounded bg-amber-500/15 text-amber-300 border border-amber-500/30 shrink-0">{t("Tim")}</span>
                        {/if}
                      </div>
                      <div class="min-w-0 flex items-center gap-1.5">
                        <span class="px-1.5 py-0.5 rounded bg-red-600 text-white font-black text-[13px] leading-4 shrink-0">AKA</span>
                        <span class="truncate font-bold {akaAssigned ? 'text-white' : 'text-zinc-400 italic'}">
                          {bout.atlet1_nama || teamMatchInfo.team_aka_name}
                        </span>
                        {#if !akaAssigned}
                          <span class="text-[13px] leading-4 px-1 py-0 rounded bg-amber-500/15 text-amber-300 border border-amber-500/30 shrink-0">{t("Tim")}</span>
                        {/if}
                      </div>
                    </div>
                    <div class="flex items-center gap-1.5 shrink-0 ml-auto">
                      <button
                        type="button"
                        onclick={() => openRosterModal(bout.bout_id)}
                        class="h-10 px-3 rounded-lg bg-white text-black hover:bg-zinc-200 font-bold text-[13px] leading-4 transition active:scale-95"
                      >
                        {t("Atur atlet")}
                      </button>
                      {#if !bout.selesai}
                        <button
                          type="button"
                          onclick={() => handleDeleteBoutAction(bout.bout_id)}
                          class="w-10 h-10 flex items-center justify-center rounded-lg text-zinc-400 hover:text-rose-400 hover:bg-rose-500/10 border border-white/[0.08] transition"
                          title={t("Hapus partai {round}", { round: bout.round })}
                          aria-label={t("Hapus partai {round}", { round: bout.round })}
                        >
                          <svg class="w-3.5 h-3.5" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12"/></svg>
                        </button>
                      {/if}
                    </div>
                  </div>
                {/each}
              </div>
            {/if}
          </div>
        {/if}
      </div>
    </div>
  </div>
{/if}

{#if licenseBlocked}
  <div
    class="fixed inset-0 z-[210] bg-black/85 backdrop-blur-xs flex items-center justify-center p-6"
    role="alertdialog"
    aria-modal="true"
    aria-labelledby="license-lock-title"
  >
    <div class="w-full max-w-md bg-[#161820] border border-amber-500/25 rounded-xl p-6 shadow-2xl">
      <div class="text-[13px] leading-4 font-bold text-amber-400">{t("Lisensi")}</div>
      <h2 id="license-lock-title" class="mt-2 text-lg font-black tracking-tight text-white uppercase">
        {lockedMessage(requiredModule).split(". ")[0]}
      </h2>
      {#if license.status?.message}
        <p class="mt-2 text-[13px] leading-4 font-medium text-zinc-300">{hostWords(license.status.message)}</p>
      {/if}
      <p class="mt-3 text-base font-semibold text-white">{t("Di laptop utama, buka Pengaturan lalu Lisensi")}</p>
      {#if isFestival && manualDiscipline}
        <button
          type="button"
          onclick={() => (manualDiscipline = manualDiscipline === "kata" ? "kumite" : "kata")}
          class="mt-4 h-10 px-3.5 bg-white/[0.04] text-zinc-200 border border-white/[0.1] font-semibold text-[13px] leading-4 rounded-xl"
        >
          {t("Ganti ke {name}", { name: manualDiscipline === "kata" ? t("Kumite") : t("Kata") })}
        </button>
      {/if}
    </div>
  </div>
{/if}

{#if restoredDraftAt}
  <div
    class="fixed top-3 left-1/2 -translate-x-1/2 z-[150] flex items-center gap-3 bg-[#181a20] border border-amber-400/30 rounded-xl pl-4 pr-2 py-2 shadow-2xl"
    role="status"
    aria-atomic="true"
  >
    <span class="w-2 h-2 rounded-full bg-amber-400 shrink-0" aria-hidden="true"></span>
    <span class="text-[13px] leading-4 font-semibold text-amber-200 whitespace-nowrap">
      {t("Skor dikembalikan dari jam {time}. Waktu dijeda.", { time: new Date(restoredDraftAt).toLocaleTimeString(locale(), { hour: "2-digit", minute: "2-digit", second: "2-digit" }) })}
    </span>
    <button
      type="button"
      onclick={() => (restoredDraftAt = null)}
      class="h-10 px-2.5 text-[13px] leading-4 font-semibold text-zinc-300 hover:text-white hover:bg-white/[0.08] rounded-lg transition-colors cursor-pointer"
    >
      {t("Tutup")}
    </button>
  </div>
{/if}

{#if claimStatus === "blocked"}
  <div
    class="fixed inset-0 z-[200] bg-black/80 backdrop-blur-xs flex items-center justify-center p-6"
    role="alertdialog"
    aria-modal="true"
    aria-labelledby="claim-title"
    aria-describedby="claim-desc"
  >
    <div class="w-full max-w-md bg-[#161820] border border-rose-500/20 rounded-xl p-6 shadow-2xl">
      <div class="text-[13px] leading-4 font-bold text-rose-400">{t("Tatami dipakai panel lain")}</div>
      <h2 id="claim-title" class="mt-2 text-lg font-black tracking-tight text-white uppercase">
        {t("Tatami {tatami} sekarang dikendalikan {who}", { tatami: activeTatami, who: claimHolderLabel })}
      </h2>
      <p id="claim-desc" class="mt-2 text-[13px] leading-4 font-medium text-zinc-300">
        {t("Partainya dibuka di panel lain")}{#if claimHolderSince}{t("{lead}pukul", { lead: " " })} <span class="font-mono tabular-nums">{formatClaimTime(claimHolderSince)}</span>{/if}{t(". Skor dan waktu di jendela ini tidak dikirim, dan hasilnya tidak bisa disimpan.")}
      </p>
      <p class="mt-1.5 text-[13px] leading-4 text-zinc-400">{t("Tutup jendela ini, atau ambil alih lagi.")}</p>
      {#if isFestival}
        <label class="mt-4 flex items-center gap-2 text-[13px] leading-4 text-zinc-400">
          {t("Pindah ke")}
          <select
            bind:value={activeTatami}
            class="bg-[#111216] border border-white/[0.08] text-white font-bold text-[13px] leading-4 rounded px-1.5 h-10 focus:outline-none focus:border-blue-500/40"
          >
            {#each [1, 2, 3, 4, 5, 6, 7, 8] as it}
              <option value={it}>{t("Tatami {number}", { number: it })}</option>
            {/each}
          </select>
        </label>
      {/if}
      <div class="mt-5 flex justify-end gap-2">
        {#if !confirmTakeover}
          <button
            type="button"
            onclick={() => (confirmTakeover = true)}
            disabled={isTakingOver}
            class="px-3.5 h-10 rounded-lg bg-rose-500/10 text-rose-400 border border-rose-500/20 hover:border-rose-500/40 hover:text-rose-300 text-[13px] leading-4 font-bold transition disabled:opacity-50"
          >
            {t("Ambil alih Tatami {number}", { number: activeTatami })}
          </button>
        {:else}
          <button
            type="button"
            onclick={() => (confirmTakeover = false)}
            disabled={isTakingOver}
            class="px-3 h-10 rounded-lg bg-white/[0.04] text-zinc-400 border border-white/[0.08] hover:text-white text-[13px] leading-4 font-bold transition disabled:opacity-50"
          >
            {t("Batal")}
          </button>
          <button
            type="button"
            onclick={takeOverTatami}
            disabled={isTakingOver}
            class="px-3.5 h-10 rounded-lg bg-rose-600 text-white hover:bg-rose-500 text-[13px] leading-4 font-bold transition disabled:opacity-50"
          >
            {isTakingOver ? t("Mengambil alih…") : t("Ya, ambil alih Tatami {number}", { number: activeTatami })}
          </button>
        {/if}
      </div>
    </div>
  </div>
{/if}

<!-- Video Review decisions for a corner's open request (as in Ambrilindo Local).
     The VR referee normally decides on the tablet; these are the operator's override. -->
{#snippet vrDecisionButtons(side: "aka" | "ao")}
  {@const asked = vrChallenges[side]?.points}
  <div class="flex items-center gap-1.5 shrink-0 flex-wrap font-mono">
    {#each [1, 2, 3] as pts}
      <button
        type="button"
        onclick={() => resolveVr(side, "accept", pts)}
        class="h-10 px-2.5 rounded-lg text-white text-[13px] leading-4 font-black transition active:scale-95 shadow-sm {asked === pts ? 'bg-emerald-500 ring-2 ring-emerald-200' : 'bg-emerald-700/70 hover:bg-emerald-600'}"
        title={t("Terima {pts} poin, kartu tetap ada. Skornya tetap kamu tambahkan sendiri.", { pts })}
      >
        {t("Terima {pts}{asked}", { pts, asked: asked === pts ? " (diminta)" : "" })}
      </button>
    {/each}
    <button
      type="button"
      onclick={() => resolveVr(side, "decline")}
      class="h-10 px-2.5 rounded-lg bg-rose-600 hover:bg-rose-500 text-white text-[13px] leading-4 font-bold transition active:scale-95 shadow-sm"
      title={t("Tolak, kartu VR hangus")}
    >
      {t("Tolak")}
    </button>
    <button
      type="button"
      onclick={() => resolveVr(side, "minai")}
      class="h-10 px-2.5 rounded-lg bg-amber-500 hover:bg-amber-400 text-black text-[13px] leading-4 font-bold transition active:scale-95 shadow-sm"
      title={t("Minai: tidak terlihat jelas, kartu tetap ada")}
    >
      {t("Minai")}
    </button>
    <button
      type="button"
      onclick={() => resolveVr(side, "cancel")}
      class="h-10 px-2 rounded-lg bg-white/10 hover:bg-white/20 text-zinc-300 text-[13px] leading-4 font-semibold transition active:scale-95"
      title={t("Batalkan permohonan")}
    >
      {t("Batal")}
    </button>
  </div>
{/snippet}

<!-- Shared by the kata and kumite timer rows -->
{#snippet timerPresetSelect()}
  <!-- Time preset; remembered per discipline for the next match -->
  <div class="relative inline-flex items-center">
    <select
      value={String(selectedPresetSeconds)}
      onchange={(e) => selectTimerPreset(Number(e.currentTarget.value))}
      class="h-10 pl-2.5 pr-6 py-0 bg-[#111216] border border-white/10 hover:border-white/20 text-zinc-200 text-[13px] font-bold leading-none rounded-lg outline-none cursor-pointer focus:border-[#5865f2] appearance-none"
      title={t("Lama waktu (diingat untuk partai berikutnya)")}
      aria-label={t("Lama waktu")}
    >
      {#each TIMER_PRESETS.includes(selectedPresetSeconds) ? TIMER_PRESETS : [...TIMER_PRESETS, selectedPresetSeconds].sort((a, b) => a - b) as preset}
        <option value={String(preset)} class="bg-[#181a20]">{formatPresetLabel(preset)}</option>
      {/each}
    </select>
    <svg class="w-3 h-3 text-zinc-400 pointer-events-none absolute right-2 top-1/2 -translate-y-1/2" fill="none" stroke="currentColor" viewBox="0 0 24 24" aria-hidden="true">
      <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2.2" d="M19 9l-7 7-7-7" />
    </svg>
  </div>
{/snippet}

{#snippet timerSettingsButton()}
  <!-- ⚙: alarms and arena bell. Its parent must be `relative`. -->
  <button
    type="button"
    onclick={() => (showTimerSettings = !showTimerSettings)}
    class="h-10 w-10 ml-auto shrink-0 flex items-center justify-center rounded-lg border transition {showTimerSettings ? 'bg-white/[0.08] border-white/20 text-white' : 'bg-[#1e2029] border-white/10 text-zinc-400 hover:text-white'}"
    title={t("Tampilan scoreboard, alarm, dan bel")}
    aria-label={t("Pengaturan scoreboard dan timer")}
    aria-expanded={showTimerSettings}
  >
    <svg class="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M10.325 4.317c.426-1.756 2.924-1.756 3.35 0a1.724 1.724 0 002.573 1.066c1.543-.94 3.31.826 2.37 2.37a1.724 1.724 0 001.065 2.572c1.756.426 1.756 2.924 0 3.35a1.724 1.724 0 00-1.066 2.573c.94 1.543-.826 3.31-2.37 2.37a1.724 1.724 0 00-2.572 1.065c-.426 1.756-2.924 1.756-3.35 0a1.724 1.724 0 00-2.573-1.066c-1.543.94-3.31-.826-2.37-2.37a1.724 1.724 0 00-1.065-2.572c-1.756-.426-1.756-2.924 0-3.35a1.724 1.724 0 001.066-2.573c-.94-1.543.826-3.31 2.37-2.37.996.608 2.296.07 2.572-1.065z"/><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M15 12a3 3 0 11-6 0 3 3 0 016 0z"/></svg>
  </button>

  {#if showTimerSettings}
    <!-- click outside closes -->
    <button type="button" class="fixed inset-0 z-30 cursor-default" aria-label={t("Tutup pengaturan timer")} onclick={() => (showTimerSettings = false)}></button>
    <div class="absolute right-0 top-full mt-2 z-40 w-[320px] bg-[#181a20] border border-white/10 rounded-xl p-3 shadow-2xl flex flex-col gap-3 text-[13px] leading-4">
      <div>
        <div class="text-[13px] leading-4 text-zinc-400 font-bold mb-1.5">{t("Tampilan scoreboard")}</div>
        <div class="flex gap-1.5" role="radiogroup" aria-label={t("Tampilan scoreboard")}>
          {#each [["stacked", t("Atas-bawah")], ["split", t("Kiri-kanan")]] as const as [layout, label] (layout)}
            <button
              type="button"
              role="radio"
              aria-checked={boardView.layout === layout}
              onclick={() => setBoardView({ layout })}
              class="flex-1 px-2 h-10 rounded border text-[13px] leading-4 font-bold transition {boardView.layout === layout ? 'bg-white text-black border-white' : 'bg-transparent border-white/10 text-zinc-400 hover:text-zinc-200'}"
            >
              {label}
            </button>
          {/each}
        </div>
      </div>
      <div>
        <div class="text-[13px] leading-4 text-zinc-400 font-bold mb-1.5">{t("Alarm")}</div>
        <div class="flex flex-wrap gap-1.5">
          <button
            type="button"
            onclick={() => { alarm30sEnabled = !alarm30sEnabled; broadcastLiveState(); }}
            class="px-2 h-10 rounded border text-[13px] leading-4 font-bold transition {alarm30sEnabled ? 'bg-amber-500/25 border-amber-500 text-amber-300' : 'bg-transparent border-white/10 text-zinc-400 hover:text-zinc-300'}"
            title={t("Alarm saat sisa 30 detik")}
          >
            {t("30 detik")}
          </button>
          <button
            type="button"
            onclick={() => { alarm15sEnabled = !alarm15sEnabled; broadcastLiveState(); }}
            class="px-2 h-10 rounded border text-[13px] leading-4 font-bold transition {alarm15sEnabled ? 'bg-amber-500/25 border-amber-500 text-amber-300' : 'bg-transparent border-white/10 text-zinc-400 hover:text-zinc-300'}"
            title={t("Alarm saat sisa 15 detik")}
          >
            {t("15 detik")}
          </button>
          <button
            type="button"
            onclick={() => { alarm0sEnabled = !alarm0sEnabled; broadcastLiveState(); }}
            class="px-2 h-10 rounded border text-[13px] leading-4 font-bold transition {alarm0sEnabled ? 'bg-red-500/25 border-red-500 text-red-300' : 'bg-transparent border-white/10 text-zinc-400 hover:text-zinc-300'}"
            title={t("Bunyi saat waktu habis")}
          >
            {t("Waktu habis")}
          </button>
        </div>
      </div>
      {#if isKata}
        <div>
          <div class="text-[13px] leading-4 text-zinc-400 font-bold mb-1.5">{t("Jumlah juri kata")}</div>
          <div class="flex gap-1.5" role="radiogroup" aria-label={t("Jumlah juri kata")}>
            {#each KATA_JUDGE_OPTIONS as n (n)}
              <button
                type="button"
                role="radio"
                aria-checked={kataJudgeCount === n}
                onclick={() => setKataJudgeCount(n)}
                class="flex-1 px-2 h-10 rounded border text-[13px] leading-4 font-bold transition {kataJudgeCount === n ? 'bg-white text-black border-white' : 'bg-transparent border-white/10 text-zinc-400 hover:text-zinc-200'}"
              >
                {t("{n} juri", { n })}
              </button>
            {/each}
          </div>
        </div>
      {/if}
      <button
        type="button"
        onclick={triggerManualBuzzer}
        class="self-start px-2.5 h-10 bg-amber-500/20 hover:bg-amber-500/30 border border-amber-500/40 text-amber-300 rounded font-bold transition active:scale-95"
        title={t("Bel")}
      >
        {t("Bunyikan bel")}
      </button>
      {#if !isKata}
        <!-- Judge sticks (mouse → keys a–x), scored on this laptop -->
        <div class="pt-3 border-t border-white/10">
          <button
            type="button"
            role="switch"
            aria-checked={mouseMode}
            onclick={() => setMouseMode(!mouseMode)}
            class="w-full flex items-center justify-between gap-2 text-left"
            title={t("Skor dari stick 4 juri (tombol a–x)")}
          >
            <span class="text-[13px] leading-4 font-bold text-zinc-200">{t("Skor dari stick juri")}</span>
            <span class="relative w-9 h-5 rounded-full transition {mouseMode ? 'bg-emerald-500' : 'bg-white/15'}">
              <span class="absolute top-0.5 left-0.5 w-4 h-4 rounded-full bg-white shadow transition-transform {mouseMode ? 'translate-x-4' : ''}"></span>
            </span>
          </button>
        </div>
      {/if}
    </div>
  {/if}
{/snippet}

<!-- Corner card extras: team score (kumite beregu) and medical time (1, 2, 3 min) -->
{#snippet cornerExtras(side: "aka" | "ao")}
  {@const team = teamMatchInfo?.is_team_match ? teamMatchInfo : null}
  {@const medisActive = prepCountdown?.kind === "medis" && prepCountdown.side === side}
  {@const corner = side === "aka" ? "AKA" : "AO"}
  <div class="flex flex-col gap-2">
    {#if team}
      {@const logo = side === "aka" ? team.team_aka_logo : team.team_ao_logo}
      <div
        class="min-w-0 flex items-center gap-2 rounded-lg border px-2.5 py-1 {side === 'aka' ? 'flex-row-reverse bg-red-950/40 border-red-500/40' : 'bg-blue-950/40 border-blue-500/40'}"
        title={t("Skor tim: partai menang · poin")}
      >
        {#if logo && logoMap[logo]}
          <img src={logoMap[logo]} alt={t("Logo tim")} class="w-6 h-6 object-contain rounded shrink-0 bg-black/40 p-0.5" />
        {/if}
        <div class="flex-1 min-w-0 {side === 'aka' ? 'text-right' : ''}">
          <div class="text-[13px] leading-4 font-bold {side === 'aka' ? 'text-red-400' : 'text-blue-400'}">{t("Tim {name}", { name: side === "aka" ? "AKA" : "AO" })}</div>
          <div class="text-[13px] leading-4 font-black text-white truncate">{side === "aka" ? team.team_aka_name : team.team_ao_name}</div>
        </div>
        <div class="font-mono leading-none {side === 'aka' ? 'text-left' : 'text-right'}">
          <div class="text-xl font-black {side === 'aka' ? 'text-red-400' : 'text-blue-400'}">{side === "aka" ? team.team_aka_score : team.team_ao_score}</div>
          <div class="text-[13px] leading-4 font-bold text-zinc-400">{t("{n} poin", { n: side === "aka" ? team.team_aka_points : team.team_ao_points })}</div>
        </div>
      </div>
    {/if}
    <!-- Same controls as the waiting timer: a preset starts it, pressing it again stops it -->
    <div class="rounded-lg bg-[#111216] border border-white/10 px-2.5 {team ? "py-0.5" : "py-1.5"} flex items-center gap-1.5 text-[13px] leading-4" role="group" aria-label={t("Waktu medis {corner}", { corner })}>
      <div class="flex items-center gap-1 text-[13px] leading-4 font-bold text-zinc-400 shrink-0 mr-0.5">
        <svg class="w-3.5 h-3.5 text-emerald-400 shrink-0" fill="currentColor" viewBox="0 0 24 24" aria-hidden="true"><path d="M9 3h6v6h6v6h-6v6H9v-6H3V9h6z"/></svg>
        <span>{t("Medis")}</span>
      </div>
      <div class="flex-1 grid grid-cols-3 gap-1">
        {#each MEDICAL_TIMER_PRESETS as preset (preset.durationMs)}
          {@const isSelected = medisActive && prepCountdown?.durationMs === preset.durationMs}
          <button
            type="button"
            onclick={() => togglePresetCountdown("medis", side, preset.durationMs)}
            aria-pressed={isSelected}
            class="h-9 rounded-md text-[13px] leading-4 font-bold tabular-nums transition active:scale-95 cursor-pointer border {isSelected
              ? (side === 'aka' ? 'bg-red-600 border-red-400 text-white font-black' : 'bg-blue-600 border-blue-400 text-white font-black')
              : 'bg-[#1a1c22] hover:bg-[#252830] border-white/10 text-zinc-300 hover:text-white'}"
            title={isSelected ? t("Hentikan waktu medis {corner}", { corner }) : t("Mulai waktu medis {minutes} menit untuk {corner}", { minutes: preset.minutes, corner })}
          >
            {t("{n} menit", { n: preset.minutes })}
          </button>
        {/each}
      </div>
      {#if medisActive}
        <button
          type="button"
          onclick={() => stopPrepCountdown()}
          class="h-9 px-2 rounded-md bg-white/12 hover:bg-white/20 border border-white/25 text-white text-[13px] leading-4 font-black tabular-nums transition flex items-center gap-1 shrink-0 cursor-pointer"
          title={t("Hentikan dan tutup waktu medis {corner}", { corner })}
        >
          <span>{prepRemainingMs > 0 ? formatMinutesSeconds(prepRemainingMs) : t("Habis")}</span>
          <span class="opacity-80">✕</span>
        </button>
      {/if}
    </div>
  </div>
{/snippet}

<!-- Hantei without sticks: how many flags went up (AO left, AKA right, like the pods) -->
{#snippet hanteiFlagsBar()}
  <div class="w-full rounded-lg bg-[#111216] border border-indigo-400/40 px-2 py-1.5 flex flex-col gap-1.5 font-mono shrink-0">
    <div class="flex items-center gap-1.5" role="group" aria-label={t("Jumlah bendera juri")}>
      <span class="text-[13px] leading-4 font-black text-blue-300 shrink-0" aria-hidden="true">AO</span>
      <div class="flex-1 grid grid-cols-5 gap-1.5">
        {#each HANTEI_SPLITS as split (split.ao)}
          {@const isSelected = hanteiResult?.ao === split.ao && hanteiResult?.aka === split.aka}
          <button
            type="button"
            onclick={() => pickHanteiFlags(split.aka, split.ao)}
            aria-pressed={isSelected}
            aria-label={t("Bendera AO {ao}, AKA {aka}", { ao: split.ao, aka: split.aka })}
            title={isSelected ? t("Batalkan bendera ini") : split.ao === split.aka ? t("Seri 2–2: wasit yang memilih") : t("{corner} menang {a}–{b}", { corner: split.ao > split.aka ? "AO" : "AKA", a: Math.max(split.ao, split.aka), b: Math.min(split.ao, split.aka) })}
            class="h-11 rounded-md flex flex-col items-center justify-center gap-1 transition active:scale-95 cursor-pointer border {isSelected
              ? 'bg-white border-white text-[#0d0f12]'
              : 'bg-[#1a1c22] hover:bg-[#252830] border-white/10 text-zinc-200 hover:text-white'}"
          >
            <span class="flex gap-0.5" aria-hidden="true">
              {#each { length: HANTEI_JUDGES } as _, i (i)}
                <span class="w-2 h-2.5 rounded-[1px] {i < split.ao ? 'bg-blue-500' : 'bg-red-500'}"></span>
              {/each}
            </span>
            <span class="text-[13px] font-black tabular-nums leading-none">{split.ao}–{split.aka}</span>
          </button>
        {/each}
      </div>
      <span class="text-[13px] leading-4 font-black text-red-300 shrink-0" aria-hidden="true">AKA</span>
    </div>
    {#if hanteiTied}
      <div class="flex items-center gap-1.5" role="group" aria-label={t("Pilihan wasit")}>
        <span class="text-[13px] font-black text-amber-300 leading-tight shrink-0" role="status">{t("Seri 2–2")}<br />{t("Pilihan wasit")}</span>
        {#each [{ winner: "2", name: "AO" }, { winner: "1", name: "AKA" }] as const as choice (choice.winner)}
          {@const isSelected = matchWinner === choice.winner}
          <button
            type="button"
            onclick={() => pickHanteiReferee(choice.winner)}
            aria-pressed={isSelected}
            title={isSelected ? t("Batalkan pilihan wasit") : t("Wasit memilih {name}", { name: choice.name })}
            class="flex-1 h-11 rounded-md text-sm font-black transition active:scale-95 cursor-pointer border-2 {choice.name === 'AKA'
              ? isSelected ? 'bg-red-600 border-white text-white' : 'bg-red-600/20 hover:bg-red-600/40 border-red-500 text-red-100'
              : isSelected ? 'bg-blue-600 border-white text-white' : 'bg-blue-600/20 hover:bg-blue-600/40 border-blue-500 text-blue-100'}"
          >
            {isSelected ? "✓ " : ""}{choice.name}
          </button>
        {/each}
      </div>
    {/if}
  </div>
{/snippet}

<!-- Neutral waiting timer (1, 1.5, 2, 2.5, 3 min — strictly monochrome, no color accents) -->
{#snippet waitingTimerBar()}
  {@const waitingActive = prepCountdown?.kind === "waiting"}
  <div class="w-full rounded-lg bg-[#111216] border border-white/10 px-2.5 py-1.5 flex items-center gap-1.5 text-[13px] leading-4 shrink-0">
    <div class="flex items-center gap-1 text-[13px] leading-4 font-bold text-zinc-400 shrink-0 mr-0.5">
      <svg class="w-3.5 h-3.5 text-zinc-400 shrink-0" fill="none" stroke="currentColor" viewBox="0 0 24 24" aria-hidden="true">
        <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M12 8v4l3 3m6-3a9 9 0 11-18 0 9 9 0 0118 0z" />
      </svg>
      <span>{t("Tunggu")}</span>
    </div>
    <div class="flex-1 grid grid-cols-5 gap-1">
      {#each WAITING_TIMER_PRESETS as preset (preset.durationMs)}
        {@const isSelected = waitingActive && prepCountdown?.durationMs === preset.durationMs}
        <button
          type="button"
          onclick={() => togglePresetCountdown("waiting", "neutral", preset.durationMs)}
          aria-pressed={isSelected}
          class="h-9 rounded-md text-[13px] leading-4 font-bold tabular-nums transition active:scale-95 cursor-pointer border {isSelected
            ? 'bg-white text-[#0d0f12] border-white font-black shadow-xs'
            : 'bg-[#1a1c22] hover:bg-[#252830] border-white/10 text-zinc-300 hover:text-white'}"
          title={isSelected ? t("Hentikan waktu tunggu {minutes} menit", { minutes: preset.minutes }) : t("Mulai waktu tunggu {minutes} menit", { minutes: preset.minutes })}
        >
          {t("{minutes} mnt", { minutes: String(preset.minutes).replace(".", language() === "id" ? "," : ".") })}
        </button>
      {/each}
    </div>
    {#if waitingActive}
      <button
        type="button"
        onclick={() => stopPrepCountdown()}
        class="h-9 px-2 rounded-md bg-white/12 hover:bg-white/20 border border-white/25 text-white text-[13px] leading-4 font-black tabular-nums transition flex items-center gap-1 shrink-0 cursor-pointer"
        title={t("Hentikan dan tutup waktu tunggu")}
      >
        <span>{prepRemainingMs > 0 ? formatMinutesSeconds(prepRemainingMs) : t("Habis")}</span>
        <span class="opacity-80">✕</span>
      </button>
    {/if}
  </div>
{/snippet}

<!-- Main Cockpit Container (Discord Palette: #0d0f12 deep background) -->
<div class="h-full flex flex-col bg-[#0d0f12] text-zinc-100 overflow-hidden font-sans select-none p-3">
  <!-- Top Cockpit Header Bar (Discord Card #181a20, Border #2b2d31) -->
  <div class="cockpit-page-header flex items-center justify-between flex-wrap gap-x-3 gap-y-1.5 p-3 bg-[#181a20] border border-[#2b2d31] rounded-xl shadow-lg mb-3 shrink-0">
    <div class="flex items-center space-x-2">
      <PortalExitButton title={t("Keluar dari panel skor?")} warning={t("Skor dan hasil yang belum disimpan akan hilang.")} />
      <!-- Save & Exit Button -->
      <button
        type="button"
        onclick={() => handleSaveAndExit()}
        disabled={isSaving || (!!teamMatchInfo?.is_team_match && teamMatchInfo.bouts.length === 0)}
        title={teamMatchInfo?.is_team_match && teamMatchInfo.bouts.length === 0 ? t("Tambahkan partai (+) atau tekan Selesaikan beregu") : ""}
        class="px-4 h-9 bg-emerald-700 hover:bg-emerald-600 text-white text-[13px] leading-4 font-bold rounded-lg transition flex items-center space-x-1.5 shadow-sm active:scale-95 disabled:opacity-50"
      >
        <svg class="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
          <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M8 7H5a2 2 0 00-2 2v9a2 2 0 002 2h14a2 2 0 002-2V9a2 2 0 00-2-2h-3m-1 4l-3 3m0 0l-3-3m3 3V4" />
        </svg>
        <span>{isSaving ? t("Menyimpan…") : teamMatchInfo?.is_team_match ? (teamMatchInfo.bouts.length === 0 ? t("Belum ada partai") : t("Simpan partai {no}", { no: teamMatchInfo.bouts.find((b) => b.bout_id === match.id)?.round ?? match.urutan ?? 1 })) : t("Simpan dan tutup")}</span>
      </button>

      {#if canLoadNextMatch}
        {@const readyForNext = isCurrentMatchFinishedForNext || (!teamMatchInfo?.is_team_match && !!detectedScreenWinner)}
        <button
          type="button"
          onclick={handleOpenLoadNextMatch}
          disabled={isSaving || isSwitchingMatch}
          title={readyForNext ? t("Lihat lalu buka partai berikutnya") : t("Partai ini belum selesai")}
          class="px-3.5 h-9 text-[13px] leading-4 font-bold rounded-lg transition flex items-center space-x-1.5 shadow-sm active:scale-95 disabled:opacity-50 cursor-pointer {readyForNext
            ? 'bg-white hover:bg-zinc-200 text-black'
            : 'bg-[#2b2d31] hover:bg-[#363940] border border-white/10 text-zinc-200 hover:text-white'}"
        >
          <span>{isSwitchingMatch ? t("Memuat…") : t("Partai berikutnya")}</span>
          <svg class="w-3.5 h-3.5" fill="none" stroke="currentColor" viewBox="0 0 24 24" stroke-width="2.2">
            <path stroke-linecap="round" stroke-linejoin="round" d="M13 7l5 5m0 0l-5 5m5-5H6" />
          </svg>
        </button>
      {/if}

      <!-- Reset Option Button -->
      <button
        type="button"
        onclick={confirmResetAllMatchData}
        class="px-3.5 h-9 bg-[#2b2d31] hover:bg-rose-600/80 border border-white/10 hover:border-rose-500/50 text-zinc-300 hover:text-white text-[13px] leading-4 font-bold rounded-lg transition flex items-center space-x-1.5 shadow-sm active:scale-95"
        title={t("Kosongkan skor, pelanggaran, dan waktu partai ini")}
      >
        <svg class="w-3.5 h-3.5" fill="none" stroke="currentColor" viewBox="0 0 24 24">
          <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M4 4v5h.582m15.356 2A8.001 8.001 0 004.582 9m0 0H9m11 11v-5h-.581m0 0a8.003 8.003 0 01-15.357-2m15.357 2H15" />
        </svg>
        <span>{teamMatchInfo?.is_team_match ? t("Reset partai ini") : t("Reset partai")}</span>
      </button>

      {#if teamMatchInfo?.is_team_match}
        <button
          type="button"
          onclick={() => { resetTeamError = ""; isResetTeamModalOpen = true; }}
          class="px-3.5 h-9 bg-[#2b2d31] hover:bg-rose-700 border border-rose-500/40 hover:border-rose-400 text-rose-300 hover:text-white text-[13px] leading-4 font-bold rounded-lg transition flex items-center space-x-1.5 shadow-sm active:scale-95"
          title={t("Kosongkan semua partai beregu ini dan batalkan hasil beregu")}
        >
          <svg class="w-3.5 h-3.5" fill="none" stroke="currentColor" viewBox="0 0 24 24" aria-hidden="true">
            <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M12 9v4m0 4h.01M10.3 3.9L1.8 18a2 2 0 001.7 3h17a2 2 0 001.7-3L13.7 3.9a2 2 0 00-3.4 0z" />
          </svg>
          <span>{t("Reset semua partai")}</span>
        </button>
        <button
          type="button"
          onclick={openFinishTeamModal}
          class="px-3.5 h-9 bg-gradient-to-r from-amber-500 to-amber-600 hover:from-amber-400 hover:to-amber-500 text-slate-950 text-[13px] leading-4 font-black rounded-lg transition shadow-md flex items-center gap-1.5 active:scale-95"
        >
          <svg class="w-3.5 h-3.5" fill="currentColor" viewBox="0 0 20 20"><path d="M10 2a1 1 0 011 1v1h3a1 1 0 011 1v2a3 3 0 01-3 3h-1.1a4.99 4.99 0 01-1.9 3.1V15h2a1 1 0 110 2H8a1 1 0 110-2h2v-1.9A4.99 4.99 0 018.1 10H7a3 3 0 01-3-3V5a1 1 0 011-1h3V3a1 1 0 011-1z" /></svg>
          <span>{t("Selesaikan beregu")}</span>
        </button>
      {/if}
    </div>

    <!-- Match Identity Badge (Discipline locked automatically, toggleable for festival) -->
    <div class="min-h-[27px] flex items-center space-x-2 text-[13px] leading-4">
      {#if isFestival}
        <div class="flex items-center bg-[#111216] border border-white/10 rounded-lg p-0.5">
          <button
            type="button"
            onclick={() => { manualDiscipline = "kumite"; broadcastLiveState(); }}
            class="px-2 h-9 rounded text-[13px] leading-4 font-bold transition {!isKata ? 'bg-blue-600 text-white shadow-xs' : 'text-zinc-400 hover:text-white'}"
          >
            KUMITE
          </button>
          <button
            type="button"
            onclick={() => { manualDiscipline = "kata"; broadcastLiveState(); }}
            class="px-2 h-9 rounded text-[13px] leading-4 font-bold transition {isKata ? 'bg-amber-500 text-slate-950 shadow-xs' : 'text-zinc-400 hover:text-white'}"
          >
            KATA
          </button>
        </div>
      {:else}
        <span class="px-2.5 py-0.5 rounded font-black uppercase {isKata ? 'bg-amber-500/20 text-amber-400 border border-amber-500/30' : 'bg-blue-500/20 text-blue-400 border border-blue-500/30'}">
          {isKata ? "KATA" : "KUMITE"}
        </span>
      {/if}
      <span class="text-zinc-200 font-bold uppercase truncate max-w-[320px]">
        {baganName || t("Nomor tanding", { ctx: "satu" })}
      </span>
      <span class="text-zinc-400">•</span>
      <span class="text-zinc-300 font-semibold">{t("Partai {no}", { no: match.urutan || 1 })}</span>
      <span class="text-zinc-400">•</span>
      <span class="text-zinc-400">
        {roundLabel}
      </span>
      <span class="text-zinc-400">•</span>
      {#if isFestival}
        <div class="flex items-center space-x-1">
          <span class="text-zinc-400 text-[13px] leading-4">{t("Tatami:")}</span>
          <select
            bind:value={activeTatami}
            onchange={() => broadcastLiveState()}
            class="bg-[#111216] border border-amber-500/40 text-amber-300 font-bold text-[13px] leading-4 rounded px-1.5 h-9 focus:outline-none"
          >
            {#each [1, 2, 3, 4, 5, 6, 7, 8] as it}
              <option value={it}>{t("Tatami {number}", { number: it })}</option>
            {/each}
          </select>
        </div>
      {:else}
        <span class="text-amber-400 font-bold">{t("Tatami {number}", { number: activeTatami })}</span>
      {/if}
    </div>

    <!-- Active & Server Status Indicator (Clickable Server Control Modal) -->
    <div class="flex items-center space-x-2.5">
      <ControlPanelHistoryDropdown
        bind:open={showHistoryDropdown}
        bind:activeTab={historyTab}
        {adminHistory}
        {stickHistory}
        {isKata}
        {mouseMode}
        onClearAdminHistory={handleClearAdminHistory}
      />
      <button
        type="button"
        onclick={() => {
          if (typeof window !== "undefined") {
            window.open(withHostParam(`/scoreboard?tatami=${activeTatami}`), `scoreboard_tatami_${activeTatami}`);
          }
        }}
        class="px-2.5 h-9 bg-cyan-600/30 hover:bg-cyan-600/50 border border-cyan-500/40 text-cyan-300 hover:text-white text-[13px] leading-4 font-bold rounded-lg transition flex items-center space-x-1.5 shadow-xs active:scale-95"
        title={t("Buka scoreboard Tatami {number} di jendela baru", { number: activeTatami })}
      >
        <svg class="w-3.5 h-3.5" fill="none" stroke="currentColor" viewBox="0 0 24 24">
          <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M9.75 17L9 20l-1 1h8l-1-1-.75-3M3 13h18M5 17h14a2 2 0 002-2V5a2 2 0 00-2-2H5a2 2 0 00-2 2v10a2 2 0 002 2z"/>
        </svg>
        <span>{t("Scoreboard T{number}", { number: activeTatami })}</span>
      </button>
      {#if boardView.layout === "split"}
        {@const [leftSide, rightSide] = boardSides(boardView)}
        <!-- Shows the corners as they stand on the TV now; a click swaps them -->
        <button
          type="button"
          onclick={(e) => {
            // blur: space must keep starting the timer, not swap again
            e.currentTarget.blur();
            setBoardView({ swapped: !boardView.swapped });
          }}
          disabled={boardView.solo !== null}
          class="px-2 h-9 bg-[#2b2d31] hover:bg-[#363940] border border-white/10 text-zinc-200 hover:text-white text-[13px] leading-4 font-bold rounded-lg transition flex items-center gap-1.5 active:scale-95 disabled:opacity-40 disabled:pointer-events-none"
          title={t("Tukar sisi kiri dan kanan di scoreboard")}
          aria-label={t("Tukar sisi scoreboard. Sekarang {left} di kiri, {right} di kanan", { left: leftSide.toUpperCase(), right: rightSide.toUpperCase() })}
        >
          <span class="px-1.5 rounded text-[13px] leading-4 font-black text-white {leftSide === 'aka' ? 'bg-red-600' : 'bg-blue-600'}">{leftSide.toUpperCase()}</span>
          <svg class="w-3.5 h-3.5" fill="none" stroke="currentColor" viewBox="0 0 24 24" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2.2" d="M8 7h12m0 0l-4-4m4 4l-4 4M16 17H4m0 0l4 4m-4-4l4-4"/></svg>
          <span class="px-1.5 rounded text-[13px] leading-4 font-black text-white {rightSide === 'aka' ? 'bg-red-600' : 'bg-blue-600'}">{rightSide.toUpperCase()}</span>
        </button>
      {/if}
      <!-- Solo: only one corner on the board (usually kata). Back to both on the next match. -->
      <div class="flex items-center gap-0.5 p-0.5 bg-[#111216] border border-white/10 rounded-lg" role="radiogroup" aria-label={t("Sudut yang tampil di scoreboard")}>
        {#each [null, ...boardSides(boardView)] as (BoardSide | null)[] as solo (solo)}
          {@const isOn = boardView.solo === solo}
          <button
            type="button"
            role="radio"
            aria-checked={isOn}
            onclick={(e) => {
              // blur: space must keep starting the timer
              e.currentTarget.blur();
              if (!isOn) setBoardView({ solo });
            }}
            class="h-9 px-2.5 rounded-md text-[13px] leading-4 font-bold whitespace-nowrap transition active:scale-95 {isOn
              ? solo === 'aka' ? 'bg-red-600 text-white' : solo === 'ao' ? 'bg-blue-600 text-white' : 'bg-white text-black'
              : 'text-zinc-400 hover:text-white hover:bg-white/[0.08]'}"
            title={solo ? t("Tampilkan {corner} saja di scoreboard", { corner: solo.toUpperCase() }) : t("Tampilkan AO dan AKA di scoreboard")}
          >
            {solo ? t("{corner} saja", { corner: solo.toUpperCase() }) : t("Dua sisi")}
          </button>
        {/each}
      </div>
      <ServerStatusBadge bind:open={isDevicesOpen} small />
    </div>
  </div>

  {#if panelNotice}
    <div
      class="rounded-xl border border-amber-500/60 bg-amber-950/70 px-3.5 py-2 mb-3 flex items-center justify-between gap-3 text-[13px] leading-4 text-amber-200 shrink-0"
      role="alert"
    >
      <span class="font-bold">{panelNotice}</span>
      <button
        type="button"
        onclick={() => (panelNotice = "")}
        class="px-2 h-10 rounded bg-amber-500/20 hover:bg-amber-500/30 text-amber-100 font-bold"
      >
        {t("Tutup")}
      </button>
    </div>
  {/if}

  <!-- ==================== VIDEO REVIEW (VR) REQUESTS (one row per corner) ==================== -->
  {#each ["ao", "aka"] as const as vrSide (vrSide)}
    {@const ch = vrChallenges[vrSide]}
    {#if ch}
      <div class="rounded-xl border p-3 flex items-center justify-between gap-4 shadow-lg shrink-0 mb-3 {ch.status === 'accepted' ? 'bg-emerald-950/80 border-emerald-500 text-emerald-200' : ch.status === 'rejected' ? 'bg-rose-950/80 border-rose-500 text-rose-200' : ch.status === 'minai' ? 'bg-amber-950/70 border-amber-500 text-amber-100' : (vrSide === 'aka' ? 'bg-red-950/80 border-red-500 text-white' : 'bg-blue-950/80 border-blue-500 text-white')}">
        <div class="flex items-center gap-3 min-w-0">
          <span class="w-3.5 h-3.5 rounded-full {vrSide === 'aka' ? 'bg-red-500' : 'bg-blue-500'} {ch.status === 'in_progress' ? 'animate-ping' : ''} shrink-0"></span>
          <div class="min-w-0">
            <div class="flex items-center gap-2">
              <span class="px-2 py-0.5 rounded text-[13px] leading-4 font-black {vrSide === 'aka' ? 'bg-red-600 text-white' : 'bg-blue-600 text-white'}">
                {t("Video review {corner}", { corner: vrSide.toUpperCase() })}
              </span>
              {#if ch.status === 'in_progress' && ch.reason}
                <span class="text-[13px] leading-4 font-black truncate">{t("Diminta: {reason}", { reason: ch.reason })}</span>
              {/if}
            </div>
            <span class="text-[13px] leading-4 opacity-90 block mt-0.5">
              {#if ch.status === 'in_progress'}
                {t("Tunggu keputusan wasit VR, atau putuskan di sini. Waktunya tidak berhenti sendiri.")}
              {:else if ch.status === 'accepted'}
                {t("Diterima{note}, kartu tetap ada", { note: ch.points ? ` ${t("{n} poin. Tambahkan skor {corner} sendiri", { n: ch.points, corner: vrSide.toUpperCase() })}` : "" })}
              {:else if ch.status === 'minai'}
                {t("Minai: tidak terlihat jelas, kartu tetap ada")}
              {:else}
                {t("Ditolak, kartu hangus")}
              {/if}
            </span>
          </div>
        </div>

        {#if ch.status === 'in_progress'}
          {@render vrDecisionButtons(vrSide)}
        {/if}
      </div>
    {/if}
  {/each}

  <!-- ==================== TEAM KUMITE (KUMITE BEREGU): bout bar ==================== -->
  {#if teamMatchInfo && teamMatchInfo.is_team_match}
    <div class="flex items-center gap-2 overflow-x-auto mb-1.5 shrink-0 scrollbar-thin">
      {#if teamMatchInfo.bouts.length === 0}
        <span class="shrink-0 px-3 py-1.5 rounded-xl border border-amber-500/40 bg-amber-500/10 text-amber-300 text-[13px] leading-4 font-bold">
          {t("Belum ada partai")}
        </span>
      {/if}
      {#each teamMatchInfo.bouts as bout, bIdx}
        {@const isCurrent = bout.bout_id === match.id}
        {@const isLast = bIdx === teamMatchInfo.bouts.length - 1}
        <div class="shrink-0 flex items-center rounded-xl border transition {isCurrent ? 'bg-amber-500/20 border-amber-400 shadow-md shadow-amber-500/20' : 'bg-[#181a20] border-white/10 hover:border-white/20'}">
          <button
            type="button"
            onclick={() => handleSwitchBoutAction(bout.bout_id)}
            class="pl-3 {isCurrent ? 'pr-1.5' : 'pr-3'} h-9 text-[13px] leading-4 font-bold flex items-center gap-2 {isCurrent ? 'text-amber-300' : 'text-zinc-300 hover:text-white'}"
          >
            <span>{t("Partai {no}", { no: bout.round })}</span>
            {#if bout.selesai}
              {#if bout.pemenang === '1'}
                <span class="px-1.5 py-0.5 rounded bg-red-600 text-white text-[13px] leading-4 font-black">{t("AKA ({a}-{b})", { a: bout.score1 || 0, b: bout.score2 || 0 })}</span>
              {:else if bout.pemenang === '2'}
                <span class="px-1.5 py-0.5 rounded bg-blue-600 text-white text-[13px] leading-4 font-black">{t("AO ({a}-{b})", { a: bout.score1 || 0, b: bout.score2 || 0 })}</span>
              {:else if bout.pemenang === '3'}
                <span class="px-1.5 py-0.5 rounded bg-amber-500 text-black text-[13px] leading-4 font-black">{t("SERI ({a}-{b})", { a: bout.score1 || 0, b: bout.score2 || 0 })}</span>
              {:else}
                <span class="px-1.5 py-0.5 rounded bg-zinc-700 text-zinc-200 text-[13px] leading-4">{t("Selesai")}</span>
              {/if}
            {:else}
              <span class="px-1.5 py-0.5 rounded bg-white/5 text-zinc-400 text-[13px] leading-4">{t("Belum", { ctx: "jadwal" })}</span>
            {/if}
          </button>
          {#if isCurrent}
            <!-- Atur atlet partai ini -->
            <button
              type="button"
              onclick={() => openRosterModal(bout.bout_id)}
              class="mr-1.5 w-9 h-9 flex items-center justify-center rounded-lg text-amber-300 hover:text-white hover:bg-amber-500/30 transition"
              title={t("Pilih atlet partai {no}", { no: bout.round })}
              aria-label={t("Pilih atlet partai {no}", { no: bout.round })}
            >
              <svg class="w-3.5 h-3.5" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M15.232 5.232l3.536 3.536m-2.036-5.036a2.5 2.5 0 113.536 3.536L6.5 21.036H3v-3.572L16.732 3.732z"/></svg>
            </button>
          {/if}
        </div>
        {#if isLast && !bout.selesai}
          <button
            type="button"
            onclick={() => handleDeleteBoutAction(bout.bout_id)}
            class="shrink-0 w-9 h-9 flex items-center justify-center text-zinc-400 hover:text-red-400 hover:bg-red-500/10 rounded-lg transition"
            title={t("Hapus partai {round}", { round: bout.round })}
            aria-label={t("Hapus partai {round}", { round: bout.round })}
          >
            <svg class="w-3.5 h-3.5" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12"/></svg>
          </button>
        {/if}
      {/each}
      <button
        type="button"
        onclick={handleAddBoutAction}
        class="shrink-0 w-9 h-9 flex items-center justify-center text-emerald-400 hover:text-white hover:bg-emerald-600/30 border border-emerald-500/30 rounded-lg transition"
        title={t("Tambah partai penentu bila seri")}
        aria-label={t("Tambah partai")}
      >
        <svg class="w-3.5 h-3.5" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2.5" d="M12 4v16m8-8H4"/></svg>
      </button>

      {#if teamOutcome}
        <button
          type="button"
          onclick={() => toggleTeamResultBanner()}
          class="ml-auto shrink-0 px-3 h-9 rounded-xl border text-[13px] leading-4 font-black transition flex items-center gap-1.5 {showTeamResultBanner
            ? 'bg-amber-400 border-amber-200 text-black shadow-md shadow-amber-500/30'
            : teamOutcome.isExhausted
              ? 'bg-amber-500/20 border-amber-400/70 text-amber-200 hover:bg-amber-500/30'
              : 'bg-[#181a20] border-white/10 text-zinc-400 hover:text-white hover:border-white/25'}"
          title={t("Hasil tim di scoreboard")}
        >
          <svg class="w-3.5 h-3.5" fill="currentColor" viewBox="0 0 20 20"><path d="M10 2a1 1 0 011 1v1h3a1 1 0 011 1v2a3 3 0 01-3 3h-1.1a4.99 4.99 0 01-1.9 3.1V15h2a1 1 0 110 2H8a1 1 0 110-2h2v-1.9A4.99 4.99 0 018.1 10H7a3 3 0 01-3-3V5a1 1 0 011-1h3V3a1 1 0 011-1z" /></svg>
          <span>
            {#if showTeamResultBanner}
              {t("Tutup hasil tim")}
            {:else if teamOutcome.isExhausted}
              {teamOutcome.winner === "1" ? t("Tampilkan hasil tim: AKA") : teamOutcome.winner === "2" ? t("Tampilkan hasil tim: AO") : t("Tampilkan hasil tim: seri")}
            {:else}
              {t("Tampilkan hasil tim")}
            {/if}
          </span>
        </button>
      {/if}
    </div>
  {/if}

  <!-- Main View Area (Kata vs Kumite automatically) -->
  {#if isKata}
    <!-- ==================== KATA COMPARATIVE SCORING DASHBOARD ==================== -->
    <div class="flex-1 flex flex-col gap-3 min-h-0 overflow-y-auto pr-1">
      <!-- Top: compact timer + board controls (left), live board preview (right) -->
      <div class="grid grid-cols-[minmax(0,1fr)_minmax(320px,480px)] gap-3 shrink-0">
        <div class="flex flex-col gap-3 min-w-0">
          <!-- Compact kata timer (presets, alarms and arena bell live under the gear) -->
          <div class="relative bg-[#181a20] border border-[#2b2d31] rounded-xl p-3 shadow-lg flex items-center gap-2 flex-wrap">
            <div class="bg-[#111216] border px-4 py-1.5 rounded-lg flex items-baseline space-x-1 shadow-inner transition-colors {isTimerRunning && timerMs <= 15000 && timerMs > 0 ? 'border-red-500 shadow-[0_0_15px_rgba(239,68,68,0.35)] bg-red-950/20' : isTimerRunning ? 'border-amber-500/50' : 'border-[#2b2d31]'}">
              <span class="font-mono font-black text-2xl tracking-wider transition-colors {isTimerRunning && timerMs <= 15000 && timerMs > 0 ? 'text-red-500 animate-pulse' : isTimerRunning ? 'text-amber-300' : 'text-white'}">
                {timerFormatted.mmss}
              </span>
              <span class="font-mono text-sm font-bold transition-colors {isTimerRunning && timerMs <= 15000 && timerMs > 0 ? 'text-red-400' : isTimerRunning ? 'text-amber-400' : 'text-zinc-400'}">.{timerFormatted.msStr}</span>
            </div>
            <button
              type="button"
              onclick={(e) => {
                (e.currentTarget as HTMLElement)?.blur();
                toggleTimer();
              }}
              class="h-10 px-4 rounded-lg text-[13px] leading-4 font-black transition shadow flex items-center space-x-1.5 {isTimerRunning ? 'bg-amber-600 hover:bg-amber-500 text-white' : 'bg-emerald-700 hover:bg-emerald-600 text-white active:scale-95'}"
            >
              {#if isTimerRunning}
                <svg class="w-3.5 h-3.5" fill="currentColor" viewBox="0 0 24 24"><path d="M6 19h4V5H6v14zm8-14v14h4V5h-4z"/></svg>
                <span>{t("Jeda (spasi)")}</span>
              {:else}
                <svg class="w-3.5 h-3.5" fill="currentColor" viewBox="0 0 24 24"><path d="M8 5v14l11-7z"/></svg>
                <span>{t("Mulai (spasi)")}</span>
              {/if}
            </button>
            <button
              type="button"
              onclick={resetTimer}
              class="h-10 px-3 bg-[#1e2029] hover:bg-[#2b2d31] border border-white/10 text-zinc-300 text-[13px] leading-4 font-bold rounded-lg transition"
            >
              {t("Reset")}
            </button>
            <button
              type="button"
              onclick={() => adjustTimer(-1000)}
              class="h-10 px-2 bg-[#1e2029] hover:bg-[#2b2d31] border border-white/10 text-[13px] leading-4 font-bold text-zinc-300 rounded-lg"
              title={t("Kurangi 1 detik")}
            >
              -1s
            </button>
            <button
              type="button"
              onclick={() => adjustTimer(1000)}
              class="h-10 px-2 bg-[#1e2029] hover:bg-[#2b2d31] border border-white/10 text-[13px] leading-4 font-bold text-zinc-300 rounded-lg"
              title={t("Tambah 1 detik")}
            >
              +1s
            </button>
            {@render timerPresetSelect()}
            {@render timerSettingsButton()}
          </div>

          <!-- Board controls: everything that changes what the TV shows -->
          <div class="flex-1 bg-[#181a20] border border-[#2b2d31] rounded-xl p-3 shadow-lg flex flex-col gap-2">
            <div class="text-[13px] leading-4 font-bold text-zinc-400">{t("Scoreboard")}</div>
            <div class="grid grid-cols-2 gap-2">
              <button
                type="button"
                onclick={toggleBoardScore}
                class="h-12 px-3 rounded-xl text-[13px] leading-4 font-bold transition flex items-center justify-center gap-2 shadow active:scale-95 {isScorePublished ? 'bg-[#111216] hover:bg-[#1e2029] text-zinc-300 border border-white/10' : 'bg-cyan-600 hover:bg-cyan-500 text-white shadow-cyan-600/30'}"
                title={t("Skor besar di scoreboard")}
              >
                {#if isScorePublished}
                  <svg class="w-4 h-4 text-cyan-400" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M13.875 18.825A10.05 10.05 0 0112 19c-4.478 0-8.268-2.943-9.543-7a9.97 9.97 0 011.563-3.029m5.858.908a3 3 0 114.243 4.243M9.878 9.878l4.242 4.242M9.88 9.88l-3.29-3.29m7.532 7.532l3.29 3.29M3 3l18 18"/></svg>
                  <span>{t("Sembunyikan skor")}</span>
                {:else}
                  <svg class="w-4 h-4 text-white" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M9.75 17L9 20l-1 1h8l-1-1-.75-3M3 13h18M5 17h14a2 2 0 002-2V5a2 2 0 00-2-2H5a2 2 0 00-2 2v10a2 2 0 002 2z"/></svg>
                  <span>{t("Tampilkan skor")}</span>
                {/if}
              </button>
              <button
                type="button"
                onclick={toggleKataScorePopup}
                class="h-12 px-3 rounded-xl text-[13px] leading-4 font-bold transition flex items-center justify-center gap-2 shadow active:scale-95 {showKataScoreOnBoard ? 'bg-amber-500 hover:bg-amber-400 text-black shadow-amber-500/20' : 'bg-[#111216] hover:bg-[#1e2029] text-zinc-300 border border-white/10'}"
                title={t("Skor {n} juri di scoreboard", { n: kataJudgeCount })}
              >
                {#if showKataScoreOnBoard}
                  <svg class="w-4 h-4 text-black" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M13.875 18.825A10.05 10.05 0 0112 19c-4.478 0-8.268-2.943-9.543-7a9.97 9.97 0 011.563-3.029m5.858.908a3 3 0 114.243 4.243M9.878 9.878l4.242 4.242M9.88 9.88l-3.29-3.29m7.532 7.532l3.29 3.29M3 3l18 18"/></svg>
                  <span>{t("Sembunyikan skor tiap juri")}</span>
                {:else}
                  <svg class="w-4 h-4 text-amber-400" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M15 12a3 3 0 11-6 0 3 3 0 016 0z"/><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M2.458 12C3.732 7.943 7.523 5 12 5c4.478 0 8.268 2.943 9.542 7-1.274 4.057-5.064 7-9.542 7-4.477 0-8.268-2.943-9.542-7z"/></svg>
                  <span>{t("Tampilkan skor tiap juri")}</span>
                {/if}
              </button>
            </div>
            <!-- 35-second preparation countdown on the board (athlete must start the kata) -->
            <div class="flex items-center gap-2">
              <span class="text-[13px] leading-4 font-bold text-zinc-400 mr-1 shrink-0">{t("Persiapan")}</span>
              {#each [["aka", "AKA"], ["ao", "AO"]] as [side, label]}
                {@const active = prepCountdown?.kind === "kata" && prepCountdown.side === side}
                <button
                  type="button"
                  onclick={() => startKataPrep(side as "aka" | "ao")}
                  class="flex-1 h-10 px-3 rounded-lg text-[13px] leading-4 font-bold transition active:scale-95 flex items-center justify-center gap-1.5 border {side === 'aka'
                    ? (active ? 'bg-red-600 border-red-400 text-white shadow-lg shadow-red-600/40' : 'bg-red-600/20 hover:bg-red-600/30 border-red-500/50 text-red-200')
                    : (active ? 'bg-blue-600 border-blue-400 text-white shadow-lg shadow-blue-600/40' : 'bg-blue-600/20 hover:bg-blue-600/30 border-blue-500/50 text-blue-200')}"
                  title={t("Mulai hitung mundur 35 detik untuk {label}", { label })}
                >
                  <svg class="w-3.5 h-3.5" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M12 8v4l3 3m6-3a9 9 0 11-18 0 9 9 0 0118 0z"/></svg>
                  {#if active}
                    <span>{label} · {prepRemainingMs > 0 ? `${Math.ceil(prepRemainingMs / 1000)}s` : t("Habis")}</span>
                  {:else}
                    <span>{t("{label} 35 detik", { label })}</span>
                  {/if}
                </button>
              {/each}
              <button
                type="button"
                onclick={() => stopPrepCountdown()}
                disabled={prepCountdown?.kind !== "kata"}
                class="h-10 px-3 rounded-lg text-[13px] leading-4 font-bold transition border {prepCountdown?.kind === 'kata' ? 'bg-[#111216] hover:bg-rose-600/80 border-white/10 hover:border-rose-500/50 text-zinc-200' : 'bg-transparent border-white/5 text-zinc-600 cursor-not-allowed'}"
                title={t("Hentikan dan tutup hitungan persiapan")}
              >
                {t("Stop")}
              </button>
            </div>

            {@render waitingTimerBar()}

            <!-- Kiken kept apart from the display buttons so it is not hit by mistake -->
            <div class="mt-auto pt-2.5 border-t border-[#2b2d31] flex items-center gap-2">
              
              <button
                type="button"
                onclick={() => applyKiken("aka")}
                class="px-3 h-10 bg-red-600/20 hover:bg-red-600/30 border border-red-500/50 text-red-300 text-[13px] leading-4 font-bold rounded-lg transition active:scale-95"
                title={t("Kiken AKA, sudut merah (semua juri 0.0)")}
              >
                {t("Kiken AKA")}
              </button>
              <button
                type="button"
                onclick={() => applyKiken("ao")}
                class="px-3 h-10 bg-blue-600/20 hover:bg-blue-600/30 border border-blue-500/50 text-blue-300 text-[13px] leading-4 font-bold rounded-lg transition active:scale-95"
                title={t("Kiken AO, sudut biru (semua juri 0.0)")}
              >
                {t("Kiken AO")}
              </button>
            </div>
          </div>
        </div>

        <!-- Live board preview: the same template the TV uses -->
        <div class="w-full aspect-video self-start rounded-xl overflow-hidden border border-[#2b2d31] bg-black shadow-lg">
          <ScoreboardDisplay liveState={previewState} tatami={activeTatami} connected={claimStatus === "owned"} muted />
        </div>
      </div>

      <!-- KATA JUDGES COMPARATIVE SCORING TABLE (3 / 5 / 7) -->
      <div class="flex-1 bg-[#181a20] border border-[#2b2d31] rounded-xl p-4 shadow-xl flex flex-col justify-between relative">
        <div>
          <!-- The Table -->
          <div class="overflow-x-auto">
            <table class="w-full text-center border-collapse">
              <thead>
                <tr class="text-[13px] leading-4 font-bold text-zinc-400 border-b border-[#2b2d31]">
                  <th class="py-1.5 px-3 text-left w-[240px]">{t("Atlet", { ctx: "satu" })}</th>
                  {#each judgeIdx as idx (idx)}
                    {@const jNum = idx + 1}
                    {@const decision = judgeComparisons.decisions[idx]}
                    <th class="py-1.5 px-1.5 w-[90px] transition-colors rounded-t-lg {decision?.winner === 'aka' ? 'bg-red-500/20 text-red-300 border-t-2 border-red-500' : decision?.winner === 'ao' ? 'bg-blue-500/20 text-blue-300 border-t-2 border-blue-500' : 'bg-transparent text-zinc-400'}">
                      <div>{t("JURI {n}", { n: jNum })}</div>
                      {#if decision?.winner === "aka"}
                        <div class="text-[13px] leading-4 font-black text-red-400 mt-0.5">AKA (+1)</div>
                      {:else if decision?.winner === "ao"}
                        <div class="text-[13px] leading-4 font-black text-blue-400 mt-0.5">AO (+1)</div>
                      {:else if decision?.winner === "seri"}
                        <div class="text-[13px] leading-4 font-bold text-zinc-400 mt-0.5">{t("SERI")}</div>
                      {:else}
                        <div class="text-[13px] leading-4 font-normal text-zinc-600 mt-0.5">-</div>
                      {/if}
                    </th>
                  {/each}
                  <th class="py-1.5 px-2 text-left w-[170px]">{t("Kata")}</th>
                  <th class="py-1.5 px-2 w-[85px] text-center" title={t("Sistem bendera")}>{t("Bendera")}</th>
                  <th class="py-1.5 px-2 w-[105px] text-center">
                    <div>{t("Total poin")}</div>
                    {#if judgeComparisons.tiebreakerUsed}
                      <div class="text-[13px] leading-4 font-black text-amber-400 mt-0.5">{t("PENENTU")}</div>
                    {/if}
                  </th>
                  <th class="py-1.5 px-2.5 w-[125px] text-center">{t("Status")}</th>
                </tr>
              </thead>
              <tbody class="divide-y divide-[#2b2d31]">
                <!-- AKA (RED) ROW -->
                <tr class="hover:bg-red-500/5 transition">
                  <td class="py-2.5 px-3 text-left">
                    <div class="flex items-center space-x-2">
                      <span class="px-2 py-0.5 bg-red-600 text-white font-black text-[13px] leading-4 rounded shrink-0">
                        AKA
                      </span>
                      <span class="font-bold text-sm text-white leading-tight">
                        {match.atlet1_nama || t("Sudut merah")}
                      </span>
                    </div>
                    <!-- NO ELLIPSIS: FULL PERGURUAN & KONTINGEN -->
                    <div class="text-[13px] text-zinc-300 mt-1 whitespace-normal break-words leading-snug">
                      {match.atlet1_kontingen || "-"}
                    </div>
                  </td>

                  <!-- 5 Judge Input Columns for AKA -->
                  {#each judgeIdx as idx (idx)}
                    {@const decision = judgeComparisons.decisions[idx]}
                    <td class="py-2.5 px-1.5 relative {decision?.winner === 'aka' ? 'bg-red-500/10' : ''}">
                      <input
                        type="number"
                        step="0.1"
                        min="5.0"
                        max="10.0"
                        placeholder="0.0"
                        value={akaJudgeScores[idx]}
                        onclick={() => (activeJudgePicker = idx)}
                        onblur={(e) => handleScoreInputBlur("aka", idx, e.currentTarget.value)}
                        oninput={(e) => updateJudgeScore("aka", idx, e.currentTarget.value)}
                        class="w-20 h-11 bg-[#111216] border-2 cursor-pointer {decision?.winner === 'aka' ? 'border-red-500 text-red-200 ring-2 ring-red-500/30' : 'border-[#2b2d31] text-zinc-200'} focus:border-red-400 text-center font-mono font-bold text-lg rounded-lg outline-none transition"
                        title={t("Pilih nilai juri {n}", { n: idx + 1 })}
                      />
                    </td>
                  {/each}

                  <!-- Kata Selection (Searchable Discord Style) -->
                  <td class="py-2.5 px-2 text-left">
                    <button
                      type="button"
                      onclick={() => openKataModal("aka")}
                      class="w-full h-11 px-2.5 bg-[#111216] hover:bg-[#1e2029] border border-[#2b2d31] hover:border-white/20 rounded-lg text-left flex items-center justify-between gap-1.5 text-[13px] leading-4 font-semibold text-zinc-200 transition"
                      title={kataFromLo.aka ? t("Kata dari LO (klik untuk mengganti)") : t("Klik untuk memilih kata")}
                    >
                      {#key kataLoFlash.aka}
                        <span class="truncate min-w-0 flex-1 rounded px-1 -mx-1" class:cp-kata-flash={kataLoFlash.aka > 0}>{kataAkaName || t("Pilih kata…")}</span>
                      {/key}
                      {#if kataFromLo.aka && kataAkaName}
                        <span class="shrink-0 px-1.5 py-0.5 rounded text-[13px] leading-4 font-black bg-purple-500/20 text-purple-300 border border-purple-500/40">LO</span>
                      {/if}
                      <svg class="w-4 h-4 text-zinc-400 shrink-0 ml-1" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                        <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M19 9l-7 7-7-7" />
                      </svg>
                    </button>
                  </td>

                  <!-- Bendera Selection for AKA (Ambrilindo Local standard) -->
                  <td class="py-2.5 px-2 text-center">
                    <div class="relative inline-flex items-center mx-auto">
                      <select
                        value={akaBendera}
                        onchange={(e) => {
                          handleAkaBenderaChange(e.currentTarget.value);
                          // "-" with judge scores entered: show their count again
                          e.currentTarget.value = akaBendera;
                        }}
                        class="w-16 h-11 pl-2 pr-5 bg-[#111216] border-2 border-red-500/70 text-red-200 font-mono font-black text-xl leading-none text-center rounded-lg outline-none cursor-pointer focus:border-red-400 focus:ring-2 focus:ring-red-500/30 transition shadow-inner appearance-none"
                        title={t("Pilih jumlah bendera sudut merah (AKA)")}
                      >
                        <option value="-" class="bg-[#181a20] text-zinc-400">-</option>
                        {#each [0, ...judgeIdx.map((i) => i + 1)] as n (n)}
                          <option value={String(n)} class="bg-[#181a20] text-white">{n}</option>
                        {/each}
                      </select>
                      <svg class="w-3.5 h-3.5 text-red-300/75 pointer-events-none absolute right-1.5 top-1/2 -translate-y-1/2" fill="none" stroke="currentColor" viewBox="0 0 24 24" aria-hidden="true">
                        <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2.5" d="M19 9l-7 7-7-7" />
                      </svg>
                    </div>
                  </td>

                  <!-- Total Points for AKA -->
                  <td class="py-2.5 px-2">
                    <div class="h-11 bg-[#111216] border-2 {effectiveAkaPoints > effectiveAoPoints || (!manualFlags && judgeComparisons.tiebreakerUsed && judgeComparisons.winner === '1') ? 'border-red-500 text-red-400 bg-red-500/10' : 'border-[#2b2d31] text-zinc-300'} font-mono font-black flex flex-col items-center justify-center rounded-lg shadow-inner leading-none">
                      <span class="text-xl">{effectiveAkaPoints}</span>
                      {#if judgeComparisons.akaTotal !== null}
                        <span class="text-[13px] leading-4 text-zinc-400 font-bold" title={t("Total skor WKF (tanpa nilai tertinggi dan terendah)")}>{judgeComparisons.akaTotal.toFixed(1)}</span>
                      {/if}
                    </div>
                  </td>

                  <!-- Winner Status Button for AKA -->
                  <td class="py-2.5 px-2.5">
                    <button
                      type="button"
                      onclick={() => selectWinner("1")}
                      class="w-full py-2.5 rounded-lg text-[13px] leading-4 font-black transition flex items-center justify-center gap-1.5 shadow active:scale-95 {matchWinner === '1' ? 'bg-red-600 text-white shadow-red-600/40 border border-red-400' : 'bg-[#1e2029] text-zinc-400 hover:text-white border border-[#2b2d31]'}"
                    >
                      {#if matchWinner === "1"}
                        <svg class="w-3.5 h-3.5 text-amber-300" fill="currentColor" viewBox="0 0 20 20">
                          <path d="M10 2a1 1 0 011 1v1h3a1 1 0 011 1v2a3 3 0 01-3 3h-1.1a4.99 4.99 0 01-1.9 3.1V15h2a1 1 0 110 2H8a1 1 0 110-2h2v-1.9A4.99 4.99 0 018.1 10H7a3 3 0 01-3-3V5a1 1 0 011-1h3V3a1 1 0 011-1z" />
                        </svg>
                      {/if}
                      <span>{t("Pemenang")}</span>
                    </button>
                  </td>
                </tr>

                <!-- AO (BLUE) ROW -->
                <tr class="hover:bg-blue-500/5 transition">
                  <td class="py-2.5 px-3 text-left">
                    <div class="flex items-center space-x-2">
                      <span class="px-2 py-0.5 bg-blue-600 text-white font-black text-[13px] leading-4 rounded shrink-0">
                        AO
                      </span>
                      <span class="font-bold text-sm text-white leading-tight">
                        {match.atlet2_nama || t("Sudut biru")}
                      </span>
                    </div>
                    <!-- NO ELLIPSIS: FULL PERGURUAN & KONTINGEN -->
                    <div class="text-[13px] text-zinc-300 mt-1 whitespace-normal break-words leading-snug">
                      {match.atlet2_kontingen || "-"}
                    </div>
                  </td>

                  <!-- 5 Judge Input Columns for AO -->
                  {#each judgeIdx as idx (idx)}
                    {@const decision = judgeComparisons.decisions[idx]}
                    <td class="py-2.5 px-1.5 relative {decision?.winner === 'ao' ? 'bg-blue-500/10' : ''}">
                      <input
                        type="number"
                        step="0.1"
                        min="5.0"
                        max="10.0"
                        placeholder="0.0"
                        value={aoJudgeScores[idx]}
                        onclick={() => (activeJudgePicker = idx)}
                        onblur={(e) => handleScoreInputBlur("ao", idx, e.currentTarget.value)}
                        oninput={(e) => updateJudgeScore("ao", idx, e.currentTarget.value)}
                        class="w-20 h-11 bg-[#111216] border-2 cursor-pointer {decision?.winner === 'ao' ? 'border-blue-500 text-blue-200 ring-2 ring-blue-500/30' : 'border-[#2b2d31] text-zinc-200'} focus:border-blue-400 text-center font-mono font-bold text-lg rounded-lg outline-none transition"
                        title={t("Pilih nilai juri {n}", { n: idx + 1 })}
                      />
                    </td>
                  {/each}

                  <!-- Kata Selection (Searchable Discord Style) -->
                  <td class="py-2.5 px-2 text-left">
                    <button
                      type="button"
                      onclick={() => openKataModal("ao")}
                      class="w-full h-11 px-2.5 bg-[#111216] hover:bg-[#1e2029] border border-[#2b2d31] hover:border-white/20 rounded-lg text-left flex items-center justify-between gap-1.5 text-[13px] leading-4 font-semibold text-zinc-200 transition"
                      title={kataFromLo.ao ? t("Kata dari LO (klik untuk mengganti)") : t("Klik untuk memilih kata")}
                    >
                      {#key kataLoFlash.ao}
                        <span class="truncate min-w-0 flex-1 rounded px-1 -mx-1" class:cp-kata-flash={kataLoFlash.ao > 0}>{kataAoName || t("Pilih kata…")}</span>
                      {/key}
                      {#if kataFromLo.ao && kataAoName}
                        <span class="shrink-0 px-1.5 py-0.5 rounded text-[13px] leading-4 font-black bg-purple-500/20 text-purple-300 border border-purple-500/40">LO</span>
                      {/if}
                      <svg class="w-4 h-4 text-zinc-400 shrink-0 ml-1" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                        <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M19 9l-7 7-7-7" />
                      </svg>
                    </button>
                  </td>

                  <!-- Bendera Value for AO (Ambrilindo Local standard: 5 - AKA) -->
                  <td class="py-2.5 px-2 text-center">
                    <div
                      class="w-16 h-11 bg-[#111216] border-2 border-blue-500/70 text-blue-200 font-mono font-black text-xl flex items-center justify-center rounded-lg shadow-inner mx-auto select-none"
                      title={t("Jumlah bendera sudut biru (AO): juri yang memberi nilai AO lebih tinggi")}
                    >
                      {aoBendera}
                    </div>
                  </td>

                  <!-- Total Points for AO -->
                  <td class="py-2.5 px-2">
                    <div class="h-11 bg-[#111216] border-2 {effectiveAoPoints > effectiveAkaPoints || (!manualFlags && judgeComparisons.tiebreakerUsed && judgeComparisons.winner === '2') ? 'border-blue-500 text-blue-400 bg-blue-500/10' : 'border-[#2b2d31] text-zinc-300'} font-mono font-black flex flex-col items-center justify-center rounded-lg shadow-inner leading-none">
                      <span class="text-xl">{effectiveAoPoints}</span>
                      {#if judgeComparisons.aoTotal !== null}
                        <span class="text-[13px] leading-4 text-zinc-400 font-bold" title={t("Total skor WKF (tanpa nilai tertinggi dan terendah)")}>{judgeComparisons.aoTotal.toFixed(1)}</span>
                      {/if}
                    </div>
                  </td>

                  <!-- Winner Status Button for AO -->
                  <td class="py-2.5 px-2.5">
                    <button
                      type="button"
                      onclick={() => selectWinner("2")}
                      class="w-full py-2.5 rounded-lg text-[13px] leading-4 font-black transition flex items-center justify-center gap-1.5 shadow active:scale-95 {matchWinner === '2' ? 'bg-blue-600 text-white shadow-blue-600/40 border border-blue-400' : 'bg-[#1e2029] text-zinc-400 hover:text-white border border-[#2b2d31]'}"
                    >
                      {#if matchWinner === "2"}
                        <svg class="w-3.5 h-3.5 text-amber-300" fill="currentColor" viewBox="0 0 20 20">
                          <path d="M10 2a1 1 0 011 1v1h3a1 1 0 011 1v2a3 3 0 01-3 3h-1.1a4.99 4.99 0 01-1.9 3.1V15h2a1 1 0 110 2H8a1 1 0 110-2h2v-1.9A4.99 4.99 0 018.1 10H7a3 3 0 01-3-3V5a1 1 0 011-1h3V3a1 1 0 011-1z" />
                        </svg>
                      {/if}
                      <span>{t("Pemenang")}</span>
                    </button>
                  </td>
                </tr>
              </tbody>
            </table>
          </div>
        </div>

        <!-- QUICK SCORE PICKER POPOVER (SIMPEL, AKA ATAS, AO BAWAH, HORIZONTAL SCROLL) -->
        {#if activeJudgePicker !== null}
          <div
            class="fixed inset-0 z-50 bg-black/60 backdrop-blur-xs flex items-center justify-center p-4 outline-none"
            onclick={(e) => { if (e.target === e.currentTarget) activeJudgePicker = null; }}
            onkeydown={(e) => { if (e.key === "Escape") activeJudgePicker = null; }}
            role="dialog"
            tabindex="-1"
            aria-modal="true"
            aria-label={t("Pilih nilai juri")}
          >
            <div
              class="bg-[#181a20] border-2 border-[#5865f2] rounded-2xl p-4 shadow-2xl max-w-xl w-full animate-in fade-in zoom-in-95 duration-150"
            >
              <!-- Minimal Header -->
              <div class="flex items-center justify-between pb-2 mb-3 border-b border-[#2b2d31]">
                <div class="flex items-center space-x-2">
                  <span class="font-black text-[13px] leading-4 text-white">
                    {t("JURI {n}", { n: activeJudgePicker + 1 })}
                  </span>
                </div>
                <button
                  type="button"
                  onclick={() => (activeJudgePicker = null)}
                  class="w-10 h-10 flex items-center justify-center text-zinc-400 hover:text-white bg-[#111216] hover:bg-[#2b2d31] rounded-lg transition"
                  aria-label={t("Tutup")}
                >
                  <svg class="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12"/></svg>
                </button>
              </div>

              <!-- Atas: AKA (Horizontal scrollable ke kanan-kiri) -->
              <div class="mb-3">
                <div class="flex items-center space-x-2">
                  <span class="px-2.5 py-1.5 bg-red-600 text-white font-black text-[13px] leading-4 rounded-lg shrink-0 w-12 text-center">
                    AKA
                  </span>
                  <div
                    class="flex-1 overflow-x-auto whitespace-nowrap flex space-x-1.5 py-1 px-1 scrollbar-thin scroll-smooth"
                    onwheel={(e) => {
                      if (e.deltaY !== 0) {
                        e.preventDefault();
                        e.currentTarget.scrollLeft += e.deltaY;
                      }
                    }}
                  >
                    {#each KATA_SCORE_LIST as scoreVal}
                      <button
                        type="button"
                        onclick={() => pickJudgeScore("aka", activeJudgePicker!, scoreVal)}
                        class="px-3 h-10 rounded-lg font-bold text-[13px] leading-4 shrink-0 transition {akaJudgeScores[activeJudgePicker] === scoreVal ? 'bg-red-600 text-white shadow-md shadow-red-600/40 ring-2 ring-red-400' : 'bg-[#111216] text-zinc-300 hover:bg-white/10 hover:text-white border border-[#2b2d31]'}"
                      >
                        {scoreVal}
                      </button>
                    {/each}
                  </div>
                </div>
              </div>

              <!-- Bawah: AO (Horizontal scrollable ke kanan-kiri) -->
              <div>
                <div class="flex items-center space-x-2">
                  <span class="px-2.5 py-1.5 bg-blue-600 text-white font-black text-[13px] leading-4 rounded-lg shrink-0 w-12 text-center">
                    AO
                  </span>
                  <div
                    class="flex-1 overflow-x-auto whitespace-nowrap flex space-x-1.5 py-1 px-1 scrollbar-thin scroll-smooth"
                    onwheel={(e) => {
                      if (e.deltaY !== 0) {
                        e.preventDefault();
                        e.currentTarget.scrollLeft += e.deltaY;
                      }
                    }}
                  >
                    {#each KATA_SCORE_LIST as scoreVal}
                      <button
                        type="button"
                        onclick={() => pickJudgeScore("ao", activeJudgePicker!, scoreVal)}
                        class="px-3 h-10 rounded-lg font-bold text-[13px] leading-4 shrink-0 transition {aoJudgeScores[activeJudgePicker] === scoreVal ? 'bg-blue-600 text-white shadow-md shadow-blue-600/40 ring-2 ring-blue-400' : 'bg-[#111216] text-zinc-300 hover:bg-white/10 hover:text-white border border-[#2b2d31]'}"
                      >
                        {scoreVal}
                      </button>
                    {/each}
                  </div>
                </div>
              </div>
            </div>
          </div>
        {/if}
      </div>
    </div>

  {:else}
    <!-- ==================== KUMITE 3-COLUMN COCKPIT ==================== -->
    <div class="flex-1 grid grid-cols-1 lg:grid-cols-12 gap-3 min-h-0 overflow-hidden">
      <!-- POD KIRI: AO (BLUE) -->
      <div class="lg:col-span-4 bg-[#181a20] border-t-4 border-t-blue-600 border border-[#2b2d31] rounded-xl p-4 flex flex-col shadow-xl min-h-0 overflow-y-auto cp-pod">
        <div>
          <!-- Header AO -->
          <div class="flex items-start justify-between gap-2 pb-3 mb-3 border-b border-[#2b2d31] cp-pod-head">
            <div class="min-w-0 flex-1">
              <span class="px-2 py-0.5 bg-blue-600 text-white font-black text-[13px] leading-[15px] rounded inline-block mb-1">
                {t("AO • BIRU")}
              </span>
              <div class="text-xl md:text-2xl font-black text-white uppercase leading-tight cp-pod-name">
                {match.atlet2_nama || t("Atlet biru")}
              </div>
              <!-- NO ELLIPSIS: FULL PERGURUAN & KONTINGEN -->
              <div class="text-[13px] font-semibold text-zinc-300 mt-1 whitespace-normal break-words leading-[16.5px]">
                {match.atlet2_kontingen || "-"}
              </div>
            </div>

            <button
              type="button"
              onclick={() => selectWinner("2")}
              class="px-3 h-10 min-w-[132px] justify-center rounded-lg text-[13px] leading-4 font-black transition shrink-0 flex items-center gap-1.5 {matchWinner === '2' ? 'bg-gradient-to-r from-blue-600 to-blue-700 text-white border-2 border-blue-400 shadow-lg shadow-blue-600/60' : 'bg-[#1e2029] border border-[#2b2d31] text-zinc-300 hover:text-white'}"
            >
              <svg class="w-4 h-4 {matchWinner === '2' ? 'text-amber-300' : 'text-zinc-400'}" fill="currentColor" viewBox="0 0 20 20">
                <path d="M10 2a1 1 0 011 1v1h3a1 1 0 011 1v2a3 3 0 01-3 3h-1.1a4.99 4.99 0 01-1.9 3.1V15h2a1 1 0 110 2H8a1 1 0 110-2h2v-1.9A4.99 4.99 0 018.1 10H7a3 3 0 01-3-3V5a1 1 0 011-1h3V3a1 1 0 011-1z" />
              </svg>
              <span>{t("AO menang")}</span>
            </button>
          </div>

          <!-- Score & Senshu Row -->
          <div class="flex items-center gap-3 mb-4 cp-score-row">
            <div class="cp-score-box flex-1 h-24 bg-[#111216] border-2 border-blue-600 rounded-xl flex items-center justify-center shadow-inner">
              <span class="cp-score-num text-6xl md:text-7xl font-mono font-black text-blue-400 tracking-tight">
                {aoScore}
              </span>
            </div>

            <!-- Senshu Ribbon -->
            <button
              type="button"
              onclick={() => toggleSenshu("ao")}
              class="cp-senshu w-24 h-24 rounded-xl flex flex-col items-center justify-center gap-1 font-black transition border-2 {aoSenshu ? 'bg-gradient-to-br from-amber-400 to-amber-600 text-slate-950 border-white shadow-lg shadow-amber-500/50' : 'bg-[#1e2029] text-amber-500 border-amber-600/50 hover:bg-[#2b2d31]'}"
            >
              <svg class="cp-senshu-icon w-7 h-7" fill="currentColor" viewBox="0 0 24 24">
                <path d="M5 16L3 5l5.5 5L12 4l3.5 6L21 5l-2 11H5zm14 3c0 .6-.4 1-1 1H6c-.6 0-1-.4-1-1v-1h14v1z"/>
              </svg>
              <span class="text-[13px] leading-4">SENSHU</span>
            </button>
          </div>

          <!-- Fast Score Deck (mirror of AKA: values read from the right) -->
          <div class="grid grid-cols-4 gap-2 mb-4 cp-deck">
            <button
              type="button"
              onclick={() => addKumiteScore("ao", 3)}
              class="h-12 bg-gradient-to-br from-blue-600 to-blue-800 hover:from-blue-500 hover:to-blue-700 border border-blue-400 text-white font-mono font-black text-sm rounded-lg active:scale-95 transition shadow"
            >
              +3 IPPON
            </button>
            <button
              type="button"
              onclick={() => addKumiteScore("ao", 2)}
              class="h-12 bg-gradient-to-br from-blue-600 to-blue-800 hover:from-blue-500 hover:to-blue-700 border border-blue-400 text-white font-mono font-black text-sm rounded-lg active:scale-95 transition shadow"
            >
              +2 WAZA
            </button>
            <button
              type="button"
              onclick={() => addKumiteScore("ao", 1)}
              class="h-12 bg-gradient-to-br from-blue-600 to-blue-800 hover:from-blue-500 hover:to-blue-700 border border-blue-400 text-white font-mono font-black text-sm rounded-lg active:scale-95 transition shadow"
            >
              +1 YUKO
            </button>
            <button
              type="button"
              onclick={() => addKumiteScore("ao", -1)}
              class="h-12 bg-[#1e2029] hover:bg-[#2b2d31] border border-white/10 text-zinc-300 font-mono font-black text-base rounded-lg active:scale-95 transition"
            >
              -1
            </button>
          </div>

          <!-- Penalties (C1..H) -->
          <div class="bg-[#111216] border border-[#2b2d31] rounded-xl p-3 mb-3 cp-pen">
            <div class="text-[13px] leading-4 font-bold text-zinc-400 mb-2">{t("Pelanggaran")}</div>
            <div class="grid grid-cols-5 gap-1.5 font-bold text-[13px] leading-4">
              {#each ["h", "hc", "c3", "c2", "c1"] as pCode}
                {@const isMarked = aoPenalties[pCode as keyof typeof aoPenalties]}
                <button
                  type="button"
                  onclick={() => togglePenalty("ao", pCode as any)}
                  class="h-11 rounded-md transition flex items-center justify-center uppercase {isMarked ? (pCode === 'h' ? 'bg-red-600 text-white shadow-lg' : 'bg-amber-500 text-black font-black') : 'bg-[#1e2029] text-zinc-400 hover:text-white border border-white/5'}"
                >
                  {pCode.toUpperCase()}
                </button>
              {/each}
            </div>
          </div>

          <!-- Video Review AO: right under the penalties -->
          {#if vrEnabled}
            {@const reviewing = vrChallenges.ao?.status === "in_progress"}
            <div class="px-1 flex flex-col gap-2 text-[13px] leading-4 text-zinc-400">
              <div class="flex items-center justify-between gap-2">
                <span class="flex items-center gap-2">
                  <img src="/img/vr-ao.png" alt="VR" class="w-6 h-6 {hasVr2 ? 'opacity-30 grayscale' : ''}" />
                  <span>{t("Video review")}</span>
                  <button
                    type="button"
                    onclick={() => toggleVrCard("ao")}
                    class="px-3 h-9 rounded-lg font-bold text-[13px] leading-4 border transition {reviewing ? 'bg-amber-500/20 border-amber-500 text-amber-300 animate-pulse' : hasVr2 ? 'bg-rose-600/20 border-rose-500/60 text-rose-300' : 'bg-emerald-600/15 border-emerald-500/50 text-emerald-300'}"
                    title={t("Klik untuk mengubah status kartu VR sendiri")}
                  >
                    {reviewing ? t("Ditinjau") : hasVr2 ? t("Hangus") : t("Tersedia")}
                  </button>
                </span>
                {#if !reviewing}
                  <button
                    type="button"
                    onclick={() => requestVr("ao")}
                    disabled={hasVr2}
                    class="h-10 px-3 rounded-lg text-[13px] leading-4 font-bold transition border disabled:opacity-40 disabled:cursor-not-allowed bg-[#1e2029] border-white/10 text-zinc-200 hover:text-white hover:border-white/30"
                    title={t("Minta video review (waktu dijeda)")}
                  >
                    {t("Minta VR")}
                  </button>
                {/if}
              </div>
              {#if reviewing}
                {@render vrDecisionButtons("ao")}
              {/if}
            </div>
          {/if}

          <!-- Team score (beregu) + medical time, under the VR row -->
          <div class="mt-3 cp-extras flex flex-col gap-2">
            {@render cornerExtras("ao")}
            <div class="grid grid-cols-2 gap-1.5">
              <button
                type="button"
                onclick={() => applyKumiteForfeit("ao", "kiken")}
                class="px-2.5 h-10 rounded-lg text-[13px] leading-4 font-bold bg-[#1e2029] hover:bg-blue-600/25 border border-white/10 hover:border-blue-400/50 text-zinc-300 hover:text-blue-200 transition"
                title={t("AO mengundurkan diri (Kiken): AKA menang, skor tetap")}
              >
                {t("Kiken AO")}
              </button>
              <button
                type="button"
                onclick={() => applyKumiteForfeit("ao", "shikkaku")}
                class="px-2.5 h-10 rounded-lg text-[13px] leading-4 font-bold bg-[#1e2029] hover:bg-rose-600/25 border border-white/10 hover:border-rose-400/50 text-zinc-300 hover:text-rose-200 transition"
                title={t("AO didiskualifikasi (shikkaku): AKA menang, skor tetap")}
              >
                {t("Shikkaku AO")}
              </button>
            </div>
          </div>
        </div>
      </div>

      <!-- HUB TENGAH: LIVE PREVIEW (the board already shows the timer) + CONTROLS -->
      <div class="lg:col-span-4 bg-[#181a20] border-t-4 border-t-amber-500 border border-[#2b2d31] rounded-xl p-3 flex flex-col gap-2.5 shadow-xl min-h-0 overflow-y-auto">
        <!-- Live board preview: the same template the TV uses. Its box is exactly the
             board (16:9 of the column width), so the controls sit right under it on a
             tall window; on a short window it shrinks so the column never scrolls. -->
        <div class="w-full aspect-video shrink min-h-[110px] flex items-start justify-center [container-type:size]">
          <div class="cp-preview rounded-lg overflow-hidden border border-[#2b2d31] bg-black">
            <ScoreboardDisplay liveState={previewState} tatami={activeTatami} connected={claimStatus === "owned"} muted />
          </div>
        </div>

        <button
          type="button"
          onclick={(e) => {
            (e.currentTarget as HTMLElement)?.blur();
            toggleTimer();
          }}
          class="w-full py-3 shrink-0 rounded-xl font-mono font-black text-sm uppercase tracking-wider transition shadow-lg active:scale-95 flex items-center justify-center gap-2 {isTimerRunning ? 'bg-amber-600 hover:bg-amber-500 text-white' : 'bg-emerald-700 hover:bg-emerald-600 text-white'}"
        >
          {#if isTimerRunning}
            <svg class="w-4 h-4" fill="currentColor" viewBox="0 0 24 24"><path d="M6 19h4V5H6v14zm8-14v14h4V5h-4z"/></svg>
            <span>{t("Jeda (spasi)")}</span>
          {:else}
            <svg class="w-4 h-4" fill="currentColor" viewBox="0 0 24 24"><path d="M8 5v14l11-7z"/></svg>
            <span>{t("Mulai (spasi)")}</span>
          {/if}
          <span class="px-2 py-0.5 rounded-md text-[13px] leading-4 font-black tabular-nums {isTimerRunning && timerMs <= 15000 && timerMs > 0 ? 'bg-red-600 text-white animate-pulse' : 'bg-black/25'}">{timerFormatted.mmss}</span>
        </button>

        <!-- -1s / +1s / Reset / preset / settings -->
        <div class="relative flex items-center gap-1.5 text-[13px] leading-4 shrink-0">
          <button type="button" onclick={() => adjustTimer(-1000)} class="h-10 px-2.5 bg-[#1e2029] hover:bg-[#2b2d31] border border-white/10 rounded-lg font-bold text-zinc-300" title={t("Kurangi 1 detik")}>-1s</button>
          <button type="button" onclick={() => adjustTimer(1000)} class="h-10 px-2.5 bg-[#1e2029] hover:bg-[#2b2d31] border border-white/10 rounded-lg font-bold text-zinc-300" title={t("Tambah 1 detik")}>+1s</button>
          <button type="button" onclick={resetTimer} class="h-10 px-3 font-bold text-red-400 bg-red-600/10 hover:bg-red-600/20 border border-red-500/30 rounded-lg transition">{t("Reset")}</button>
          {@render timerPresetSelect()}
          {@render timerSettingsButton()}
        </div>

        <!-- On a short window the hantei choice takes the place of what it does not need -->
        <div class="shrink-0" class:cp-hide-short={isHantei && prepCountdown?.kind !== "waiting"}>
          {@render waitingTimerBar()}
        </div>

        {#if mouseMode}
          <div class="shrink-0" class:cp-hide-short={hanteiTied}>
            <JudgeStickMonitor
              votes={stickState?.votes ?? [null, null, null, null]}
              aka={stickState?.aka ?? null}
              ao={stickState?.ao ?? null}
              hantei={isHantei}
              {hanteiTally}
              timerRunning={isTimerRunning}
              checkMode={stickCheck}
              tested={stickTested}
              lastKey={stickLastKey}
              history={stickHistory}
              onToggleCheck={toggleStickCheck}
              onResetCheck={resetStickCheck}
              onOpenHistory={() => {
                historyTab = "stick";
                showHistoryDropdown = true;
              }}
            />
          </div>
        {/if}

        {#if showTeamResultBanner}
          <button
            type="button"
            onclick={() => toggleTeamResultBanner(false)}
            class="w-full h-10 px-2 shrink-0 bg-amber-400 hover:bg-amber-300 text-slate-950 font-black text-[13px] leading-4 rounded-lg transition shadow-lg flex items-center justify-center gap-1.5"
          >
            <span>{t("Tutup hasil tim di scoreboard (Esc)")}</span>
          </button>
        {/if}

        {#if activeBanner}
          <button
            type="button"
            onclick={dismissScoreBanner}
            class="w-full h-10 px-2 shrink-0 bg-amber-500 hover:bg-amber-400 text-slate-950 font-black text-[13px] leading-4 rounded-lg transition animate-pulse shadow-lg flex items-center justify-center gap-1.5"
          >
            <span>{t("Tutup tulisan di scoreboard (Esc)")}</span>
          </button>
        {/if}

        <!-- Hantei (judges' decision) and, for kumite beregu and round robin, Hikiwake -->
        <div class="flex items-stretch gap-2 shrink-0">
          <button
            type="button"
            onclick={() => setHantei(!isHantei)}
            aria-pressed={isHantei}
            class="flex-1 h-10 px-3 rounded-xl text-[13px] leading-4 font-black transition flex items-center justify-center gap-1.5 shadow {isHantei ? 'bg-gradient-to-r from-indigo-500 to-violet-600 text-white border-2 border-white/80 shadow-indigo-500/40' : 'bg-[#1e2029] border border-indigo-400/40 text-indigo-200 hover:bg-[#2b2d31]'}"
            title={isHantei ? t("Matikan hantei") : t("Hantei: pilih jumlah bendera, atau 4 juri memilih lewat stick")}
          >
            <svg class="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M3 6l3 1m0 0l-3 9a5.002 5.002 0 006.001 0M6 7l3 9M6 7l6-2m6 2l3-1m-3 1l-3 9a5.002 5.002 0 006.001 0M18 7l3 9m-3-9l-6-2m0-2v2m0 16V5m0 16H9m3 0h3"/></svg>
            {#if isHantei}
              <span>{t("Hantei {state}", { state: mouseMode ? `· ${hanteiTally.aka + hanteiTally.ao}/${HANTEI_JUDGES}` : "aktif" })}</span>
            {:else}
              <span>Hantei</span>
            {/if}
          </button>
          {#if canHikiwake}
            <button
              type="button"
              onclick={() => selectWinner("3")}
              class="flex-1 h-10 px-3 rounded-xl text-[13px] leading-4 font-black transition flex items-center justify-center gap-1.5 shadow {matchWinner === '3' ? 'bg-gradient-to-r from-amber-500 to-amber-600 text-slate-950 border-2 border-white shadow-amber-500/50' : 'bg-[#1e2029] border border-amber-500/30 text-amber-300 hover:bg-[#2b2d31]'}"
            >
              <span>{t("Hikiwake (seri)")}</span>
            </button>
          {/if}
        </div>
        {#if isHantei}
          {@render hanteiFlagsBar()}
        {/if}
      </div>

      <!-- POD KANAN: AKA (RED) -->
      <div class="lg:col-span-4 bg-[#181a20] border-t-4 border-t-red-600 border border-[#2b2d31] rounded-xl p-4 flex flex-col shadow-xl min-h-0 overflow-y-auto cp-pod">
        <div>
          <!-- Header AKA -->
          <div class="flex items-start justify-between gap-2 pb-3 mb-3 border-b border-[#2b2d31] cp-pod-head">
            <button
              type="button"
              onclick={() => selectWinner("1")}
              class="px-3 h-10 min-w-[132px] justify-center rounded-lg text-[13px] leading-4 font-black transition shrink-0 flex items-center gap-1.5 {matchWinner === '1' ? 'bg-gradient-to-r from-red-600 to-red-700 text-white border-2 border-red-400 shadow-lg shadow-red-600/60' : 'bg-[#1e2029] border border-[#2b2d31] text-zinc-300 hover:text-white'}"
            >
              <svg class="w-4 h-4 {matchWinner === '1' ? 'text-amber-300' : 'text-zinc-400'}" fill="currentColor" viewBox="0 0 20 20">
                <path d="M10 2a1 1 0 011 1v1h3a1 1 0 011 1v2a3 3 0 01-3 3h-1.1a4.99 4.99 0 01-1.9 3.1V15h2a1 1 0 110 2H8a1 1 0 110-2h2v-1.9A4.99 4.99 0 018.1 10H7a3 3 0 01-3-3V5a1 1 0 011-1h3V3a1 1 0 011-1z" />
              </svg>
              <span>{t("AKA menang")}</span>
            </button>

            <div class="min-w-0 flex-1 text-right">
              <span class="px-2 py-0.5 bg-red-600 text-white font-black text-[13px] leading-[15px] rounded inline-block mb-1">
                {t("AKA • MERAH")}
              </span>
              <div class="text-xl md:text-2xl font-black text-white uppercase leading-tight cp-pod-name">
                {match.atlet1_nama || t("Sudut merah")}
              </div>
              <!-- NO ELLIPSIS: FULL PERGURUAN & KONTINGEN -->
              <div class="text-[13px] font-semibold text-zinc-300 mt-1 whitespace-normal break-words leading-[16.5px]">
                {match.atlet1_kontingen || "-"}
              </div>
            </div>
          </div>

          <!-- Score & Senshu Row -->
          <div class="flex items-center gap-3 mb-4 cp-score-row">
            <!-- Senshu Ribbon -->
            <button
              type="button"
              onclick={() => toggleSenshu("aka")}
              class="cp-senshu w-24 h-24 rounded-xl flex flex-col items-center justify-center gap-1 font-black transition border-2 {akaSenshu ? 'bg-gradient-to-br from-amber-400 to-amber-600 text-slate-950 border-white shadow-lg shadow-amber-500/50' : 'bg-[#1e2029] text-amber-500 border-amber-600/50 hover:bg-[#2b2d31]'}"
            >
              <svg class="cp-senshu-icon w-7 h-7" fill="currentColor" viewBox="0 0 24 24">
                <path d="M5 16L3 5l5.5 5L12 4l3.5 6L21 5l-2 11H5zm14 3c0 .6-.4 1-1 1H6c-.6 0-1-.4-1-1v-1h14v1z"/>
              </svg>
              <span class="text-[13px] leading-4">SENSHU</span>
            </button>

            <div class="cp-score-box flex-1 h-24 bg-[#111216] border-2 border-red-600 rounded-xl flex items-center justify-center shadow-inner">
              <span class="cp-score-num text-6xl md:text-7xl font-mono font-black text-red-400 tracking-tight">
                {akaScore}
              </span>
            </div>
          </div>

          <!-- Fast Score Deck -->
          <div class="grid grid-cols-4 gap-2 mb-4 cp-deck">
            <button
              type="button"
              onclick={() => addKumiteScore("aka", -1)}
              class="h-12 bg-[#1e2029] hover:bg-[#2b2d31] border border-white/10 text-zinc-300 font-mono font-black text-base rounded-lg active:scale-95 transition"
            >
              -1
            </button>
            <button
              type="button"
              onclick={() => addKumiteScore("aka", 1)}
              class="h-12 bg-gradient-to-br from-red-600 to-red-800 hover:from-red-500 hover:to-red-700 border border-red-400 text-white font-mono font-black text-sm rounded-lg active:scale-95 transition shadow"
            >
              +1 YUKO
            </button>
            <button
              type="button"
              onclick={() => addKumiteScore("aka", 2)}
              class="h-12 bg-gradient-to-br from-red-600 to-red-800 hover:from-red-500 hover:to-red-700 border border-red-400 text-white font-mono font-black text-sm rounded-lg active:scale-95 transition shadow"
            >
              +2 WAZA
            </button>
            <button
              type="button"
              onclick={() => addKumiteScore("aka", 3)}
              class="h-12 bg-gradient-to-br from-red-600 to-red-800 hover:from-red-500 hover:to-red-700 border border-red-400 text-white font-mono font-black text-sm rounded-lg active:scale-95 transition shadow"
            >
              +3 IPPON
            </button>
          </div>

          <!-- Penalties (C1..H) -->
          <div class="bg-[#111216] border border-[#2b2d31] rounded-xl p-3 mb-3 cp-pen">
            <div class="text-[13px] leading-4 font-bold text-zinc-400 mb-2 text-right">{t("Pelanggaran")}</div>
            <div class="grid grid-cols-5 gap-1.5 font-bold text-[13px] leading-4">
              {#each ["c1", "c2", "c3", "hc", "h"] as pCode}
                {@const isMarked = akaPenalties[pCode as keyof typeof akaPenalties]}
                <button
                  type="button"
                  onclick={() => togglePenalty("aka", pCode as any)}
                  class="h-11 rounded-md transition flex items-center justify-center uppercase {isMarked ? (pCode === 'h' ? 'bg-red-600 text-white shadow-lg' : 'bg-amber-500 text-black font-black') : 'bg-[#1e2029] text-zinc-400 hover:text-white border border-white/5'}"
                >
                  {pCode.toUpperCase()}
                </button>
              {/each}
            </div>
          </div>

          <!-- Video Review AKA: right under the penalties -->
          {#if vrEnabled}
            {@const reviewing = vrChallenges.aka?.status === "in_progress"}
            <div class="px-1 flex flex-col gap-2 text-[13px] leading-4 text-zinc-400">
              <div class="flex items-center justify-between gap-2">
                <span class="flex items-center gap-2">
                  <img src="/img/vr-aka.png" alt="VR" class="w-6 h-6 {hasVr1 ? 'opacity-30 grayscale' : ''}" />
                  <span>{t("Video review")}</span>
                  <button
                    type="button"
                    onclick={() => toggleVrCard("aka")}
                    class="px-3 h-9 rounded-lg font-bold text-[13px] leading-4 border transition {reviewing ? 'bg-amber-500/20 border-amber-500 text-amber-300 animate-pulse' : hasVr1 ? 'bg-rose-600/20 border-rose-500/60 text-rose-300' : 'bg-emerald-600/15 border-emerald-500/50 text-emerald-300'}"
                    title={t("Klik untuk mengubah status kartu VR sendiri")}
                  >
                    {reviewing ? t("Ditinjau") : hasVr1 ? t("Hangus") : t("Tersedia")}
                  </button>
                </span>
                {#if !reviewing}
                  <button
                    type="button"
                    onclick={() => requestVr("aka")}
                    disabled={hasVr1}
                    class="h-10 px-3 rounded-lg text-[13px] leading-4 font-bold transition border disabled:opacity-40 disabled:cursor-not-allowed bg-[#1e2029] border-white/10 text-zinc-200 hover:text-white hover:border-white/30"
                    title={t("Minta video review (waktu dijeda)")}
                  >
                    {t("Minta VR")}
                  </button>
                {/if}
              </div>
              {#if reviewing}
                {@render vrDecisionButtons("aka")}
              {/if}
            </div>
          {/if}

          <!-- Team score (beregu) + medical time, under the VR row -->
          <div class="mt-3 cp-extras flex flex-col gap-2">
            {@render cornerExtras("aka")}
            <div class="grid grid-cols-2 gap-1.5">
              <button
                type="button"
                onclick={() => applyKumiteForfeit("aka", "shikkaku")}
                class="px-2.5 h-10 rounded-lg text-[13px] leading-4 font-bold bg-[#1e2029] hover:bg-rose-600/25 border border-white/10 hover:border-rose-400/50 text-zinc-300 hover:text-rose-200 transition"
                title={t("AKA didiskualifikasi (shikkaku): AO menang, skor tetap")}
              >
                {t("Shikkaku AKA")}
              </button>
              <button
                type="button"
                onclick={() => applyKumiteForfeit("aka", "kiken")}
                class="px-2.5 h-10 rounded-lg text-[13px] leading-4 font-bold bg-[#1e2029] hover:bg-red-600/25 border border-white/10 hover:border-red-400/50 text-zinc-300 hover:text-red-200 transition"
                title={t("AKA mengundurkan diri (kiken): AO menang, skor tetap")}
              >
                {t("Kiken AKA")}
              </button>
            </div>
          </div>
        </div>
      </div>
    </div>
  {/if}

</div>

<!-- ==================== DISCORD-STYLED KATA SELECT MODAL ==================== -->
{#if isKataModalOpen}
  <div class="fixed inset-0 z-50 flex items-center justify-center bg-black/75 backdrop-blur-xs p-4">
    <button
      type="button"
      class="absolute inset-0 w-full h-full cursor-default"
      onclick={() => (isKataModalOpen = false)}
      tabindex="-1"
      aria-label={t("Tutup")}
    ></button>

    <div class="relative w-full max-w-[500px] bg-[#181a20] border border-[#2b2d31] rounded-2xl shadow-2xl overflow-hidden flex flex-col max-h-[85vh] z-10 animate-in fade-in zoom-in-95 duration-100">
      <!-- Modal Header -->
      <div class="p-4 border-b border-[#2b2d31] flex items-center justify-between bg-[#14161b]">
        <div>
          <h3 class="text-sm font-black text-white uppercase tracking-wider flex items-center gap-2">
            <span class="px-2 py-0.5 text-[13px] leading-4 rounded font-bold {kataModalTarget === 'aka' ? 'bg-red-600 text-white' : 'bg-blue-600 text-white'}">
              {kataModalTarget === "aka" ? "AKA" : "AO"}
            </span>
            <span>{t("Pilih kata")}</span>
          </h3>
        </div>
        <button
          type="button"
          onclick={() => (isKataModalOpen = false)}
          aria-label={t("Tutup")}
          class="w-10 h-10 flex items-center justify-center text-zinc-400 hover:text-white hover:bg-white/10 rounded-lg transition"
        >
          <svg class="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12"/></svg>
        </button>
      </div>

      <!-- Search Input Box -->
      <div class="p-3 bg-[#111216] border-b border-[#2b2d31]">
        <div class="relative flex items-center">
          <svg class="w-4 h-4 text-zinc-400 absolute left-3 pointer-events-none" fill="none" stroke="currentColor" viewBox="0 0 24 24">
            <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M21 21l-6-6m2-5a7 7 0 11-14 0 7 7 0 0114 0z" />
          </svg>
          <input
            bind:this={searchInputEl}
            type="text"
            bind:value={kataSearchQuery}
            placeholder={t("Nomor (99) atau nama (Unsu)")}
            class="w-full h-10 pl-9 pr-8 bg-[#181a20] border border-[#2b2d31] focus:border-[#5865f2] focus:ring-2 focus:ring-[#5865f2]/30 text-white text-[13px] leading-4 font-semibold rounded-xl outline-none transition placeholder-zinc-500"
          />
          {#if kataSearchQuery}
            <button
              type="button"
              onclick={() => (kataSearchQuery = "")}
              aria-label={t("Hapus pencarian")}
              class="absolute right-2.5 w-5 h-5 flex items-center justify-center text-zinc-400 hover:text-white"
            >
              <svg class="w-3.5 h-3.5" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12"/></svg>
            </button>
          {/if}
        </div>
      </div>

      <!-- Kata Items List -->
      <div class="flex-1 overflow-y-auto p-2 divide-y divide-[#2b2d31]/40 scrollbar-thin max-h-[380px]">
        {#if filteredKataList.length === 0}
          <div class="p-8 text-center text-zinc-400 text-[13px] leading-4 font-medium">
            {t("Tidak ada kata yang cocok dengan \"{query}\"", { query: kataSearchQuery })}
          </div>
        {:else}
          {#each filteredKataList as item, idx}
            <button
              type="button"
              onclick={() => selectKataItem(item)}
              class="w-full px-3 py-2.5 rounded-lg flex items-center justify-between text-left transition {idx === kataModalSelectedIndex ? 'bg-[#5865f2]/20 border border-[#5865f2] text-white' : 'hover:bg-white/[0.04] text-zinc-300'}"
            >
              <div class="flex items-center space-x-2.5">
                <span class="px-2 py-0.5 bg-[#111216] border border-[#2b2d31] text-amber-400 font-bold text-[13px] leading-4 rounded">
                  {item.code}
                </span>
                <span class="font-bold text-sm text-white">
                  {item.name}
                </span>
              </div>
            </button>
          {/each}
        {/if}
      </div>

      <!-- Modal Footer -->
      <div class="p-2.5 bg-[#14161b] border-t border-[#2b2d31] flex items-center justify-between text-[13px] leading-4 text-zinc-400">
        <span>{t("↑ ↓ lalu Enter untuk memilih")}</span>
        <button
          type="button"
          onclick={() => {
            if (kataModalTarget === "aka") kataAkaName = "";
            else kataAoName = "";
            kataFromLo = { ...kataFromLo, [kataModalTarget]: false };
            isKataModalOpen = false;
            broadcastLiveState();
          }}
          class="text-red-400 hover:underline font-bold"
        >
          {t("Kosongkan pilihan")}
        </button>
      </div>
    </div>
  </div>
{/if}


<!-- ==================== ROSTER ATLET PARTAI MODAL ==================== -->
<!-- One list per corner (AO left, AKA right as on this panel): members of the team
     category + kontingen first, other athletes of the kontingen folded below. -->
{#snippet rosterColumn(side: "aka" | "ao")}
  {@const info = teamMatchInfo!}
  {@const all = side === "aka" ? info.candidate_atlets_aka : info.candidate_atlets_ao}
  {@const members = all.filter((c) => c.same_nomor)}
  {@const others = all.filter((c) => !c.same_nomor)}
  {@const selectedId = side === "aka" ? rosterAkaId : rosterAoId}
  {@const currentName = side === "aka" ? (rosterTargetBout?.atlet1_nama ?? match.atlet1_nama) : (rosterTargetBout?.atlet2_nama ?? match.atlet2_nama)}
  {@const selected = all.find((c) => c.id === selectedId)}
  <div class="min-w-0 flex flex-col rounded-xl border p-3 {side === 'aka' ? 'bg-red-950/20 border-red-500/30' : 'bg-blue-950/20 border-blue-500/30'}">
    <div class="flex items-center justify-between gap-2 mb-2">
      <span class="px-2 py-0.5 rounded text-[13px] leading-4 font-black text-white {side === 'aka' ? 'bg-red-600' : 'bg-blue-600'}">{side === "aka" ? "AKA" : "AO"}</span>
      <span class="text-[13px] leading-4 font-bold text-zinc-300 truncate">{side === "aka" ? info.team_aka_name : info.team_ao_name}</span>
    </div>
    <div class="text-[13px] leading-4 text-zinc-400 mb-2 truncate">
      {t("Dipilih:")} <span class="font-bold text-white">{selected?.nama_atlet ?? currentName ?? "-"}</span>
    </div>
    <div class="flex-1 min-h-0 max-h-[46vh] overflow-y-auto flex flex-col gap-1.5 pr-0.5">
      {#if all.length === 0}
        <div class="text-[13px] leading-4 text-zinc-400 py-6 text-center">{t("Belum ada atlet terdaftar untuk kontingen ini.")}</div>
      {:else}
        {#if members.length === 0}
          <div class="text-[13px] leading-4 text-amber-300/90 px-1 pb-1">{t("Belum ada atlet terdaftar di nomor tanding ini.")}</div>
        {/if}
        {#each members as cand (cand.id)}
          {@render rosterOption(side, cand, selectedId === cand.id)}
        {/each}
        {#if others.length > 0}
          <details class="group" open={members.length === 0}>
            <summary class="cursor-pointer select-none text-[13px] leading-4 font-bold text-zinc-400 hover:text-zinc-200 px-1 py-1.5">
              {t("Atlet lain di kontingen ini ({n})", { n: others.length })}
            </summary>
            <div class="flex flex-col gap-1.5 pt-1">
              {#each others as cand (cand.id)}
                {@render rosterOption(side, cand, selectedId === cand.id)}
              {/each}
            </div>
          </details>
        {/if}
      {/if}
    </div>
  </div>
{/snippet}

{#snippet rosterOption(side: "aka" | "ao", cand: TeamCandidateAthlete, active: boolean)}
  {@const played = rosterPlayedIn(side, cand.id)}
  <button
    type="button"
    onclick={() => (side === "aka" ? (rosterAkaId = cand.id) : (rosterAoId = cand.id))}
    aria-pressed={active}
    class="w-full text-left px-3 h-10 rounded-lg border transition flex items-center gap-2 {active
      ? (side === 'aka' ? 'bg-red-600 border-red-300 text-white shadow-md' : 'bg-blue-600 border-blue-300 text-white shadow-md')
      : 'bg-[#111216] border-white/10 text-zinc-200 hover:border-white/30 hover:bg-[#1e2029]'}"
  >
    <span class="min-w-0 flex-1">
      <span class="block text-[13px] leading-4 font-black truncate">{cand.nama_atlet}</span>
      {#if cand.perguruan_nama}
        <span class="block text-[13px] leading-4 truncate {active ? 'text-white/80' : 'text-zinc-400'}">{cand.perguruan_nama}</span>
      {/if}
    </span>
    {#if played.length > 0}
      <span class="shrink-0 px-1.5 py-0.5 rounded text-[13px] leading-4 font-bold {active ? 'bg-black/30 text-white' : 'bg-amber-500/15 text-amber-300 border border-amber-500/30'}" title={t("Sudah bertanding di partai {list}", { list: played.join(', ') })}>P{played.join(", P")}</span>
    {/if}
    {#if active}
      <svg class="w-4 h-4 shrink-0" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="3" d="M5 13l4 4L19 7"/></svg>
    {/if}
  </button>
{/snippet}

{#if isRosterModalOpen && teamMatchInfo}
  <div class="fixed inset-0 z-[160] flex items-center justify-center bg-black/75 backdrop-blur-xs p-4">
    <div class="relative w-full max-w-3xl max-h-[92vh] bg-[#181a20] border border-white/10 rounded-2xl shadow-2xl overflow-hidden flex flex-col">
      <div class="px-5 py-3.5 border-b border-[#2b2d31] flex items-center justify-between gap-3 bg-[#14161b] shrink-0 flex-wrap">
        <div class="flex items-center gap-3 flex-wrap">
          <h3 class="text-sm font-black text-white uppercase tracking-wider">
            {t("Atlet partai {no}", { no: rosterTargetBout?.round ?? match.urutan ?? 1 })}
          </h3>
          {#if teamMatchInfo.bouts.length > 1}
            <div class="flex items-center gap-1">
              {#each teamMatchInfo.bouts as b (b.bout_id)}
                <button
                  type="button"
                  onclick={() => selectRosterBout(b.bout_id)}
                  class="px-2 h-10 rounded-md text-[13px] leading-4 font-bold border transition {b.bout_id === (rosterBoutId ?? match.id)
                    ? 'bg-amber-500 text-black border-amber-300'
                    : 'bg-[#111216] text-zinc-400 border-white/10 hover:text-white'}"
                >
                  P{b.round}
                </button>
              {/each}
            </div>
          {/if}
        </div>
        <button type="button" onclick={() => (isRosterModalOpen = false)} aria-label={t("Tutup")} class="w-10 h-10 flex items-center justify-center text-zinc-400 hover:text-white rounded-lg">
          <svg class="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12"/></svg>
        </button>
      </div>

      <div class="p-4 grid grid-cols-2 gap-3 min-h-0 overflow-hidden">
        {@render rosterColumn("ao")}
        {@render rosterColumn("aka")}
      </div>

      <div class="px-4 py-3 bg-[#14161b] border-t border-[#2b2d31] flex items-center justify-end gap-2 shrink-0 flex-wrap">
        <button
          type="button"
          onclick={() => (isRosterModalOpen = false)}
          class="h-10 px-3.5 bg-white/[0.04] text-zinc-200 border border-white/[0.1] font-semibold text-[13px] leading-4 rounded-xl hover:bg-white/[0.08] transition"
        >
          {t("Batal")}
        </button>
        {#if rosterNextBout}
          <button
            type="button"
            onclick={() => handleSaveRoster(true)}
            disabled={isSavingRoster}
            class="h-10 px-4 bg-amber-400 hover:bg-amber-300 text-black font-bold text-[13px] leading-4 rounded-xl shadow-md transition disabled:opacity-50"
          >
            {isSavingRoster ? t("Menyimpan…") : t("Simpan, lanjut partai {no}", { no: rosterNextBout.round })}
          </button>
        {/if}
        <button
          type="button"
          onclick={() => handleSaveRoster(false)}
          disabled={isSavingRoster}
          class="h-10 px-4 bg-white text-black hover:bg-zinc-200 font-bold text-[13px] leading-4 rounded-xl shadow-md transition disabled:opacity-50"
        >
          {isSavingRoster ? t("Menyimpan…") : t("Simpan atlet")}
        </button>
      </div>
    </div>
  </div>
{/if}

<!-- ==================== RESET CONTROL PANEL (TEAM) MODAL ==================== -->
{#if isResetTeamModalOpen && teamMatchInfo}
  <div class="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/70 backdrop-blur-xs">
    <div class="w-full max-w-md bg-[#181a20] border border-rose-500/40 rounded-2xl p-6 shadow-2xl" role="alertdialog" aria-labelledby="reset-team-title">
      <h3 id="reset-team-title" class="text-base font-black text-rose-300 flex items-center gap-2">
        <svg class="w-5 h-5" fill="none" stroke="currentColor" viewBox="0 0 24 24" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M12 9v4m0 4h.01M10.3 3.9L1.8 18a2 2 0 001.7 3h17a2 2 0 001.7-3L13.7 3.9a2 2 0 00-3.4 0z" /></svg>
        {t("Reset semua partai beregu ini?")}
      </h3>
      <div class="mt-3 text-sm text-zinc-300 space-y-2">
        <p>
          {t("Hasil semua partai")}
          <span class="font-semibold text-white">{teamMatchInfo.team_aka_name}</span> {t("vs")}
          <span class="font-semibold text-white">{teamMatchInfo.team_ao_name}</span> {t("dihapus. Susunan atlet tetap.")}
        </p>
        {#if teamMatchInfo.is_finished}
          <p class="text-rose-200">{t("Beregu ini sudah selesai. Hasilnya dibatalkan, tim pemenang ditarik dari babak berikutnya, dan web ikut berubah.")}</p>
        {/if}
      </div>
      {#if resetTeamError}
        <div class="mt-3 rounded-xl border border-rose-500/40 bg-rose-500/[0.08] p-3 text-[13px] leading-4 text-rose-100 select-text" role="alert">{resetTeamError}</div>
      {/if}
      <div class="mt-5 flex justify-end gap-2">
        <button type="button" onclick={() => (isResetTeamModalOpen = false)} class="h-10 px-3.5 bg-white/[0.04] text-zinc-200 border border-white/[0.1] font-semibold text-[13px] leading-4 rounded-xl">{t("Batal")}</button>
        <button type="button" onclick={handleConfirmResetTeam} disabled={isResettingTeam} class="h-10 px-4 bg-rose-600 hover:bg-rose-500 text-white font-bold text-[13px] leading-4 rounded-xl shadow-md disabled:opacity-50">
          {isResettingTeam ? t("Mereset…") : t("Ya, reset semua")}
        </button>
      </div>
    </div>
  </div>
{/if}

<!-- ==================== FINISH TEAM MATCH MODAL ==================== -->
{#if isFinishTeamModalOpen && teamMatchInfo}
  <div class="fixed inset-0 z-50 flex items-center justify-center bg-black/80 backdrop-blur-xs p-4">
    <div class="relative w-full max-w-lg bg-[#181a20] border border-[#2b2d31] rounded-2xl shadow-2xl overflow-hidden flex flex-col">
      <div class="p-4 border-b border-[#2b2d31] flex items-center justify-between bg-[#14161b]">
        <div>
          <h3 class="text-sm font-black text-white uppercase tracking-wider">
            {t("Selesaikan beregu")}
          </h3>
        </div>
        <button type="button" onclick={() => (isFinishTeamModalOpen = false)} aria-label={t("Tutup")} class="w-10 h-10 flex items-center justify-center text-zinc-400 hover:text-white rounded-lg">
          <svg class="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12"/></svg>
        </button>
      </div>

      <div class="p-5 space-y-4">
        <!-- Summary Scorecard -->
        <div class="grid grid-cols-2 gap-3">
          <div class="bg-red-950/30 border-2 {selectedTeamWinner === '1' ? 'border-red-500 shadow-md shadow-red-500/20' : 'border-red-500/30'} rounded-xl p-3 text-center">
            <span class="text-[13px] leading-4 font-bold text-red-400">{t("Tim AKA")}</span>
            <div class="text-sm font-black text-white uppercase mt-0.5 truncate">{teamMatchInfo.team_aka_name}</div>
            <div class="text-3xl font-mono font-black text-red-400 mt-2">{teamMatchInfo.team_aka_score}</div>
            <div class="text-[13px] leading-4 text-zinc-400">{t("{n} poin (skor kecil)", { n: teamMatchInfo.team_aka_points })}</div>
          </div>

          <div class="bg-blue-950/30 border-2 {selectedTeamWinner === '2' ? 'border-blue-500 shadow-md shadow-blue-500/20' : 'border-blue-500/30'} rounded-xl p-3 text-center">
            <span class="text-[13px] leading-4 font-bold text-blue-400">{t("Tim AO")}</span>
            <div class="text-sm font-black text-white uppercase mt-0.5 truncate">{teamMatchInfo.team_ao_name}</div>
            <div class="text-3xl font-mono font-black text-blue-400 mt-2">{teamMatchInfo.team_ao_score}</div>
            <div class="text-[13px] leading-4 text-zinc-400">{t("{n} poin (skor kecil)", { n: teamMatchInfo.team_ao_points })}</div>
          </div>
        </div>

        {#if teamOutcome && teamOutcome.reason === "small_score"}
          <div class="rounded-xl border border-emerald-500/40 bg-emerald-500/[0.08] p-3 text-[13px] leading-4 text-emerald-100">
            <span class="font-black">{t("Menang skor kecil.")}</span> {t("Jumlah partai menang sama ({a}–{b}{draws}), jadi dihitung skor kecilnya (", { a: teamOutcome.akaWins, b: teamOutcome.aoWins, draws: teamOutcome.draws > 0 ? t(", {n} seri", { n: teamOutcome.draws }) : "" })}<span class="font-mono font-bold">AKA {teamOutcome.akaSmallScore}</span> {t("vs")} <span class="font-mono font-bold">AO {teamOutcome.aoSmallScore}</span>) → <span class="font-black">{teamOutcome.winner === "1" ? t("Tim AKA ({name})", { name: teamMatchInfo.team_aka_name }) : t("Tim AO ({name})", { name: teamMatchInfo.team_ao_name })}</span> {t("menang.")}
          </div>
        {:else if teamOutcome && (teamOutcome.reason === "draw" || teamOutcome.reason === "no_bouts")}
          <div class="rounded-xl border border-amber-500/40 bg-amber-500/[0.08] p-3 text-[13px] leading-4 text-amber-100">
            {#if teamOutcome.reason === "no_bouts"}
              <span class="font-black">{t("Belum ada partai yang dimainkan.")}</span> {t("Tambah partai, atau pilih pemenangnya sendiri.")}
            {:else}
              <span class="font-black">{t("Masih seri.")}</span> {t("Partai menang ({a}–{b}) dan skor kecil ({c}–{d}) sama. Tambah partai penentu (", { a: teamOutcome.akaWins, b: teamOutcome.aoWins, c: teamOutcome.akaSmallScore, d: teamOutcome.aoSmallScore })}<span class="font-mono font-bold">+</span>{t(") atau pilih pemenangnya sendiri.")}
            {/if}
          </div>
        {/if}

        <!-- Winner Selection Option -->
        <div>
          <div class="block text-[13px] leading-4 font-bold text-zinc-300 mb-2">{t("Tim yang menang")}</div>
          <div class="grid grid-cols-2 gap-2">
            <button
              type="button"
              onclick={() => (selectedTeamWinner = "1")}
              class="py-3 px-3 rounded-xl border text-[13px] leading-4 font-bold transition flex items-center justify-center gap-1.5 {selectedTeamWinner === '1' ? 'bg-red-600 text-white border-red-300 shadow-lg shadow-red-600/40' : 'bg-[#111216] border-[#2b2d31] text-zinc-400 hover:text-white'}"
            >
              <span>AKA ({teamMatchInfo.team_aka_name})</span>
            </button>
            <button
              type="button"
              onclick={() => (selectedTeamWinner = "2")}
              class="py-3 px-3 rounded-xl border text-[13px] leading-4 font-bold transition flex items-center justify-center gap-1.5 {selectedTeamWinner === '2' ? 'bg-blue-600 text-white border-blue-300 shadow-lg shadow-blue-600/40' : 'bg-[#111216] border-[#2b2d31] text-zinc-400 hover:text-white'}"
            >
              <span>AO ({teamMatchInfo.team_ao_name})</span>
            </button>
          </div>
        </div>

        {#if teamUndecided}
          <div class="rounded-xl border border-amber-500/40 bg-amber-500/[0.08] p-3 text-[13px] leading-4 text-amber-100 space-y-2" role="alert">
            <div class="font-bold">
              {t("Hasil belum pasti: partai {list} belum dimainkan (skor {a}–{b}).", { list: unplayedBouts.join(", "), a: teamMatchInfo.team_aka_score, b: teamMatchInfo.team_ao_score })}
            </div>
            <label class="flex items-start gap-2 cursor-pointer select-none">
              <input type="checkbox" bind:checked={allowUnplayed} class="mt-0.5 accent-amber-500" />
              <span>{t("Sisa partai tidak dimainkan (tim lawan mundur atau didiskualifikasi)")}</span>
            </label>
          </div>
        {/if}
        {#if finishTeamError}
          <div class="rounded-xl border border-rose-500/40 bg-rose-500/[0.08] p-3 text-[13px] leading-4 text-rose-100 select-text" role="alert">{finishTeamError}</div>
        {/if}
      </div>

      <div class="p-3 bg-[#14161b] border-t border-[#2b2d31] flex items-center justify-end gap-2">
        <button
          type="button"
          onclick={() => (isFinishTeamModalOpen = false)}
          class="px-4 h-10 bg-[#1e2029] hover:bg-[#2b2d31] text-zinc-300 text-[13px] leading-4 font-bold rounded-lg transition"
        >
          {t("Batal")}
        </button>
        <button
          type="button"
          onclick={handleConfirmFinishTeam}
          disabled={isFinishingTeam || (teamUndecided && !allowUnplayed)}
          class="disabled:opacity-40 disabled:cursor-not-allowed px-5 h-10 bg-gradient-to-r from-emerald-600 to-emerald-700 hover:from-emerald-500 hover:to-emerald-600 text-white text-[13px] leading-4 font-black rounded-lg transition shadow-md flex items-center gap-1.5"
        >
          <svg class="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M5 13l4 4L19 7"/></svg>
          <span>{t("Selesaikan")}</span>
        </button>
      </div>
    </div>
  </div>
{/if}

{#if isLoadNextModalOpen && canLoadNextMatch}
  <LoadNextMatchModal
    eventId={baganInfo?.event_id ?? null}
    currentBaganId={match.bagan_id || baganInfo?.id || 0}
    currentBaganName={baganName || baganInfo?.nama_bagan || ""}
    currentBaganInfo={baganInfo}
    currentMatchId={currentParentMatchId}
    currentRound={currentParentMatch?.round ?? match.round ?? 1}
    currentUrutan={currentParentMatch?.urutan ?? match.urutan ?? 1}
    tatamiNumber={activeTatami}
    {hostUrl}
    isCurrentSavedFinished={isCurrentMatchFinishedForNext}
    isTeamUnfinished={!!teamMatchInfo?.is_team_match && !isCurrentMatchFinishedForNext}
    isCurrentUntouched={isCurrentMatchUntouched}
    currentSummary={{
      akaName: match.atlet1_nama || "AKA",
      aoName: match.atlet2_nama || "AO",
      scoreText: `${isKata ? effectiveAkaPoints : akaScore} – ${isKata ? effectiveAoPoints : aoScore}`,
      teamScoreText: teamMatchInfo ? `${teamMatchInfo.team_aka_score} – ${teamMatchInfo.team_ao_score}` : undefined,
      detectedWinnerSide: detectedScreenWinner,
    }}
    projectedWinner={projectedWinnerAthlete}
    isSubmitting={isSaving || isSwitchingMatch}
    onConfirm={handleConfirmLoadNextMatch}
    onClose={() => (isLoadNextModalOpen = false)}
  />
{/if}

<style>
  /* Board preview in the kumite center column: as large as fits, 16:9, never taller
     than the space the controls leave (no scrolling in the center column) */
  .cp-preview {
    aspect-ratio: 16 / 9;
    width: min(100cqw, calc(100cqh * 16 / 9));
  }

  /* Kata just filled in by the LO Kata tablet */
  .cp-kata-flash {
    animation: cp-kata-flash 2.4s ease-out;
  }
  @keyframes cp-kata-flash {
    0%, 30% { background-color: rgba(168, 85, 247, 0.45); color: #ffffff; }
    100% { background-color: transparent; }
  }

  /* Short screens (small operator laptops): compact AO / AKA cards so the whole
     card fits without scrolling. Component CSS is unlayered, so it wins over the
     Tailwind utilities on the same elements. */
  @media (max-height: 800px) {
    .cp-hide-short { display: none; }
    .cp-pod { padding: 0.75rem; }
    .cp-pod-head { padding-bottom: 0.5rem; margin-bottom: 0.5rem; }
    .cp-pod-name { font-size: 1.125rem; line-height: 1.25; }
    .cp-score-row { margin-bottom: 0.625rem; }
    .cp-score-box { height: 4.25rem; }
    .cp-score-num { font-size: 3.25rem; line-height: 1; }
    .cp-senshu { width: 4.25rem; height: 4.25rem; }
    .cp-senshu-icon { width: 1.25rem; height: 1.25rem; }
    .cp-deck { margin-bottom: 0.625rem; }
    .cp-deck > button { height: 2.5rem; }
    .cp-pen { padding: 0.5rem; margin-bottom: 0.5rem; }
    .cp-pen > div:first-child { margin-bottom: 0.25rem; }
    .cp-pen button { height: 2.5rem; }
    .cp-extras { margin-top: 0.5rem; }
  }
</style>
