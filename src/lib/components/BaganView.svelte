<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import { hostWords } from "$lib/host_words";
  import { flushSync, onMount, tick, untrack } from "svelte";
  import { slide } from "svelte/transition";
  import { invoke, withHostParam } from "$lib/api_client";
  import { printWithOrientation } from "$lib/print_helper";
  import type {
    DetailBaganItem,
    BaganItem,
    TatamiItem,
    SaveMatchInput,
    BaganPodium,
    PodiumAthlete,
    EnrichedAtletItem,
    UpdateMatchAthletesInput,
    RepechageInfo,
    RepechageResult,
    RoundRobinData,
    BracketGroup,
  } from "$lib/types";
  import { scheduledTatami } from "$lib/baganFilter";
  import ControlPanelView from "$lib/components/ControlPanelView.svelte";
  import { initLiveSync, subscribeLiveSync, subscribeBracketUpdates } from "$lib/liveSync";
  import { isLicenseError, errorText, openLicensePanel } from "$lib/license.svelte";
  import { FORKI_LOGO_DATA_URL, AMBRILINDO_LOGO_DATA_URL } from "$lib/assets_base64";
  import FestivalBracketSheet from "./FestivalBracketSheet.svelte";
  import BracketTree from "./BracketTree.svelte";
  import BracketPaperPage from "./BracketPaperPage.svelte";
  import RoundRobinView from "./RoundRobinView.svelte";
  import Dialog, { FIELD, LABEL } from "./Dialog.svelte";
  import DeleteDialog from "./DeleteDialog.svelte";
  import FuzzySelect from "./FuzzySelect.svelte";
  import MoreMenu, { type MenuItem } from "./MoreMenu.svelte";
  import Segmented from "./Segmented.svelte";
  import BaganSkeleton from "./BaganSkeleton.svelte";
  import { computePodium, groupRounds } from "$lib/bracket_layout";
  import { categoryTabs, changedSlots, emptyRounds, emptySlotName, fitTree } from "$lib/bagan_view";
  import { reason } from "$lib/eventData.svelte";
  import { arrive, isCalm, pop } from "$lib/motion";
  import { registerUnsavedGuard } from "$lib/unsavedGuard.svelte";
  import { clearLiveDraft } from "$lib/liveDraft";
  import { isBobBaganName } from "$lib/bagan_helpers";

  interface Props {
    baganId: number;
    baganName: string;
    baganInfo?: BaganItem | null;
    allBagans?: BaganItem[];
    eventName?: string;
    eventVenue?: string;
    eventDate?: string;
    hostUrl?: string;
    tatamis?: TatamiItem[];
    activeRole?: string;
    onBaganUpdated?: () => void;
    onSelectBagan?: (baganId: number, baganName?: string) => void;
    onShowToast?: (message: string, type?: "success" | "error" | "info") => void;
  }

  let {
    baganId,
    baganName,
    baganInfo = null,
    allBagans = [],
    eventName = "",
    eventVenue = "",
    eventDate = "",
    hostUrl = "",
    tatamis = [],
    activeRole = "",
    onBaganUpdated,
    onSelectBagan,
    onShowToast = () => {},
  }: Props = $props();

  let liveSyncVersion = $state(0);

  let matches = $state<DetailBaganItem[]>([]);
  /** The bracket that is on the screen: the old one stays until the new one has been read. */
  let shownId = $state<number | null>(null);
  let pending = $derived(shownId !== baganId);
  let isSlow = $state(false);
  let loadError = $state("");
  let from = $state({ x: 0, y: 0 });
  let logoMap = $state<Record<string, string>>({});
  let activeMatchForControl = $state<DetailBaganItem | null>(null);

  let currentBaganInfo = $state<BaganItem | null>(null);

  let displayBaganName = $derived(currentBaganInfo?.nama_bagan || baganName);

  // The list was read again (renamed, new results): only when it is about the bracket on the screen.
  $effect(() => {
    const info = baganInfo;
    if (info && info.id === untrack(() => shownId)) currentBaganInfo = info;
  });

  // Edit Mode state
  let isEditMode = $state(false);
  let isSavingEdit = $state(false);
  let editBaganName = $state("");
  let editedMatchups = $state<Record<number, { atlet1_id: number | null; atlet2_id: number | null }>>({});
  let categoryAthletes = $state<EnrichedAtletItem[]>([]);

  // Late entry (Edit Bagan): register an athlete straight into this bracket's category,
  // then place them by hand in a free slot.
  let lateModalOpen = $state(false);
  let lateName = $state("");
  let lateUtusanId = $state<number | null>(null);
  let latePerguruanId = $state<number | null>(null);
  let lateSaving = $state(false);
  let lateError = $state("");
  let lateUtusanList = $state<{ id: number; nama_utusan: string }[]>([]);
  let latePerguruanList = $state<{ id: number; nama_perguruan: string }[]>([]);

  /** Placed in another pool of this category: those are not waiting for a slot here. */
  let placedElsewhere = $state<number[]>([]);

  /** Athletes of the category that have no slot yet (while editing). */
  let unplacedAthletes = $derived.by(() => {
    if (!isEditMode) return [];
    const placed = new Set<number>(placedElsewhere);
    for (const v of Object.values(editedMatchups)) {
      if (v.atlet1_id) placed.add(Number(v.atlet1_id));
      if (v.atlet2_id) placed.add(Number(v.atlet2_id));
    }
    return categoryAthletes.filter((a) => !placed.has(a.id) && !(a.additional_code || "").startsWith("MEMBER_"));
  });

  async function openLateModal() {
    lateName = "";
    lateError = "";
    lateModalOpen = true;
    const evId = currentBaganInfo?.event_id;
    if (!evId) return;
    try {
      const [u, p] = await Promise.all([
        invoke<any[]>("get_contingents", { eventId: evId }),
        invoke<any[]>("get_perguruans", { eventId: evId }),
      ]);
      lateUtusanList = (u || []).map((x) => ({ id: x.id, nama_utusan: x.nama_utusan || "-" }));
      latePerguruanList = (p || []).map((x) => ({ id: x.id, nama_perguruan: x.nama_perguruan || "-" }));
    } catch (e) {
      lateError = t("Daftar kontingen dan perguruan belum bisa dimuat. {e}", { e: reason(e) });
    }
  }

  async function saveLateAthlete() {
    const evId = currentBaganInfo?.event_id;
    const catId = currentBaganInfo?.nomor_tanding_id;
    if (!lateName.trim()) {
      lateError = t("Nama atlet belum diisi.");
      return;
    }
    if (!evId || !catId) {
      lateError = t("Bagan ini tidak terhubung ke nomor tanding.");
      return;
    }
    lateSaving = true;
    lateError = "";
    try {
      const created = await invoke<EnrichedAtletItem>("create_athlete", {
        input: {
          id: null,
          event_id: evId,
          nama_atlet: lateName.trim().toUpperCase(),
          nik: null,
          kode_atlet: null,
          additional_code: null,
          is_priority: false,
          perguruan_id: latePerguruanId,
          utusan_id: lateUtusanId,
          nomor_tanding_id: catId,
          allow_late: true,
        },
      });
      categoryAthletes = [...categoryAthletes, created];
      lateModalOpen = false;
      onShowToast(t("{nama_atlet} terdaftar. Pilihkan tempatnya di bagan, lalu simpan.", { nama_atlet: created.nama_atlet }), "success");
    } catch (e) {
      lateError = reason(e);
    } finally {
      lateSaving = false;
    }
  }

  let dbPodium = $state<BaganPodium | null>(null);

  // WKF Repechage state
  let repechageInfo = $state<RepechageInfo | null>(null);
  let isGeneratingRepechage = $state(false);
  let showRepechageConfirm = $state(false);
  let repechageConfirmRegenerate = $state(false);
  let repechageError = $state("");
  let isRepechageBagan = $derived(
    displayBaganName.toUpperCase().includes("REFERCHANGE") || displayBaganName.toUpperCase().includes("REPECHAGE")
  );

  let mainBaganId = $derived(isRepechageBagan ? (repechageInfo?.main_bagan_id ?? null) : null);
  let tabs = $derived(categoryTabs(allBagans, allBagans.find((b) => b.id === baganId)));

  // Round-Robin Tournament state
  let roundRobinData = $state<RoundRobinData | null>(null);
  let isRoundRobin = $derived(
    !!currentBaganInfo?.round_robin ||
    displayBaganName.toUpperCase().includes("ROUND-ROBIN") ||
    displayBaganName.toUpperCase().includes("ROUND ROBIN")
  );

  // Best of the Best (BOB) state (whole-word match prevents false positives like "BOBBY")
  let isBobBagan = $derived(
    !!currentBaganInfo?.is_bob || isBobBaganName(displayBaganName)
  );

  // Festival Tournament state
  let isFestivalBagan = $derived(
    displayBaganName.toUpperCase().includes("FESTIVAL")
  );
  // Delete this category's bracket (all its pools / final), from the bracket page itself
  let showDeleteBagan = $state(false);
  /** The server found finished bouts this page did not know about. */
  let deleteRefused = $state(false);
  let deleteBaganError = $state("");
  let isDeletingBagan = $state(false);
  let deleteCategoryId = $derived(currentBaganInfo?.nomor_tanding_id ?? null);
  let deleteEventId = $derived(currentBaganInfo?.event_id ?? null);
  let finishedHere = $derived(matches.filter((m) => m.selesai && !m.team).length);
  let isSingleDelete = $derived(isRepechageBagan || isFestivalBagan || isBobBagan);
  /** Everything that goes with it: a normal category loses all its brackets at once. */
  let doomed = $derived(isSingleDelete ? [] : allBagans.filter((b) => b.nomor_tanding_id === deleteCategoryId));
  let doomedBouts = $derived(Math.max(finishedHere, doomed.reduce((n, b) => n + (b.finished_matches ?? 0), 0)));

  function openDeleteBagan() {
    deleteBaganError = "";
    deleteRefused = false;
    showDeleteBagan = true;
  }

  async function deleteThisBagan() {
    const targetBaganId = baganId;
    if (!isSingleDelete && (!deleteCategoryId || !deleteEventId)) return;
    isDeletingBagan = true;
    deleteBaganError = "";
    try {
      // The dialog had it ticked: results go too.
      const force = doomedBouts > 0 || deleteRefused;
      if (isRepechageBagan) {
        // Only the repechage goes; the main bracket stays and gets its juara 3 back.
        await invoke("delete_repechage_bagan", { baganId: targetBaganId, force });
      } else if (isFestivalBagan || isBobBagan) {
        // Safe single-bagan deletion for Festival and BOB brackets
        await invoke("delete_single_bagan", { baganId: targetBaganId, force });
      } else {
        await invoke("delete_category_bagans", { eventId: deleteEventId, categoryId: deleteCategoryId, force });
      }
      showDeleteBagan = false;
      onShowToast(t("Bagan {displayBaganName} dihapus", { displayBaganName }), "success");
      onBaganUpdated?.();
    } catch (err) {
      const msg = reason(err);
      // Another laptop finished a bout meanwhile: ask explicitly
      if (/partai selesai/i.test(String((err as { message?: string })?.message ?? err))) deleteRefused = true;
      deleteBaganError = t("Bagan belum terhapus. {msg}", { msg });
    } finally {
      isDeletingBagan = false;
    }
  }
  let canDeleteBagan = $derived(isSingleDelete || !!deleteCategoryId);

  // Slot editing & "+ Atlet Terlambat" are only valid for standard Elimination/Pool brackets
  let supportsSlotEditing = $derived(!isRoundRobin && !isFestivalBagan && !isRepechageBagan);
  let supportsLateEntry = $derived(supportsSlotEditing && !isBobBagan && !!deleteCategoryId);

  let festivalGroupCount = $derived.by(() => {
    if (currentBaganInfo?.pool && currentBaganInfo.pool > 0) {
      return currentBaganInfo.pool;
    }
    const maxFinalUrutan = Math.max(...matches.filter((m) => m.round === 2).map((m) => m.urutan ?? 0), 0);
    if (maxFinalUrutan > 0) return maxFinalUrutan;
    const maxSemiUrutan = Math.max(...matches.filter((m) => m.round === 1).map((m) => m.urutan ?? 0), 0);
    if (maxSemiUrutan > 0) return Math.ceil(maxSemiUrutan / 2);
    return 1;
  });

  async function handleUpdateLayoutType(newLayout: string) {
    if (!baganId) return;
    try {
      await invoke("update_bagan_layout_type", {
        baganId,
        layoutType: newLayout,
      });
      if (currentBaganInfo) currentBaganInfo = { ...currentBaganInfo, layout_type: newLayout };
    } catch (err) {
      onShowToast(t("Susunan belum berubah. {err}", { err: reason(err) }), "error");
    }
  }

  async function handleDecideRoundRobinTie(athleteIds: number[]) {
    await invoke("set_round_robin_tiebreak", { baganId, athleteIds });
    await loadBracketData();
    onBaganUpdated?.();
  }

  function requestGenerateRepechage(regenerate: boolean) {
    repechageConfirmRegenerate = regenerate;
    repechageError = "";
    showRepechageConfirm = true;
  }

  async function confirmGenerateRepechage() {
    isGeneratingRepechage = true;
    repechageError = "";
    try {
      const res = await invoke<RepechageResult>("generate_repechage_bracket", { mainBaganId: baganId });
      showRepechageConfirm = false;
      onShowToast(hostWords(res.message), "success");
      await loadBracketData();
      onBaganUpdated?.();
    } catch (err) {
      repechageError = t("Repechage belum dibuat. {err}", { err: reason(err) });
    } finally {
      isGeneratingRepechage = false;
    }
  }

  async function handleSaveMatchResult(input: SaveMatchInput, opts?: { keepOpen?: boolean }) {
    try {
      await invoke("save_match_result", { input });
      clearLiveDraft(input.match_id);
      if (!opts?.keepOpen) {
        activeMatchForControl = null;
      }
      await loadBracketData();
      if (opts?.keepOpen && activeMatchForControl) {
        activeMatchForControl = matches.find((m) => m.id === input.match_id) ?? activeMatchForControl;
      }
    } catch (err: any) {
      console.error("Gagal menyimpan hasil partai:", err);
      // Never show an unsaved result as saved: the operator must see that it was refused.
      onShowToast?.(t("Hasil partai belum tersimpan: {x}", { x: reason(err) }), "error");
      throw err;
    }
  }

  async function handleLoadMatchInControl(targetMatchId: number, targetBaganId: number) {
    if (targetBaganId === baganId) {
      await loadBracketData();
      const found = matches.find((m) => m.id === targetMatchId);
      if (found) {
        activeMatchForControl = found;
        return;
      }
    }
    try {
      const targetList = await invoke<DetailBaganItem[]>("get_detail_bagan", { baganId: targetBaganId });
      const found = targetList.find((m) => m.id === targetMatchId);
      if (found) {
        await handleOpenMatchControl(found);
      }
    } catch (err: any) {
      onShowToast?.(t("Partai berikutnya belum bisa dimuat: {x}", { x: reason(err) }), "error");
    }
  }

  function resolveTatamiNumber(assignedTatamiId: number | null | undefined): number {
    if (!assignedTatamiId) return 1;
    // assigned_tatami_id is a database id, never a tatami number: comparing it with numbers (or
    // treating a small id as a number) opened the panel on the wrong tatami.
    const found = tatamis?.find((t) => t.id === assignedTatamiId);
    return found?.tatami_number ?? 1;
  }

  /** A bout not played yet has no tatami: it goes where the jadwal puts its bagan. Always "1" took
   *  tatami 1 away from the bout running there. */
  async function tatamiToOpen(match: DetailBaganItem): Promise<number> {
    const eventId = baganInfo?.event_id;
    if (match.assigned_tatami_id || !eventId) return resolveTatamiNumber(match.assigned_tatami_id);
    const groups = await invoke<BracketGroup[]>("get_bracket_groups", { eventId }).catch(() => []);
    return scheduledTatami(groups, match.bagan_id || baganId) ?? 1;
  }

  /** The bout whose window is being opened: it lights up, so nobody clicks twice. */
  let openingMatchId = $state<number | null>(null);
  /** The tatami of the panel opened inside this page (where no window can be opened). */
  let controlTatami = $state(1);

  async function handleOpenMatchControl(match: DetailBaganItem) {
    if (openingMatchId === match.id) return;
    openingMatchId = match.id;
    try {
      await openMatchControl(match);
    } finally {
      setTimeout(() => {
        if (openingMatchId === match.id) openingMatchId = null;
      }, 700);
    }
  }

  async function openMatchControl(match: DetailBaganItem) {
    let targetTatamiNum = 1;
    if (activeRole && activeRole.startsWith("admin_tatami_")) {
      targetTatamiNum = parseInt(activeRole.replace("admin_tatami_", ""), 10) || 1;
    } else {
      targetTatamiNum = await tatamiToOpen(match);
    }
    controlTatami = targetTatamiNum;

    try {
      await invoke("open_control_panel_window", {
        matchId: match.id,
        baganId: match.bagan_id || baganId,
        tatami: targetTatamiNum,
      });
    } catch (err) {
      // Licensed module locked: say so, and do not fall back to opening the panel another way.
      if (isLicenseError(err)) {
        onShowToast(errorText(err), "error");
        openLicensePanel();
        return;
      }
      console.warn("Tauri open_control_panel_window failed, fallback to window.open or in-page:", err);
      if (typeof window !== "undefined" && window.open) {
        window.open(
          withHostParam(`/control-panel?matchId=${match.id}&baganId=${match.bagan_id || baganId}&tatami=${targetTatamiNum}`),
          "control_panel",
          "width=1366,height=820"
        );
      } else {
        activeMatchForControl = match;
      }
    }
  }

  let originalMatchups: typeof editedMatchups = {};
  let isEditDirty = $derived(
    isEditMode && (editBaganName.trim() !== displayBaganName.trim() || changedSlots(originalMatchups, editedMatchups).length > 0)
  );

  async function enterEditMode() {
    editBaganName = displayBaganName;
    originalMatchups = supportsSlotEditing
      ? Object.fromEntries(matches.map((m) => [m.id, { atlet1_id: m.atlet1_id ?? null, atlet2_id: m.atlet2_id ?? null }]))
      : {};
    editedMatchups = structuredClone(originalMatchups);
    categoryAthletes = [];
    if (supportsSlotEditing) {
      const id = baganId;
      try {
        const [list, ...others] = await Promise.all([
          invoke<EnrichedAtletItem[]>("get_athletes_for_bagan", { baganId }),
          ...tabs
            .filter((t) => t.value !== id && t.label !== "Repechage")
            .map((t) => invoke<DetailBaganItem[]>("get_detail_bagan", { baganId: t.value })),
        ]);
        if (id !== baganId) return;
        categoryAthletes = list;
        placedElsewhere = others.flat().flatMap((m) => [m.atlet1_id ?? 0, m.atlet2_id ?? 0]);
      } catch (e) {
        onShowToast(t("Daftar atlet belum bisa dimuat, jadi susunan belum bisa diubah. {e}", { e: reason(e) }), "error");
        return;
      }
    }
    userZoom = null;
    isEditMode = true;
  }

  function cancelEditMode() {
    isEditMode = false;
    editedMatchups = {};
    userZoom = null;
    // Results that came in meanwhile were kept off the screen.
    refreshSoon();
  }

  async function saveEditMode(): Promise<boolean> {
    if (!editBaganName.trim()) {
      onShowToast(t("Nama bagan belum diisi."), "error");
      return false;
    }
    if (!isEditDirty) {
      cancelEditMode();
      return true;
    }
    isSavingEdit = true;
    try {
      await invoke("update_bagan_details", {
        baganId,
        namaBagan: editBaganName.trim(),
        matchups: changedSlots(originalMatchups, editedMatchups) satisfies UpdateMatchAthletesInput[],
      });
      await loadBracketData();
      isEditMode = false;
      userZoom = null;
      onBaganUpdated?.();
      onShowToast(t("Perubahan bagan disimpan"), "success");
      return true;
    } catch (err) {
      // Stay in edit mode with the operator's changes; nothing was saved.
      onShowToast(t("Perubahan bagan belum tersimpan. {err}", { err: reason(err) }), "error");
      return false;
    } finally {
      isSavingEdit = false;
    }
  }

  async function resolveLogos(paths: (string | null | undefined)[]) {
    for (const path of new Set(paths)) {
      if (!path || logoMap[path]) continue;
      if (/^(https?:|data:|\/img\/)/.test(path)) {
        logoMap[path] = path;
        continue;
      }
      try {
        const dataUrl = await invoke<string | null>("get_media_data_url", { relativePath: path });
        if (dataUrl) {
          logoMap[path] = dataUrl;
          continue;
        }
      } catch {
        // Not running in Tauri desktop or IPC unavailable, fallback to HTTP
      }
      if (hostUrl) {
        logoMap[path] = `${hostUrl.replace(/\/$/, "")}/media/${path.replace(/^\//, "")}`;
      }
    }
  }

  // App Theme state: Dark mode by default for desktop app, white for print
  let isDarkMode = $state(true);

  /**
   * Bracket/festival print the light paper page. Round robin prints its screen view, so
   * render it in the light palette for the duration of the print dialog.
   */
  function printBagan() {
    if (isRoundRobin && isDarkMode) {
      flushSync(() => (isDarkMode = false));
      window.addEventListener("afterprint", () => (isDarkMode = true), { once: true });
    }
    printWithOrientation("landscape", "5mm");
  }

  // Group matches by round (1 = Babak 16 Besar, 2 = Perempat Final, 3 = Semi Final, 4 = Final)
  let rounds = $derived(groupRounds(matches));

  // Main elimination tree rounds (1 to 4)
  let elimRounds = $derived(rounds.filter(([r]) => r <= 4));

  // Unified bagan completion progress (0% - 100%), aligned with backend get_bagan_by_id counts
  let completionStats = $derived.by(() => {
    if (isRoundRobin && roundRobinData) {
      const total = Math.max(0, roundRobinData.total_matches || 0);
      const finished = Math.min(total, Math.max(0, roundRobinData.finished_matches || 0));
      const pct = total > 0 ? Math.round((finished / total) * 100) : 0;
      return { finished, total, pct };
    }
    const info = currentBaganInfo;
    const total = Math.max(0, info?.total_matches ?? 0);
    const finished =
      total > 0
        ? Math.min(total, Math.max(0, info?.finished_matches ?? finishedHere))
        : 0;
    const hasPodium = !!(info?.juara_1_id || info?.juara_3a_id || info?.juara_3b_id);
    const pct = total > 0 ? Math.round((finished / total) * 100) : hasPodium ? 100 : 0;
    return { finished, total, pct };
  });

  let poolCount = $derived.by(() => {
    const p = currentBaganInfo?.pool ?? 1;
    if (p === 2 || p === 4) return p;
    const name = (displayBaganName || "").toLowerCase();
    if (
      name.includes("pool a") ||
      name.includes("pool b") ||
      name.includes("pool 1") ||
      name.includes("pool 2") ||
      name.includes("2 pool")
    ) {
      return 2;
    }
    if (
      name.includes("pool c") ||
      name.includes("pool d") ||
      name.includes("4 pool")
    ) {
      return 4;
    }
    return 1;
  });

  let isFinalBagan = $derived.by(() => {
    if (currentBaganInfo?.pool === 0) return true;
    const name = (displayBaganName || "").toUpperCase().trim();
    return name.endsWith("- FINAL") || name.endsWith("FINAL");
  });


  // Shared bracket metadata + Hasil Juara (same rules as the booklets; see bracket_layout.ts)
  let bracketMeta = $derived({
    poolCount,
    isFinalBagan,
    isRepechageBagan,
    baganName: displayBaganName,
  });
  // A category with a referchange takes its bronze from the referchange only
  let podium = $derived(computePodium(matches, bracketMeta, dbPodium, !isRepechageBagan && !!repechageInfo?.repechage_bagan_id));

  // Zoom: fits the window until somebody zooms
  let viewportEl = $state<HTMLDivElement | null>(null);
  let viewportWidth = $state(0);
  let viewportHeight = $state(0);
  let userZoom = $state<number | null>(null);

  let skipped = $derived(isEditMode ? 0 : emptyRounds(matches, bracketMeta, currentBaganInfo?.total_matches ?? 0));
  let fit = $derived(fitTree(viewportWidth - 34, viewportHeight - 34, 4 - skipped, isEditMode));
  let zoom = $derived(userZoom ?? fit.scale);

  function zoomBy(step: number) {
    userZoom = Math.max(0.5, Math.min(2.5, Math.round((zoom + step) * 20) / 20));
  }
  const zoomIn = () => zoomBy(0.15);
  const zoomOut = () => zoomBy(-0.15);

  function handleWheel(e: WheelEvent) {
    if (isRoundRobin || isFestivalBagan) return;
    if (e.ctrlKey || e.metaKey) {
      e.preventDefault();
      if (e.deltaY < 0) {
        zoomIn();
      } else {
        zoomOut();
      }
    }
  }

  let lastQuestion = 0;
  let lastAnswer = 0;

  /**
   * Reads the bracket. Another bracket takes the place of the old one once all of it has been read;
   * the same bracket again (a result came in) only changes what is different.
   */
  async function loadBracketData() {
    const id = baganId;
    const mine = ++lastQuestion;
    const maybe = <T,>(command: string) => invoke<T | null>(command, { baganId: id }).catch(() => null);
    try {
      const [list, info, saved, repechage, roundRobin] = await Promise.all([
        invoke<DetailBaganItem[]>("get_detail_bagan", { baganId: id }),
        maybe<BaganItem>("get_bagan_by_id"),
        maybe<BaganPodium>("get_bagan_podium"),
        maybe<RepechageInfo>("get_repechage_info"),
        maybe<RoundRobinData>("get_round_robin_data"),
      ]);
      // Another bracket was chosen meanwhile, or a newer answer is already there.
      if (id !== baganId || mine < lastAnswer) return;
      if (info?.round_robin && !roundRobin) throw new Error(t("Klasemen belum bisa dibaca."));
      lastAnswer = mine;
      const isOther = shownId !== id;
      const before = matches;
      if (isOther) {
        from = comingFrom(shownId, id);
        userZoom = null;
        isEditMode = false;
        editedMatchups = {};
        viewportEl?.scrollTo(0, 0);
      }
      matches = list;
      currentBaganInfo = info ?? baganInfo;
      dbPodium = saved;
      repechageInfo = repechage;
      roundRobinData = roundRobin;
      loadError = "";
      isSlow = false;
      shownId = id;
      resolveLogos([
        ...list.flatMap((m) => [m.atlet1_logo, m.atlet2_logo]),
        ...[saved?.j1, saved?.j2, saved?.j3a, saved?.j3b].map((p) => p?.logo),
      ]);
      if (!isOther) {
        await tick();
        showChanges(before, list);
      }
    } catch (err) {
      if (id !== baganId || mine < lastAnswer) return;
      console.error("Gagal memuat detail bagan:", err);
      // Keep whatever was shown before; never substitute stand-in athletes.
      if (shownId === id) onShowToast(t("Bagan belum bisa dimuat ulang. {err}", { err: reason(err) }), "error");
      else loadError = reason(err);
    }
  }

  /** From the side it was chosen from: the tabs lie beside each other, the list goes down. */
  function comingFrom(old: number | null, id: number) {
    if (old === null) return { x: 0, y: 0 };
    const at = (b: number) => tabs.findIndex((t) => t.value === b);
    if (at(old) >= 0 && at(id) >= 0) return { x: at(id) > at(old) ? 72 : -72, y: 0 };
    const place = (b: number) => allBagans.findIndex((x) => x.id === b);
    return { x: 0, y: place(id) > place(old) ? 56 : -56 };
  }

  /** A result came in: that bout, and the one its winner moves on to, light up once. */
  function showChanges(before: DetailBaganItem[], after: DetailBaganItem[]) {
    if (isCalm() || !viewportEl) return;
    const old = new Map(before.map((m) => [m.id, m]));
    for (const m of after) {
      const was = old.get(m.id);
      if (!was || (was.selesai === m.selesai && was.atlet1_id === m.atlet1_id && was.atlet2_id === m.atlet2_id)) continue;
      viewportEl.querySelector(`[data-match="${m.id}"]`)?.animate(
        { boxShadow: ["0 0 0 0 rgb(251 191 36 / 0.9)", "0 0 0 10px rgb(251 191 36 / 0)"], scale: ["1", "1.04", "1"] },
        { duration: 700, easing: "cubic-bezier(0.2, 0.8, 0.3, 1)" }
      );
    }
  }

  // Results can come from several mats at once: reading once every 300 ms is enough.
  let refreshTimer: ReturnType<typeof setTimeout> | null = null;
  function refreshSoon() {
    if (refreshTimer) return;
    refreshTimer = setTimeout(() => {
      refreshTimer = null;
      if (!isEditMode) loadBracketData(); // do not throw away the operator's unsaved edits
    }, 300);
  }

  $effect(() => {
    if (!baganId) return;
    loadError = "";
    untrack(loadBracketData);
    // Usually it is there at once: bones that only flash by are worse than none.
    const slow = setTimeout(() => (isSlow = pending), 160);
    return () => clearTimeout(slow);
  });

  onMount(() =>
    registerUnsavedGuard({ label: t("Bagan", { ctx: "satu" }), isDirty: () => isEditDirty, save: saveEditMode })
  );

  let menuItems = $derived<MenuItem[]>([
    { label: supportsSlotEditing ? t("Ubah nama atau susunan atlet") : t("Ganti nama bagan"), run: enterEditMode },
    ...(isRoundRobin || isRepechageBagan || isFestivalBagan || !repechageInfo
      ? []
      : repechageInfo.repechage_bagan_id
        ? [
            {
              label: t("Buat ulang repechage"),
              run: () => requestGenerateRepechage(true),
              off: repechageInfo.can_generate ? undefined : (hostWords(repechageInfo.blocked_reason ?? "") || t("Partai repechage sudah dimainkan")),
            },
          ]
        : repechageInfo.can_generate || isBobBagan
          ? []
          : [{ label: t("Buat repechage"), run: () => {}, off: hostWords(repechageInfo.blocked_reason ?? "") || t("Belum bisa dibuat") }]),
    ...(canDeleteBagan ? [{ label: t("Hapus bagan"), run: openDeleteBagan, danger: true }] : []),
  ]);

  onMount(() => {
    initLiveSync(hostUrl);
    const unsubLive = subscribeLiveSync(() => {
      liveSyncVersion++;
    });
    // Results saved on another laptop (or while this one was offline) arrive over the LAN.
    const unsubBracket = subscribeBracketUpdates(refreshSoon);

    const handleKeyDown = (e: KeyboardEvent) => {
      if (isRoundRobin || isFestivalBagan) return;
      if (e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement) return;
      if (!e.ctrlKey && !e.metaKey) return;
      if (e.key === "+" || e.key === "=") zoomIn();
      else if (e.key === "-" || e.key === "_") zoomOut();
      else if (e.key === "0") userZoom = null;
      else return;
      e.preventDefault();
    };
    window.addEventListener("keydown", handleKeyDown);

    return () => {
      unsubLive();
      unsubBracket();
      if (refreshTimer) clearTimeout(refreshTimer);
      window.removeEventListener("keydown", handleKeyDown);
    };
  });
</script>

{#if activeMatchForControl}
  <!-- Match control: nothing may move under fast presses (src/lib/punch.ts) -->
  <div class="contents" data-still>
  <ControlPanelView
    match={activeMatchForControl}
    baganInfo={currentBaganInfo}
    baganName={displayBaganName || baganName || currentBaganInfo?.nama_bagan || ""}
    eventName={eventName}
    tatamiNumber={activeRole && activeRole.startsWith("admin_tatami_") ? (parseInt(activeRole.replace("admin_tatami_", ""), 10) || 1) : controlTatami}
    hostUrl={hostUrl}
    logoMap={logoMap}
    allMatchesInBagan={matches}
    onBack={() => { activeMatchForControl = null; }}
    onSave={handleSaveMatchResult}
    onLoadMatch={handleLoadMatchInControl}
  />
  </div>
{:else}
<div class="h-full flex flex-col p-4 select-none {isDarkMode ? 'bg-[#14161b] text-zinc-200' : 'bg-slate-100 text-slate-800'} overflow-hidden font-sans print-sheet {isRoundRobin ? '' : 'has-paper-print'}">
  <div class="no-print mb-3 shrink-0 min-h-[46px] flex flex-wrap items-center gap-x-3 gap-y-2">
    {#if isEditMode}
      {#if currentBaganInfo?.kode}
        <span class="h-10 px-3 rounded-xl bg-white/[0.06] text-sm font-bold text-zinc-200 tabular-nums flex items-center shrink-0">{currentBaganInfo.kode}</span>
      {/if}
      <input
        type="text"
        bind:value={editBaganName}
        disabled={isSavingEdit}
        aria-label={t("Nama bagan")}
        class="flex-1 min-w-60 h-10 text-sm font-bold px-3.5 rounded-xl bg-[#111215] text-white border border-white/[0.14] focus:border-white outline-none transition-colors select-text"
      />
      {#if supportsLateEntry}
        <button type="button" onclick={openLateModal} disabled={isSavingEdit} class="h-10 px-3.5 rounded-xl border border-white/[0.1] bg-white/[0.04] text-zinc-200 hover:bg-white/[0.08] hover:text-white text-sm font-semibold flex items-center gap-2 transition-colors cursor-pointer disabled:opacity-40 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/50 shrink-0">
          <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M12 5v14M5 12h14" /></svg>
          {t("Atlet terlambat")}
        </button>
      {/if}
      <button type="button" onclick={cancelEditMode} disabled={isSavingEdit} class="h-10 px-3.5 rounded-xl border border-white/[0.1] bg-white/[0.04] text-zinc-200 hover:bg-white/[0.08] hover:text-white text-sm font-semibold flex items-center gap-2 transition-colors cursor-pointer disabled:opacity-40 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/50 shrink-0">{t("Batal")}</button>
      <button type="button" onclick={saveEditMode} disabled={isSavingEdit} class="{isSavingEdit ? 'working' : ''} h-10 px-4 rounded-xl bg-white text-black hover:bg-zinc-200 text-sm font-bold flex items-center gap-2 transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/60 focus-visible:ring-offset-2 focus-visible:ring-offset-[#14161b] shrink-0">
        {#key isSavingEdit}<span in:pop class="relative">{isSavingEdit ? t("Menyimpan…") : t("Simpan")}</span>{/key}
      </button>
    {:else}
      {#if tabs.length > 0}
        <Segmented label={t("Bagan nomor tanding ini")} options={tabs} value={baganId} onpick={(id) => onSelectBagan?.(id)} />
      {/if}
      <div class="contents {loadError || (pending && isSlow) ? '*:invisible' : ''}" inert={pending}>
      {#if tabs.length === 0 && mainBaganId && mainBaganId !== baganId}
        <button type="button" onclick={() => mainBaganId && onSelectBagan?.(mainBaganId)} class="h-10 px-3.5 rounded-xl border border-white/[0.1] bg-white/[0.04] text-zinc-200 hover:bg-white/[0.08] hover:text-white text-sm font-semibold flex items-center gap-2 transition-colors cursor-pointer disabled:opacity-40 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/50 shrink-0">
          <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M15 19l-7-7 7-7" /></svg>
          {t("Bagan utama")}
        </button>
      {/if}

      <div class="flex items-center gap-3 mr-auto">
        <div
          class="w-28 h-2 rounded-full overflow-hidden bg-white/[0.1] shrink-0"
          role="progressbar"
          aria-label={t("Partai selesai")}
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={completionStats.pct}
        >
          <div
            class="h-full rounded-full origin-left transition-[transform,background-color] duration-500 ease-out motion-reduce:transition-none {completionStats.pct === 100 ? 'bg-emerald-400' : 'bg-sky-400'}"
            style="transform: scaleX({completionStats.pct / 100})"
          ></div>
        </div>
        <span class="text-sm font-semibold text-zinc-300 tabular-nums whitespace-nowrap">
          {#if completionStats.total > 0}
            {t("{finished} dari {n} partai selesai", { finished: completionStats.finished, n: completionStats.total })}
          {:else}
            {completionStats.pct === 100 ? t("Selesai") : t("Belum ada partai")}
          {/if}
        </span>
      </div>

      {#if !isRoundRobin && !isRepechageBagan && !isFestivalBagan && repechageInfo?.can_generate && !repechageInfo.repechage_bagan_id}
        <button type="button" onclick={() => requestGenerateRepechage(false)} class="h-10 px-4 rounded-xl bg-white text-black hover:bg-zinc-200 text-sm font-bold flex items-center gap-2 transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/60 focus-visible:ring-offset-2 focus-visible:ring-offset-[#14161b] shrink-0">{t("Buat repechage")}</button>
      {/if}

      <div class="ml-auto flex flex-wrap items-center gap-2">
      {#if isFestivalBagan}
        <Segmented
          label={t("Susunan grup")}
          options={[{ value: "quadrant", label: t("Kotak") }, { value: "bands", label: t("Baris") }]}
          value={currentBaganInfo?.layout_type === "bands" ? "bands" : "quadrant"}
          onpick={handleUpdateLayoutType}
        />
      {:else if !isRoundRobin && elimRounds.length > 0}
        <div class="flex items-center h-10 px-1 rounded-xl border border-white/[0.1] bg-[#111215] shrink-0" role="group" aria-label={t("Ukuran tampilan")}>
          <button type="button" onclick={zoomOut} disabled={zoom <= 0.5} title={t("Perkecil (Ctrl -)")} aria-label={t("Perkecil")} class="w-9 h-8 rounded-lg flex items-center justify-center text-zinc-300 hover:text-white hover:bg-white/[0.1] transition-colors cursor-pointer disabled:opacity-30 disabled:cursor-default focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/50">
            <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" d="M5 12h14" /></svg>
          </button>
          <button type="button" onclick={zoomIn} disabled={zoom >= 2.5} title={t("Perbesar (Ctrl +)")} aria-label={t("Perbesar")} class="w-9 h-8 rounded-lg flex items-center justify-center text-zinc-300 hover:text-white hover:bg-white/[0.1] transition-colors cursor-pointer disabled:opacity-30 disabled:cursor-default focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/50">
            <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" d="M12 5v14M5 12h14" /></svg>
          </button>
          {#if userZoom !== null}
            <button in:pop type="button" onclick={() => (userZoom = null)} title={t("Paskan ke layar (Ctrl 0)")} class="h-8 px-2.5 rounded-lg text-sm font-semibold text-zinc-200 hover:text-white hover:bg-white/[0.1] transition-colors cursor-pointer whitespace-nowrap focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/50">
              {t("Paskan")}
            </button>
          {/if}
        </div>
      {/if}

      <button type="button" onclick={printBagan} title={t("Kertas A4 mendatar")} class="h-10 px-3.5 rounded-xl border border-white/[0.1] bg-white/[0.04] text-zinc-200 hover:bg-white/[0.08] hover:text-white text-sm font-semibold flex items-center gap-2 transition-colors cursor-pointer disabled:opacity-40 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/50 shrink-0">
        <svg class="w-4 h-4 text-zinc-400" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M7 8V3h10v5M7 17H5a2 2 0 01-2-2v-5a2 2 0 012-2h14a2 2 0 012 2v5a2 2 0 01-2 2h-2M7 14h10v7H7z" /></svg>
        {t("Cetak")}
      </button>
      <MoreMenu items={menuItems} />
      </div>
      </div>
    {/if}
  </div>

  {#if isEditMode && supportsSlotEditing && unplacedAthletes.length > 0}
    <div transition:slide={{ duration: isCalm() ? 0 : 200 }} class="no-print shrink-0">
      <div class="mb-3 px-3.5 py-2.5 rounded-xl border bg-amber-500/10 border-amber-500/30 flex flex-wrap items-center gap-2 text-sm">
        <span class="font-bold text-amber-200">{t("Belum masuk bagan")}</span>
        {#each unplacedAthletes as a (a.id)}
          <span in:pop class="px-2.5 py-1 rounded-lg bg-black/30 text-amber-100 font-semibold">{a.nama_atlet}</span>
        {/each}
      </div>
    </div>
  {/if}

  <!-- Print-Only Header for Round-Robin (non-RR brackets print via BracketPaperPage single source of truth) -->
  {#if isRoundRobin}
    <div class="hidden print:flex relative items-center justify-center pb-2.5 pt-1 border-b-2 border-slate-900 mb-3 shrink-0">
      <div class="absolute left-1 top-1 flex items-center space-x-2 shrink-0">
        <img src={FORKI_LOGO_DATA_URL} alt={t("Logo FORKI")} class="h-8 w-auto max-w-[34px] max-h-8 object-contain shrink-0" />
        <div class="h-6 w-[1.2px] bg-slate-300 shrink-0"></div>
        <img src={AMBRILINDO_LOGO_DATA_URL} alt={t("Logo Ambrilindo")} class="h-5 w-auto max-w-[100px] max-h-5 object-contain shrink-0" />
      </div>
      <div class="text-center w-full px-36">
        <h1 class="text-lg font-black text-slate-950 tracking-tight uppercase leading-tight truncate">
          {#if currentBaganInfo?.kode}({currentBaganInfo?.kode}){/if}
          {displayBaganName}
        </h1>
        <p class="text-[11px] font-bold text-slate-800 mt-0.5 flex items-center justify-center gap-1.5 flex-wrap">
          <span>{eventName || "AMBRILINDO KARATE CHAMPIONSHIP"}</span>
          {#if eventVenue}<span>•</span><span>{eventVenue}</span>{/if}
          {#if eventDate}<span>•</span><span>{eventDate}</span>{/if}
        </p>
      </div>
    </div>
  {/if}

  <!-- Interactive Bracket Tree Viewport -->
  <div
    bind:this={viewportEl}
    bind:clientWidth={viewportWidth}
    bind:clientHeight={viewportHeight}
    onwheel={handleWheel}
    class="bracket-viewport flex-1 overflow-auto scrollbar-thin relative {isDarkMode ? 'bg-[#101216] border-white/[0.06]' : 'bg-white/70 border-slate-200/80'} rounded-xl border"
    aria-busy={pending}
  >
    {#if loadError}
      <div class="h-full flex flex-col items-center justify-center text-center gap-4 p-6" role="alert">
        <p class="text-base font-bold text-white max-w-md">{t("Bagan belum bisa dimuat")}</p>
        <p class="text-sm text-zinc-300 max-w-md select-text break-words">{loadError}</p>
        <button type="button" onclick={() => { loadError = ""; loadBracketData(); }} class="h-10 px-4 rounded-xl bg-white text-black hover:bg-zinc-200 text-sm font-bold flex items-center gap-2 transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/60 focus-visible:ring-offset-2 focus-visible:ring-offset-[#14161b] shrink-0">{t("Coba lagi")}</button>
      </div>
    {:else if pending && isSlow}
      <BaganSkeleton kind={/ROUND.ROBIN/i.test(baganName) || baganInfo?.round_robin ? "table" : /FESTIVAL/i.test(baganName) ? "groups" : "tree"} />
    {/if}
    {#if shownId !== null && !loadError}
    {#key shownId}
    <div in:arrive|global={from} inert={pending} class="bagan-stage isolate {isRoundRobin && roundRobinData ? '' : isFestivalBagan || elimRounds.length === 0 ? 'h-full' : 'w-max min-w-full min-h-full p-4 grid place-content-center overflow-clip'}">
    {#if isRoundRobin && roundRobinData}
      <RoundRobinView
        data={roundRobinData}
        {matches}
        {eventName}
        {isDarkMode}
        {resolveTatamiNumber}
        onOpenMatch={handleOpenMatchControl}
        onDecideTie={handleDecideRoundRobinTie}
      />
    {:else if isFestivalBagan}
      <!-- Rows need more height than the window with many groups: then it scrolls. -->
      <div class="festival-canvas-wrapper w-full h-full max-w-[1064px] mx-auto p-1 overflow-hidden" style="min-height: {currentBaganInfo?.layout_type === 'bands' ? festivalGroupCount * 250 : festivalGroupCount > 4 ? 900 : 0}px">
        <FestivalBracketSheet
          {baganId}
          baganKode={currentBaganInfo?.kode}
          categoryName={displayBaganName}
          discipline={displayBaganName.toLowerCase().includes("kata") ? "kata" : "kumite"}
          poolCount={festivalGroupCount}
          athletesCount={matches.length > 0 ? new Set(matches.flatMap(m => [m.atlet1_id, m.atlet2_id].filter(Boolean))).size : festivalGroupCount * 4}
          venue={eventVenue}
          {matches}
          layoutTemplate={currentBaganInfo?.layout_type || "quadrant"}
          showHeader={false}
          interactive={true}
          {isDarkMode}
          onMatchClick={handleOpenMatchControl}
          onNotReady={() => onShowToast(t("Final belum bisa dibuka, semifinalnya belum selesai"), "info")}
        />
      </div>
    {:else if elimRounds.length === 0 && isRepechageBagan}
      <!-- Repechage without bouts: each finalist beat only one opponent, so the bronze is direct -->
      <div class="h-full flex flex-col items-center justify-center text-center gap-5 p-6">
        <p class="text-lg font-bold text-white max-w-md">{t("Tidak ada partai, juara 3 sudah langsung didapat")}</p>
        <div class="flex flex-wrap justify-center gap-3">
          {#each [["3A", podium.j3a], ["3B", podium.j3b]] as [label, entry]}
            {@const e = entry as typeof podium.j3a}
            <div class="rounded-xl border px-4 py-3 text-left min-w-56 bg-[#181a20] border-white/[0.1]">
              <div class="text-sm font-bold text-amber-300">{t("Juara {label}", { label })}</div>
              <div class="mt-1 text-base font-bold text-white">{e.name}</div>
              <div class="text-sm text-zinc-300">{e.contingent}</div>
            </div>
          {/each}
        </div>
      </div>
    {:else if elimRounds.length === 0}
      <div class="h-full flex items-center justify-center p-6">
        <p class="text-lg font-bold text-white">{t("Bagan ini belum punya partai")}</p>
      </div>
    {:else}
      <div style="width: {fit.width * zoom}px; height: {fit.height * zoom}px;">
        <div
          class="relative origin-top-left transition-transform duration-150 ease-out motion-reduce:transition-none"
          style="transform: scale({zoom}); width: {fit.width}px; height: {fit.height}px;"
        >
          <BracketTree
            {matches}
            meta={bracketMeta}
            {podium}
            theme={isDarkMode ? "dark" : "light"}
            interactive
            {logoMap}
            isEditMode={isEditMode && supportsSlotEditing}
            bind:editedMatchups
            {categoryAthletes}
            {tatamis}
            {liveSyncVersion}
            onMatchClick={handleOpenMatchControl}
            highlightMatchId={openingMatchId}
            clickHint={t("Buka partai ini")}
            colWidth={fit.colWidth}
            cardScale={fit.cardScale}
            podiumScale={isEditMode ? 1 : Math.min(1.4, fit.cardScale)}
            skipRounds={skipped}
            emptyName={(m, side) => emptySlotName(matches, bracketMeta, skipped, m, side)}
          />
        </div>
      </div>
    {/if}
    </div>
    {/key}
    {/if}
  </div>
</div>
{/if}

<!-- Print-only page: identical to the bracket pages in the results/tatami booklets -->
{#if !isRoundRobin && matches.length > 0}
  <div class="bagan-print-page" aria-hidden="true">
    <BracketPaperPage
      kind={isFestivalBagan ? "festival" : "elim"}
      {matches}
      categoryName={displayBaganName}
      baganKode={currentBaganInfo?.kode}
      {eventName}
      {eventVenue}
      {eventDate}
      {logoMap}
      meta={bracketMeta}
      {podium}
      festivalGroupCount={festivalGroupCount}
      festivalLayout={currentBaganInfo?.layout_type || "quadrant"}
      widthMm={287}
      heightMm={200}
    />
  </div>
{/if}

{#if showRepechageConfirm && repechageInfo}
  <Dialog
    title={repechageConfirmRegenerate ? t("Buat ulang repechage?") : t("Buat repechage?")}
    submit={repechageConfirmRegenerate ? t("Buat ulang") : t("Buat repechage")}
    submitting={t("Membuat…")}
    busy={isGeneratingRepechage}
    error={repechageError}
    onclose={() => (showRepechageConfirm = false)}
    onsubmit={confirmGenerateRepechage}
  >
    <div class="grid sm:grid-cols-2 gap-3">
      {#each [[t("Juara 3A"), repechageInfo.finalist1_name, repechageInfo.pool_a_losers], [t("Juara 3B"), repechageInfo.finalist2_name, repechageInfo.pool_b_losers]] as const as [medal, finalist, losers] (medal)}
        <section class="rounded-xl border border-white/[0.1] bg-[#111215] px-4 py-3">
          <h4 class="text-base font-bold text-amber-300">{medal}</h4>
          <p class="mt-2 text-sm text-zinc-300">{t("Kalah dari {name}", { name: finalist ?? "finalis" })}</p>
          <ul class="mt-1.5 space-y-1 text-sm font-semibold text-white">
            {#each losers as name, i (i)}<li>{name}</li>{:else}<li>{t("Tidak ada")}</li>{/each}
          </ul>
        </section>
      {/each}
    </div>
    {#if repechageConfirmRegenerate}
      <p class="mt-4 text-sm text-amber-200">{t("Susunan repechage yang sekarang diganti.")}</p>
    {/if}
  </Dialog>
{/if}

{#if lateModalOpen}
  <Dialog title={t("Atlet terlambat")} submit={t("Tambahkan")} busy={lateSaving} error={lateError} onclose={() => (lateModalOpen = false)} onsubmit={saveLateAthlete}>
    <div class="space-y-4">
      <div>
        <label for="late-name" class={LABEL}>{t("Nama atlet")}</label>
        <input data-first id="late-name" type="text" bind:value={lateName} oninput={() => (lateError = "")} autocomplete="off" class="{FIELD} font-semibold uppercase" />
      </div>
      <div>
        <label for="late-utusan" class={LABEL}>{t("Kontingen", { ctx: "satu" })}</label>
        <FuzzySelect id="late-utusan" bind:value={lateUtusanId} items={lateUtusanList.map((u) => ({ value: u.id, label: u.nama_utusan }))} placeholder={t("Pilih kontingen")} allowClear clearLabel={t("Tanpa kontingen")} clearValue={null} class="w-full" />
      </div>
      <div>
        <label for="late-perguruan" class={LABEL}>{t("Perguruan", { ctx: "satu" })}</label>
        <FuzzySelect id="late-perguruan" bind:value={latePerguruanId} items={latePerguruanList.map((p) => ({ value: p.id, label: p.nama_perguruan }))} placeholder={t("Pilih perguruan")} allowClear clearLabel={t("Tanpa perguruan")} clearValue={null} class="w-full" />
      </div>
    </div>
  </Dialog>
{/if}

{#if showDeleteBagan}
  <DeleteDialog
    name={isRepechageBagan ? "repechage" : t("bagan {displayBaganName}", { displayBaganName })}
    lost={[
      ...(doomed.length > 1 ? [t("{n} bagan nomor tanding ini: {list}", { n: doomed.length, list: (tabs.length ? tabs.map((t) => t.label) : doomed.map((b) => b.kode ?? "")).join(", ") })] : []),
      ...(doomedBouts > 0 ? [t("Hasil {n} partai yang sudah selesai", { n: doomedBouts })] : doomed.length > 1 ? [] : [t("Susunan partainya")]),
    ]}
    kept={isRepechageBagan
      ? [t("Bagan utama"), t("Juara 3 kembali ke yang kalah di semifinal")]
      : isSingleDelete
        ? [t("Data atlet"), t("Bagan yang lain")]
        : [t("Atletnya tetap terdaftar dan bisa di-drawing lagi")]}
    agree={doomedBouts > 0 || deleteRefused ? t("Hasil pertandingan boleh ikut terhapus") : ""}
    busy={isDeletingBagan}
    error={deleteBaganError}
    onclose={() => (showDeleteBagan = false)}
    onconfirm={deleteThisBagan}
  />
{/if}

<style>
  .bagan-print-page {
    display: none;
  }

  @media print {
    /* Printed while it is still coming in: complete all the same. */
    .bagan-stage {
      opacity: 1 !important;
      translate: none !important;
    }
    @page {
      size: A4 landscape;
      margin: 5mm;
    }
    :global(.no-print) {
      display: none !important;
    }
    /* The screen view stays on screen; the paper page is what gets printed. */
    .print-sheet.has-paper-print {
      display: none !important;
    }
    .bagan-print-page {
      display: block !important;
      position: fixed;
      top: 0;
      left: 0;
    }
    /* Round robin prints its screen view: let it flow instead of clipping to the viewport. */
    .print-sheet:not(.has-paper-print),
    .print-sheet:not(.has-paper-print) .bracket-viewport {
      height: auto !important;
      overflow: visible !important;
      padding: 0 !important;
      border: none !important;
      background: #ffffff !important;
    }
  }
</style>
