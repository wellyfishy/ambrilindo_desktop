<script lang="ts">
  import { cellDisplayName, missingSplitParts, splitPartShare, SPLIT_PART_LABEL, MIN_SPLIT_ENTRIES } from "$lib/timetable_split";
  import { onMount, tick, type Snippet } from "svelte";
  import { slide } from "svelte/transition";
  import { bonesOut, deal, flyCards, glideMark, isCalm, keepCards, pop, popOut } from "$lib/motion";
  import { dayName, readStartTime, saveStartTime } from "$lib/timetable_helpers";
  import TimetableSkeleton from "$lib/components/TimetableSkeleton.svelte";
  import { registerUnsavedGuard } from "$lib/unsavedGuard.svelte";
  import { invoke } from "$lib/api_client";
  import { printWithOrientation } from "$lib/print_helper";
  import RosterSheet from "$lib/components/RosterSheet.svelte";
  import TatamiRosterSheet from "$lib/components/TatamiRosterSheet.svelte";
  import RosterSettingsFields from "$lib/components/RosterSettingsFields.svelte";
  import { classLabel, dayWarnings, type DayWarning } from "$lib/roster_sheet";
  import { applyTiming, makeRoster, notPlayed, readSchedule } from "$lib/roster_adapter";
  import { loadRosterData, syncFestivalTatamis } from "$lib/roster_data";
  import { overloadWarnings, validateSchedule } from "$lib/roster_scheduler";
  import { readRosterSettings, saveRosterSettings, type RosterSettings } from "$lib/roster_settings";
  import {
    computeColumnTimes,
    customTextAthletes,
    customTextMatches,
    customTextMinutes,
    formatMinutesToTime,
    getAgeGroupRank,
    isFestivalText,
    isJedaText,
    isLunchText,
    parseTimeToMinutes,
    rowConflicts,
  } from "$lib/auto_schedule";
  import {
    computeDayConflicts,
    computeSessionNumbers,
    countUnscheduledCategories,
    isCategoryFullyScheduled,
    moveOrSwapCellAcrossDays,
    sessionNumberAt,
    type UnifiedConflict,
  } from "$lib/timetable_helpers";
  import type {
    AthleteConflictDetail,
    EnrichedTimetableCell,
    EnrichedTimetableDay,
    EnrichedTimetableRow,
    KopSurat,
    SaveTimetableCellInput,
    SaveTimetableDayInput,
    SaveTimetableRowInput,
    SplitPart,
    TatamiItem,
    TimetableCategoryOption,
    TimetableEditorData,
    TimetableProgressSummary,
    FestivalSessionTatami,
  } from "$lib/types";

  interface Props {
    eventId: number;
    eventName: string;
    hostAddress?: string;
    /** Columns of the skeleton, so it has the shape of the schedule that follows. */
    expectedTatamis?: number;
    onShowToast?: (msg: string) => void;
    onOpenCategoryBagan?: (categoryId: number, categoryName: string) => void;
  }

  let { eventId, eventName, expectedTatamis = 4, onShowToast, onOpenCategoryBagan }: Props = $props();

  // --- Main Data State ---
  /** The schedule of this event is read for the first time: skeleton. */
  let isLoading = $state(true);
  /** Read again after a save or reset: what is on screen stays. */
  let isRefreshing = $state(false);
  let loadFailed = $state(false);
  let gridEl = $state<HTMLElement | null>(null);
  let isSaving = $state(false);
  let isDirty = $state(false);
  /** Open "⋯" menu: of a category card, of a session, or of the page. */
  let menu = $state<{ kind: "cell" | "row" | "page"; rowIdx: number; tatamiId: number; opener: HTMLElement; style: string } | null>(null);

  // --- Confirmation Modal State (Explicit Bulletproof Confirmation) ---
  let showConfirmModal = $state(false);
  let isConfirmLoading = $state(false);
  let confirmModalConfig = $state<{
    action: "reset_all" | "delete_day" | "delete_tatami" | "clear_day" | "discard_changes" | null;
    title: string;
    message: string;
    confirmText: string;
    isDestructive: boolean;
    tatamiId?: number;
    dayId?: number;
  }>({
    action: null,
    title: "",
    message: "",
    confirmText: "Lanjutkan",
    isDestructive: true,
  });

  function openConfirmModal(config: {
    action: "reset_all" | "delete_day" | "delete_tatami" | "clear_day" | "discard_changes";
    title: string;
    message: string;
    confirmText?: string;
    isDestructive?: boolean;
    tatamiId?: number;
    dayId?: number;
  }) {
    confirmModalConfig = {
      action: config.action,
      title: config.title,
      message: config.message,
      confirmText: config.confirmText || "Lanjutkan",
      isDestructive: config.isDestructive !== false,
      tatamiId: config.tatamiId,
      dayId: config.dayId,
    };
    showConfirmModal = true;
  }

  function closeConfirmModal() {
    if (isConfirmLoading) return;
    showConfirmModal = false;
    confirmModalConfig.action = null;
  }

  async function handleExecuteConfirmedAction() {
    if (!confirmModalConfig.action || isConfirmLoading) return;
    isConfirmLoading = true;
    try {
      if (confirmModalConfig.action === "reset_all") {
        await invoke("reset_timetable", { eventId });
        moveSource = null;
        placeSource = null;
        notify("Seluruh jadwal dihapus.");
        showConfirmModal = false;
        await loadTimetable();
      } else if (confirmModalConfig.action === "delete_day") {
        if (!activeDay) return;
        if (activeDay.id > 0) {
          await invoke("delete_timetable_day", { dayId: activeDay.id });
        }
        days = days.filter((_, idx) => idx !== activeDayIndex);
        days.forEach((d, idx) => {
          d.order = idx;
          d.label = `Day ${idx + 1}`;
        });
        activeDayIndex = Math.max(0, Math.min(activeDayIndex, days.length - 1));
        moveSource = null;
        editIsFinal = true;
        markDirty();
        notify("Hari dihapus.");
        showConfirmModal = false;
      } else if (confirmModalConfig.action === "delete_tatami") {
        const tid = confirmModalConfig.tatamiId;
        if (tid) {
          await invoke("delete_tatami", { tatamiId: tid });
          tatamis = tatamis.filter((x) => x.id !== tid);
          days.forEach((d) => {
            d.rows.forEach((r) => {
              r.cells = r.cells.filter((c) => c.tatami_id !== tid);
              if (r.row_type === "slot") {
                r.conflicts = detectRowConflicts(r.cells);
              }
            });
          });
          if (moveSource?.tatamiId === tid) moveSource = null;
          editIsFinal = true;
          markDirty();
          notify("Tatami dihapus.");
        }
        showConfirmModal = false;
      } else if (confirmModalConfig.action === "clear_day") {
        if (activeDay) {
          activeDay.rows.forEach((r) => {
            if (r.row_type === "slot") {
              r.cells.forEach((c) => {
                c.nomor_tanding_id = null;
                c.nomor_tanding_nama = null;
                c.part = null;
                c.custom_text = "";
                c.atlet_count = 0;
                c.matches = 0;
                c.est_duration_minutes = 0;
                c.is_festival = false;
                c.is_break = false;
                c.progress_status = "belum_disentuh";
                c.progress_pct = 0;
                c.finished_matches = 0;
                c.remaining_matches = 0;
              });
              r.conflicts = [];
            }
          });
          if (moveSource?.dayIndex === activeDayIndex) moveSource = null;
          markDirty();
          notify(`${dayName(activeDay.label)} dikosongkan. Bisa diurungkan sebelum disimpan.`);
        }
        showConfirmModal = false;
      } else if (confirmModalConfig.action === "discard_changes") {
        showConfirmModal = false;
        moveSource = null;
        placeSource = null;
        autoResultBanner = null;
        await loadTimetable();
        notify("Perubahan yang belum disimpan dibuang.");
      }
    } catch (err: any) {
      notify(`Gagal menjalankan aksi: ${err?.message || err}`);
    } finally {
      isConfirmLoading = false;
    }
  }

  let tatamis = $state<TatamiItem[]>([]);
  let days = $state<EnrichedTimetableDay[]>([]);
  let categories = $state<TimetableCategoryOption[]>([]);
  /** Roster-format festival: per-tatami load for the single FESTIVAL session (null otherwise). */
  let festivalSession = $state<FestivalSessionTatami[] | null>(null);
  let kopSurat = $state<KopSurat | null>(null);
  let summary = $state<TimetableProgressSummary>({
    total_matches: 0,
    finished_matches: 0,
    remaining_matches: 0,
    running_categories_count: 0,
    finished_categories_count: 0,
    unstarted_categories_count: 0,
    total_categories_count: 0,
    overall_pct: 0,
    total_conflicts: 0,
    tatamis_live: [],
  });

  let activeDayIndex = $state(0);
  let startTimeStr = $state("08:00");
  let rosterSettings = $state<RosterSettings>(readRosterSettings(0));

  // --- Category Pool Sidebar State ---
  let isSidebarOpen = $state(true);
  let poolSearch = $state("");
  let poolGroupFilter = $state("ALL"); // 'ALL' | 'TOURNAMENT' | 'FESTIVAL' | or Age Group
  /** Only what still has to be scheduled (a search looks through everything). */
  let poolOnlyOpen = $state(true);

  // --- Auto-Jadwal Cerdas State ---
  let autoScheduleModalOpen = $state(false);
  let autoMoreOpen = $state(false);
  let autoIncludeFestival = $state(true);
  let autoIncludeIshoma = $state(true);
  let autoOverwriteExisting = $state(true);
  /** With more days: the open day only, or everything over all days. */
  let autoAllDays = $state(true);
  let autoWorking = $state(false);
  let autoSelectedAgeGroups = $state<Record<string, boolean>>({});
  let autoResultBanner = $state<{ title: string; summary: string; problems: string[] } | null>(null);
  let ntAthletesMap = $state<Record<number, string[]>>({});

  // --- Kop Surat Modal State ---
  let kopNama = $state("");
  let kopAlamat = $state("");
  let kopKontak = $state("");
  let kopLogo = $state<string | null>(null);

  // --- Quick Session Prompts State ---
  let festivalPromptOpen = $state(false);
  let festivalTitleInput = $state("FESTIVAL");
  let festivalAthletesInput = $state(15);

  let ishomaPromptOpen = $state(false);
  let ishomaTimeInput = $state("12:00 - 13:00");
  let ishomaTitleInput = $state("ISHOMA / ISTIRAHAT SIANG");

  // --- Print / Export Modals State ---
  let printMode = $state<"none" | "master" | "tatami">("none");

  // --- Conflict Modal ---
  let conflictModalOpen = $state(false);
  let conflictModalTitle = $state("Bentrok Jadwal Atlet");
  let conflictModalItems = $state<UnifiedConflict[]>([]);

  const ORDERED_GROUPS = [
    "Pra Usia Dini",
    "Usia Dini",
    "Pra Pemula",
    "Pemula",
    "Kadet",
    "Junior",
    "Under-21",
    "Senior",
    "Veteran",
    "Lainnya",
  ];

  function notify(msg: string) {
    if (onShowToast) onShowToast(msg);
  }

  /** What the page already shows (a card that travels): only read out, no message on screen. */
  let spoken = $state("");

  // --- Edits: undo, and cards that travel instead of jumping ---
  type EditStep = { days: EnrichedTimetableDay[]; dayIndex: number };
  let undoSteps = $state.raw<EditStep[]>([]);
  /** The schedule as it is after the last edit. */
  let lastDays: EnrichedTimetableDay[] = [];
  /** Undoing everything leads back to what is saved. */
  let undoReachesSaved = true;
  let editPending = false;
  /** This edit is already in the database (a day or tatami was removed): earlier steps no longer fit. */
  let editIsFinal = false;
  let keepBanner = false;

  function startUndoHere(isSaved: boolean) {
    lastDays = $state.snapshot(days) as EnrichedTimetableDay[];
    undoSteps = [];
    undoReachesSaved = isSaved;
  }

  /** Call right after changing `days`, before the page is redrawn. Edits of one click are one step. */
  function markDirty() {
    isDirty = true;
    if (editPending) return;
    editPending = true;
    const dayIndex = activeDayIndex;
    const before = gridEl && shownDay === activeDayIndex ? keepCards(gridEl.parentElement!.parentElement!) : null;
    void tick().then(() => {
      editPending = false;
      if (editIsFinal) startUndoHere(false);
      else {
        if (undoSteps.length >= 30) undoReachesSaved = false;
        undoSteps = [...undoSteps.slice(-29), { days: lastDays, dayIndex }];
        lastDays = $state.snapshot(days) as EnrichedTimetableDay[];
      }
      if (!keepBanner) autoResultBanner = null;
      editIsFinal = keepBanner = false;
      if (before && gridEl) flyCards(gridEl.parentElement!.parentElement!, before, gridEl);
    });
  }

  function undo() {
    const step = undoSteps.at(-1);
    if (!step || editPending || isSaving) return;
    const before = gridEl && step.dayIndex === activeDayIndex ? keepCards(gridEl.parentElement!.parentElement!) : null;
    undoSteps = undoSteps.slice(0, -1);
    days = structuredClone(step.days);
    lastDays = step.days;
    activeDayIndex = Math.min(step.dayIndex, days.length - 1);
    moveSource = null;
    placeSource = null;
    pickerTarget = null;
    splitTarget = null;
    autoResultBanner = null;
    isDirty = undoSteps.length > 0 || !undoReachesSaved;
    if (before) void tick().then(() => gridEl && flyCards(gridEl.parentElement!.parentElement!, before, gridEl));
  }

  /** A session that was just added: into view, and it arrives instead of being there. */
  async function showRow(rowIdx: number) {
    await tick();
    const row = gridEl?.querySelectorAll("tbody > tr")[rowIdx];
    row?.scrollIntoView({ block: "nearest" });
    if (row) deal([row], { y: 24 });
  }

  // --- "⋯" menus ---
  type MenuItem = { label: string; run: () => void; danger?: boolean; disabled?: boolean };

  function openMenuAt(e: MouseEvent, kind: "cell" | "row" | "page", rowIdx = 0, tatamiId = 0) {
    const opener = e.currentTarget as HTMLElement;
    const r = opener.getBoundingClientRect();
    const left = Math.max(8, Math.min(r.right - 240, window.innerWidth - 248));
    // Upwards when there is no room below.
    const place = r.bottom + 230 > window.innerHeight ? `bottom: ${window.innerHeight - r.top + 6}px` : `top: ${r.bottom + 6}px`;
    menu = { kind, rowIdx, tatamiId, opener, style: `left: ${left}px; ${place}` };
  }

  function closeMenu() {
    menu?.opener.focus();
    menu = null;
  }

  let menuItems = $derived.by((): MenuItem[] => {
    if (!menu || !activeDay) return [];
    const { kind, rowIdx, tatamiId } = menu;
    if (kind === "page") {
      return [
        { label: "Buang perubahan", run: promptDiscardChanges, disabled: !isDirty },
        { label: `Kosongkan ${dayName(activeDay.label)}`, run: promptClearDaySlots, disabled: activeDay.rows.length === 0, danger: true },
        { label: "Hapus seluruh jadwal", run: promptResetAllTimetable, danger: true },
      ];
    }
    if (kind === "row") {
      return [
        { label: "Naikkan", run: () => moveRow(rowIdx, "up"), disabled: rowIdx === 0 },
        { label: "Turunkan", run: () => moveRow(rowIdx, "down"), disabled: rowIdx === activeDay.rows.length - 1 },
        { label: "Sisipkan sesi di bawahnya", run: () => insertSlotRowAfter(rowIdx) },
        { label: activeDay.rows[rowIdx]?.row_type === "label" ? "Hapus istirahat" : "Hapus sesi", run: () => deleteRow(rowIdx), danger: true },
      ];
    }
    const cell = activeDay.rows[rowIdx]?.cells.find((x) => x.tatami_id === tatamiId);
    if (!cell) return [];
    const items: MenuItem[] = [{ label: "Pindahkan atau tukar", run: () => startMove(rowIdx, tatamiId) }];
    const id = cell.nomor_tanding_id;
    if (id) {
      if (onOpenCategoryBagan) items.push({ label: "Buka bagan", run: () => onOpenCategoryBagan(id, cell.nomor_tanding_nama || `Kategori #${id}`) });
      if (cell.part) items.push({ label: "Gabungkan lagi di sini", run: () => mergeSplit(rowIdx, tatamiId) });
      else if (!cell.is_festival && tatamis.length > 1 && cell.atlet_count >= MIN_SPLIT_ENTRIES && categories.some((x) => x.id === id)) items.push({ label: "Bagi ke 2 tatami", run: () => openSplit(rowIdx, tatamiId) });
    }
    if (id && days.length > 1) {
      const pinned = rosterSettings.pins[String(id)];
      items.push({ label: pinned ? `Lepas kunci Hari ${pinned}` : `Kunci di Hari ${activeDayIndex + 1}`, run: () => togglePin(id) });
    }
    items.push({ label: "Keluarkan dari jadwal", run: () => clearCell(rowIdx, tatamiId), danger: true });
    return items;
  });

  function menuKeys(e: KeyboardEvent) {
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    e.preventDefault();
    const all = [...(e.currentTarget as HTMLElement).querySelectorAll<HTMLButtonElement>("button:not(:disabled)")];
    const at = all.indexOf(document.activeElement as HTMLButtonElement);
    all[(at + (e.key === "ArrowDown" ? 1 : -1) + all.length) % all.length]?.focus();
  }

  // --- Data Loading ---
  let loadSeq = 0;
  let loadedEventId: number | null = null;

  async function loadTimetable() {
    if (!eventId) return;
    const seq = ++loadSeq;
    const id = eventId;
    const first = loadedEventId !== id;
    if (first) {
      // Nothing of the previous event stays on screen, or can be saved into this one.
      isLoading = true;
      loadedEventId = null;
      days = [];
      categories = [];
      tatamis = [];
      activeDayIndex = 0;
      isDirty = false;
      undoSteps = [];
      menu = null;
      startTimeStr = readStartTime(id);
      rosterSettings = readRosterSettings(id);
      moveSource = null;
      placeSource = null;
      autoResultBanner = null;
    } else isRefreshing = true;
    loadFailed = false;
    try {
      const data = await loadRosterData(id);
      // Another event was chosen meanwhile.
      if (seq !== loadSeq) return;
      loadedEventId = id;
      tatamis = data.tatamis;
      days = data.days;
      festivalSession = data.festival_session ?? null;
      categories = data.categories;
      summary = data.summary;
      kopSurat = data.kop_surat;
      ntAthletesMap = data.nt_athletes || {};

      if (kopSurat) {
        kopNama = kopSurat.nama_organisasi;
        kopAlamat = kopSurat.alamat;
        kopKontak = kopSurat.kontak;
        kopLogo = kopSurat.logo;
      } else {
        kopNama = eventName;
      }

      // Initialize selected age groups for auto-scheduler
      const ageSet: Record<string, boolean> = {};
      ORDERED_GROUPS.forEach((g) => (ageSet[g] = true));
      autoSelectedAgeGroups = ageSet;

      if (activeDayIndex >= days.length) {
        activeDayIndex = Math.max(0, days.length - 1);
      }
      isDirty = false;
      autoResultBanner = null;
      startUndoHere(true);
    } catch (err: any) {
      if (seq !== loadSeq) return;
      console.error("Gagal memuat jadwal:", err);
      if (first) {
        // No editing: an empty schedule must not be saved over the real one.
        loadFailed = true;
      } else {
        notify(`Gagal memuat jadwal: ${err}`);
      }
    } finally {
      if (seq === loadSeq) {
        isLoading = false;
        isRefreshing = false;
      }
    }
  }

  // The schedule arrives row by row after the skeleton, and from the side of the chosen day.
  let shownDay = 0;
  let wasShown = false;
  $effect(() => {
    const day = activeDayIndex;
    if (isLoading || loadFailed) {
      wasShown = false;
      return;
    }
    const side = Math.sign(day - shownDay);
    const before = wasShown;
    shownDay = day;
    wasShown = true;
    if (!gridEl || (before && !side)) return;
    const rows = gridEl.querySelectorAll("tbody > tr");
    deal(rows.length > 0 ? rows : gridEl.querySelectorAll(":scope > :not(.bones)"), before ? { x: side * 72, within: gridEl } : { y: 24, within: gridEl });
  });

  // --- Derived Calculations ---
  let activeDay = $derived(days[activeDayIndex] || null);

  /** Split categories with a part (e.g. the final) not on the timetable yet. */
  let missingPartsByCat = $derived.by(() => {
    const placed = new Map<number, (SplitPart | null | undefined)[]>();
    days.forEach((d) =>
      d.rows.forEach((r) => {
        if (r.row_type !== "slot") return;
        r.cells.forEach((c) => {
          if (!c.nomor_tanding_id) return;
          const list = placed.get(c.nomor_tanding_id) || [];
          list.push(c.part);
          placed.set(c.nomor_tanding_id, list);
        });
      })
    );
    const out = new Map<number, ("top" | "bottom" | "final")[]>();
    placed.forEach((parts, id) => {
      const missing = missingSplitParts(parts);
      if (missing.length > 0) out.set(id, missing);
    });
    return out;
  });

  let assignedCategoryIds = $derived.by(() => {
    const ids = new Set<number>();
    days.forEach((d) => {
      d.rows.forEach((r) => {
        if (r.row_type === "slot") {
          r.cells.forEach((c) => {
            if (c.nomor_tanding_id) ids.add(c.nomor_tanding_id);
          });
        }
      });
    });
    return ids;
  });

  let hasFestivalCategories = $derived(categories.some((c) => c.is_festival));

  // Reset dead festival/tournament filters when Roster Festival mode strips festival categories.
  $effect(() => {
    if (!hasFestivalCategories && (poolGroupFilter === "FESTIVAL" || poolGroupFilter === "TOURNAMENT")) {
      poolGroupFilter = "ALL";
    }
  });

  let unscheduledTournamentCount = $derived.by(() =>
    countUnscheduledCategories(categories, assignedCategoryIds, missingPartsByCat)
  );

  let poolFilteredCategories = $derived.by(() => {
    return categories.filter((c) => {
      const q = poolSearch.trim().toLowerCase();
      const matchSearch = !q || c.nama.toLowerCase().includes(q) || c.age_group.toLowerCase().includes(q);
      const fullyScheduled = isCategoryFullyScheduled(c.id, assignedCategoryIds, missingPartsByCat);

      let matchGroup = true;
      if (poolGroupFilter === "ALL") {
        matchGroup = true;
      } else if (poolGroupFilter === "TOURNAMENT") {
        matchGroup = !c.is_festival;
      } else if (poolGroupFilter === "VALID_TOURNAMENT") {
        matchGroup = !c.is_festival && c.atlet_count > 1;
      } else if (poolGroupFilter === "SOLO") {
        matchGroup = !c.is_festival && c.atlet_count <= 1;
      } else if (poolGroupFilter === "FESTIVAL") {
        matchGroup = c.is_festival;
      } else {
        matchGroup = c.age_group === poolGroupFilter;
      }

      return matchSearch && matchGroup && (!poolOnlyOpen || !!q || !fullyScheduled);
    });
  });

  // Start/end of every cell and each tatami's totals, with the same time model the
  // auto-scheduler plans with (src/lib/auto_schedule.ts).
  let columnTimes = $derived.by(() => {
    const out: Record<number, ReturnType<typeof computeColumnTimes>> = {};
    if (!activeDay) return out;
    const start = parseTimeToMinutes(startTimeStr);
    tatamis.forEach((t) => (out[t.id] = computeColumnTimes(activeDay.rows, t.id, start)));
    return out;
  });

  let tatamiTimelines = $derived.by(() => {
    const timelines: Record<number, { totalMatches: number; totalAthletes: number; finishTime: string }> = {};
    for (const [tid, c] of Object.entries(columnTimes)) {
      timelines[+tid] = { totalMatches: c.matches, totalAthletes: c.athletes, finishTime: formatMinutesToTime(c.lastEnd) };
    }
    return timelines;
  });

  let cellTimes = $derived.by(() => {
    const map: Record<string, { start: string; end: string; minutes: number }> = {};
    for (const [tid, c] of Object.entries(columnTimes)) {
      for (const [rIdx, t] of Object.entries(c.slots)) {
        map[`${rIdx}:${tid}`] = {
          start: formatMinutesToTime(t.start),
          end: formatMinutesToTime(t.end),
          minutes: t.end - t.start,
        };
      }
    }
    return map;
  });

  /** Sequential 1-based session numbers for activeDay.rows (label/ISHOMA rows = 0). */
  let activeDaySessionNumbers = $derived(activeDay ? computeSessionNumbers(activeDay.rows) : []);

  /** Live reactive athlete clashes per day (wall-clock overlaps + same-row clashes). */
  let liveConflictsByDay = $derived.by(() => {
    const tatamiIds = tatamis.map((t) => t.id);
    const startMin = parseTimeToMinutes(startTimeStr);
    return days.map((d) => computeDayConflicts(d.rows, tatamiIds, startMin, ntAthletesMap));
  });

  let liveTotalConflicts = $derived(
    liveConflictsByDay.reduce((acc, list) => acc + list.length, 0)
  );

  // Unscheduled & incomplete split categories first; fully scheduled ones stay listed below, dimmed.
  let poolSortedCategories = $derived(
    [...poolFilteredCategories].sort(
      (a, b) =>
        Number(isCategoryFullyScheduled(a.id, assignedCategoryIds, missingPartsByCat)) -
        Number(isCategoryFullyScheduled(b.id, assignedCategoryIds, missingPartsByCat))
    )
  );

  // "Roster 1 halaman" covers the whole event: every day that has a schedule (or the open
  // day when nothing is scheduled yet), each with every tatami.
  let rosterDays = $derived.by(() => {
    const withRows = days.filter((d) => d.rows.length > 0);
    return withRows.length > 0 ? withRows : activeDay ? [activeDay] : [];
  });

  /** Still to settle on the open day (no lunch, no date, a category without opponents). */
  let activeWarnings = $derived(activeDay ? dayWarnings(activeDay, tatamis, parseTimeToMinutes(startTimeStr)) : []);
  let printWarnings = $derived(rosterDays.flatMap((d) => dayWarnings(d, tatamis, parseTimeToMinutes(startTimeStr))));
  let dateInputEl = $state<HTMLInputElement | null>(null);

  function settleWarning(w: DayWarning) {
    if (w.kind === "lunch") {
      autoIncludeIshoma = true;
      openAutoScheduleModal();
    } else if (w.kind === "date") {
      dateInputEl?.focus();
      dateInputEl?.showPicker?.();
    } else notify(w.text);
  }

  // --- What is printed: always read back from the rows, so changes by hand are checked too ---
  let printSchedules = $derived(
    printMode === "none" ? [] : rosterDays.map((d) => readSchedule(d, tatamis, categories, parseTimeToMinutes(startTimeStr), parseTimeToMinutes(rosterSettings.targetEnd)))
  );
  let printOverload = $derived(overloadWarnings(printSchedules));
  let printEl = $state<HTMLElement | null>(null);
  let printReport = $derived.by(() => {
    // the markup is there once the sheet is on screen
    const markup = printEl ? printEl.innerHTML : undefined;
    return validateSchedule(printSchedules, { sameCohortRestBufferMin: rosterSettings.restMin }, markup);
  });
  let printProblems = $derived(printReport.checks.filter((c) => !c.ok));
  /** The operator looked at the problems and wants it on paper anyway; the paper then says DRAF. */
  let printAnyway = $state(false);
  let notPlayedList = $derived(printMode === "none" ? [] : notPlayed(categories));
  let waitingList = $derived(
    categories.flatMap((c) => {
      if (c.atlet_count < 2) return [];
      if (!assignedCategoryIds.has(c.id)) return [`${classLabel(c.nama)} (${c.atlet_count})`];
      return (missingPartsByCat.get(c.id) ?? []).map((part) => `${classLabel(c.nama)} (${SPLIT_PART_LABEL[part]})`);
    })
  );
  let mergedNames = $derived(new Map(categories.flatMap((c) => (c.merged_names ? [[c.id, c.merged_names] as const] : []))));

  function openPrint(mode: "master" | "tatami") {
    printAnyway = false;
    printMode = mode;
  }

  // --- Auto-Jadwal Cerdas (Smart Auto-Scheduler Engine) ---
  function openAutoScheduleModal() {
    autoScheduleModalOpen = true;
  }

  function toggleAgeGroup(grp: string) {
    autoSelectedAgeGroups[grp] = !autoSelectedAgeGroups[grp];
  }

  function selectAllAgeGroups(val: boolean) {
    const updated: Record<string, boolean> = {};
    ORDERED_GROUPS.forEach((g) => (updated[g] = val));
    autoSelectedAgeGroups = updated;
  }

  function detectRowConflicts(cells: EnrichedTimetableCell[]): AthleteConflictDetail[] {
    return rowConflicts(cells, ntAthletesMap);
  }

  /** New minutes, bracket or changeover: every class on screen gets its new length. */
  function settingsChanged() {
    saveRosterSettings(eventId, $state.snapshot(rosterSettings));
    applyTiming(days, categories, rosterSettings);
  }

  async function executeAutoScheduler() {
    if (!activeDay || autoWorking) return;
    if (tatamis.length === 0) {
      notify("Tidak ada tatami aktif untuk event ini.");
      autoScheduleModalOpen = false;
      return;
    }
    autoWorking = true;
    // Let the button show that it is working: a large event takes a second or two.
    await tick();
    await new Promise((done) => setTimeout(done, 30));
    try {
      const all = autoAllDays && autoOverwriteExisting && days.length > 1;
      const result = makeRoster({
        days: $state.snapshot(days) as EnrichedTimetableDay[],
        dayIndexes: all ? days.map((_, i) => i) : [activeDayIndex],
        rebuild: autoOverwriteExisting,
        categories: $state.snapshot(categories) as TimetableCategoryOption[],
        tatamis: tatamis.map((t) => ({ id: t.id, tatami_number: t.tatami_number })),
        startMin: parseTimeToMinutes(startTimeStr),
        settings: $state.snapshot(rosterSettings),
        includeLunch: autoIncludeIshoma,
        include: (c) => {
          if (c.is_festival && !autoIncludeFestival) return false;
          const grp = ORDERED_GROUPS[getAgeGroupRank(c.age_group, c.nama)] || "Lainnya";
          return autoSelectedAgeGroups[grp] !== false;
        },
        ntAthletes: $state.snapshot(ntAthletesMap),
      });
      if (result.scheduled === 0) {
        const empty = result.unscheduled.length > 0 ? ` (${result.unscheduled.length} kelas tidak ditandingkan)` : "";
        notify(`Tidak ada kategori yang bisa dijadwalkan otomatis${empty}.`);
        autoScheduleModalOpen = false;
        return;
      }

      result.rows.forEach((rows, i) => (days[i].rows = rows));
      keepBanner = true;
      markDirty();
      autoScheduleModalOpen = false;
      gridEl?.scrollTo(0, 0);

      const report = validateSchedule(result.schedules, { sameCohortRestBufferMin: rosterSettings.restMin });
      const parts = [`${result.scheduled} kelas`];
      if (result.clashes.length > 0) parts.push(`${result.clashes.length} atlet bentrok`);
      if (result.unscheduled.length > 0) parts.push(`${result.unscheduled.length} tidak ditandingkan`);
      autoResultBanner = {
        title: `Jadwal disusun: ${parts.join(", ")}`,
        summary: result.schedules
          .map((d) => (result.schedules.length > 1 ? `Hari ${d.dayIndex}: ` : "") + d.tatamis.map((t) => `T${t.tatamiNumber} ${t.totalMatches} partai, selesai ±${formatMinutesToTime(t.endMin)}`).join(" · "))
          .join(" | "),
        problems: [...result.warnings, ...report.checks.filter((c) => !c.ok).map((c) => `${c.name}: ${c.problems[0]}`)],
      };
    } catch (err: any) {
      console.error("Gagal menyusun jadwal:", err);
      notify(`Gagal menyusun jadwal: ${err?.message || err}`);
    } finally {
      autoWorking = false;
    }
  }

  /** Keeps a class on this day when the days are filled automatically. */
  function togglePin(categoryId: number) {
    const key = String(categoryId);
    if (rosterSettings.pins[key]) delete rosterSettings.pins[key];
    else rosterSettings.pins[key] = activeDayIndex + 1;
    settingsChanged();
  }

  // --- Quick Session Prompts ---
  function insertFestivalSession() {
    if (!activeDay) return;
    const festAthletesPerTatami = Math.round(festivalAthletesInput / Math.max(1, tatamis.length));

    const newCells: EnrichedTimetableCell[] = tatamis.map((t) => ({
      id: 0,
      row_id: 0,
      tatami_id: t.id,
      tatami_number: t.tatami_number ?? 1,
      nomor_tanding_id: null,
      nomor_tanding_nama: null,
      custom_text: `${festivalTitleInput.trim()} (${festAthletesPerTatami} Atlet)`,
      atlet_count: festAthletesPerTatami,
      matches: festAthletesPerTatami,
      discipline: "kata",
      est_duration_minutes: 45,
      progress_status: "festival",
      progress_pct: 0,
      finished_matches: 0,
      remaining_matches: festAthletesPerTatami,
      is_festival: true,
      is_break: false,
    }));

    activeDay.rows = [
      ...activeDay.rows,
      {
        id: 0,
        day_id: activeDay.id,
        order: activeDay.rows.length,
        row_type: "slot",
        time_label: "Sesi Festival",
        label_text: "",
        cells: newCells,
        conflicts: [],
      },
    ];

    festivalPromptOpen = false;
    markDirty();
    void showRow(activeDay.rows.length - 1);
  }

  function insertIshomaSession() {
    if (!activeDay) return;

    activeDay.rows = [
      ...activeDay.rows,
      {
        id: 0,
        day_id: activeDay.id,
        order: activeDay.rows.length,
        row_type: "label",
        time_label: ishomaTimeInput,
        label_text: ishomaTitleInput,
        cells: [],
        conflicts: [],
      },
    ];

    ishomaPromptOpen = false;
    markDirty();
    void showRow(activeDay.rows.length - 1);
  }

  // --- Tatami Addition Directly in Timetable ---
  async function handleAddTatami() {
    if (!eventId) return;
    try {
      const nextNum = Math.max(0, ...tatamis.map((t) => t.tatami_number || 0)) + 1;
      const created = await invoke<TatamiItem>("create_tatami", {
        eventId,
        tatamiNumber: nextNum,
      });
      tatamis = [...tatamis, created];

      // Add empty cell for this tatami across all rows
      days.forEach((d) => {
        d.rows.forEach((r) => {
          if (r.row_type === "slot") {
            r.cells.push({
              id: 0,
              row_id: r.id,
              tatami_id: created.id,
              tatami_number: nextNum,
              nomor_tanding_id: null,
              nomor_tanding_nama: null,
              custom_text: "",
              atlet_count: 0,
              matches: 0,
              discipline: "kumite",
              est_duration_minutes: 0,
              progress_status: "belum_disentuh",
              progress_pct: 0,
              finished_matches: 0,
              remaining_matches: 0,
              is_festival: false,
              is_break: false,
            });
          }
        });
      });

      editIsFinal = true;
      markDirty();
      notify(`Tatami ${nextNum} ditambahkan`);
    } catch (err: any) {
      notify(`Gagal menambah tatami: ${err}`);
    }
  }

  function promptRemoveTatami(tatamiId: number) {
    if (tatamis.length <= 1) {
      notify("Minimal turnamen memiliki 1 tatami.");
      return;
    }
    const t = tatamis.find((x) => x.id === tatamiId);
    openConfirmModal({
      action: "delete_tatami",
      title: `Hapus Tatami ${t?.tatami_number || tatamiId}`,
      message: "Kategori di tatami ini kembali ke daftar belum terjadwal. Penghapusan tatami tidak bisa diurungkan.",
      confirmText: "Hapus Tatami",
      isDestructive: true,
      tatamiId,
    });
  }

  // --- Day & Row Management ---
  async function handleAddDay() {
    if (!eventId) return;
    try {
      const newDay = await invoke<{ id: number; order: number; tanggal: string | null }>("add_timetable_day", { eventId });
      const dayNum = newDay.order + 1;
      const enrichedNewDay: EnrichedTimetableDay = {
        id: newDay.id,
        event_id: eventId,
        order: newDay.order,
        tanggal: newDay.tanggal,
        label: `Day ${dayNum}`,
        rows: [],
      };
      days = [...days, enrichedNewDay];
      activeDayIndex = days.length - 1;
      startUndoHere(!isDirty);
      notify(`Hari ${dayNum} ditambahkan`);
    } catch (err: any) {
      notify(`Gagal menambah hari: ${err}`);
    }
  }

  function promptDeleteCurrentDay() {
    if (!activeDay || days.length <= 1) {
      notify("Tidak dapat menghapus hari (minimal harus ada 1 hari).");
      return;
    }
    openConfirmModal({
      action: "delete_day",
      title: `Hapus ${dayName(activeDay.label)}?`,
      message: "Semua sesi di hari ini ikut terhapus. Penghapusan hari tidak bisa diurungkan.",
      confirmText: "Hapus Hari",
      isDestructive: true,
      dayId: activeDay.id,
    });
  }

  function promptDiscardChanges() {
    openConfirmModal({
      action: "discard_changes",
      title: "Buang perubahan?",
      message: "Jadwal kembali seperti terakhir kali disimpan.",
      confirmText: "Buang",
      isDestructive: true,
    });
  }

  function promptClearDaySlots() {
    if (!activeDay) return;
    openConfirmModal({
      action: "clear_day",
      title: `Kosongkan ${dayName(activeDay.label)}?`,
      message: "Semua kategori di hari ini kembali ke daftar belum terjadwal.",
      confirmText: "Kosongkan",
      isDestructive: true,
    });
  }

  function emptyCellFor(t: TatamiItem): EnrichedTimetableCell {
    return {
      id: 0,
      row_id: 0,
      tatami_id: t.id,
      tatami_number: t.tatami_number ?? 1,
      nomor_tanding_id: null,
      nomor_tanding_nama: null,
      custom_text: "",
      atlet_count: 0,
      matches: 0,
      discipline: "kumite",
      est_duration_minutes: 0,
      progress_status: "belum_disentuh",
      progress_pct: 0,
      finished_matches: 0,
      remaining_matches: 0,
      is_festival: false,
      is_break: false,
      part: null,
    };
  }

  function newSlotRow(): EnrichedTimetableRow {
    return {
      id: 0,
      day_id: activeDay?.id ?? null,
      order: 0,
      row_type: "slot",
      // Left empty: the start/end time of every category is calculated automatically.
      time_label: "",
      label_text: "",
      cells: tatamis.map(emptyCellFor),
      conflicts: [],
    } as EnrichedTimetableRow;
  }

  function addSlotRow() {
    if (!activeDay) return;
    activeDay.rows = [...activeDay.rows, newSlotRow()];
    markDirty();
  }

  /** Inserts an empty session directly below `rowIdx`. */
  function insertSlotRowAfter(rowIdx: number) {
    if (!activeDay) return;
    const rows = [...activeDay.rows];
    rows.splice(rowIdx + 1, 0, newSlotRow());
    activeDay.rows = rows;
    if (moveSource && moveSource.dayIndex === activeDayIndex && moveSource.rowIdx > rowIdx) {
      moveSource = { ...moveSource, rowIdx: moveSource.rowIdx + 1 };
    }
    markDirty();
    void showRow(rowIdx + 1);
  }

  function moveRow(rowIdx: number, direction: "up" | "down") {
    if (!activeDay) return;
    const targetIdx = direction === "up" ? rowIdx - 1 : rowIdx + 1;
    if (targetIdx < 0 || targetIdx >= activeDay.rows.length) return;

    const rowsCopy = [...activeDay.rows];
    const temp = rowsCopy[rowIdx];
    rowsCopy[rowIdx] = rowsCopy[targetIdx];
    rowsCopy[targetIdx] = temp;
    activeDay.rows = rowsCopy;
    if (moveSource && moveSource.dayIndex === activeDayIndex) {
      if (moveSource.rowIdx === rowIdx) moveSource = { ...moveSource, rowIdx: targetIdx };
      else if (moveSource.rowIdx === targetIdx) moveSource = { ...moveSource, rowIdx };
    }
    markDirty();
  }

  function deleteRow(rowIdx: number) {
    if (!activeDay) return;
    activeDay.rows = activeDay.rows.filter((_, idx) => idx !== rowIdx);
    if (moveSource && moveSource.dayIndex === activeDayIndex) {
      if (moveSource.rowIdx === rowIdx) moveSource = null;
      else if (moveSource.rowIdx > rowIdx) moveSource = { ...moveSource, rowIdx: moveSource.rowIdx - 1 };
    }
    markDirty();
  }

  // --- Assign from Category Pool Sidebar ---
  function quickAssignFromPool(cat: TimetableCategoryOption, targetTatamiId: number, part: SplitPart | null = null) {
    if (!activeDay) return;

    // Find the first row that has an empty cell in that tatami, or create a new row
    let targetRow = activeDay.rows.find((r) => {
      if (r.row_type !== "slot") return false;
      const cell = r.cells.find((c) => c.tatami_id === targetTatamiId);
      return cell && !cell.nomor_tanding_id && !cell.custom_text;
    });

    if (!targetRow) {
      addSlotRow();
      targetRow = activeDay.rows[activeDay.rows.length - 1];
    }

    const rowIdx = activeDay.rows.indexOf(targetRow);
    const tNum = tatamis.find((t) => t.id === targetTatamiId)?.tatami_number ?? "";
    const sesiNum = sessionNumberAt(activeDay.rows, rowIdx);
    placeCategory(cat, rowIdx, targetTatamiId, part);
    const partLabel = part ? ` (${SPLIT_PART_LABEL[part]})` : "";
    spoken = `${cat.nama}${partLabel} ditempatkan di Tatami ${tNum}, Sesi ${sesiNum}.`;
  }

  // ==================== MANUAL EDITING: PLACE, MOVE, SWAP ====================

  /** The cell of `row` for `tatamiId`, created if the tatami was added after the row. */
  function ensureCell(row: EnrichedTimetableRow, tatamiId: number): EnrichedTimetableCell | null {
    let cell = row.cells.find((c) => c.tatami_id === tatamiId);
    if (!cell) {
      const t = tatamis.find((x) => x.id === tatamiId);
      if (!t) return null;
      row.cells = [...row.cells, emptyCellFor(t)];
      cell = row.cells[row.cells.length - 1];
    }
    return cell;
  }

  function cellHasContent(cell: EnrichedTimetableCell | undefined | null): boolean {
    return !!cell && (!!cell.nomor_tanding_id || !!cell.custom_text);
  }

  /** Re-checks athlete clashes for one session after a manual change. */
  function refreshRowConflicts(rowIdx: number, dayIdx: number = activeDayIndex) {
    const row = days[dayIdx]?.rows[rowIdx];
    if (!row || row.row_type !== "slot") return;
    row.conflicts = detectRowConflicts(row.cells);
  }

  function placeCategory(cat: TimetableCategoryOption, rowIdx: number, tatamiId: number, part: SplitPart | null = null) {
    const row = activeDay?.rows[rowIdx];
    if (!row) return;
    const cell = ensureCell(row, tatamiId);
    if (!cell) return;
    const share = splitPartShare(cat.atlet_count, cat.matches, cat.est_duration_minutes, part);
    cell.nomor_tanding_id = cat.id;
    cell.nomor_tanding_nama = cat.nama;
    cell.part = part;
    cell.atlet_count = share.entries;
    cell.matches = share.matches;
    cell.discipline = cat.discipline;
    cell.est_duration_minutes = share.minutes;
    cell.is_festival = cat.is_festival;
    cell.is_break = false;
    cell.custom_text = "";
    cell.progress_status = cat.progress_status;
    cell.progress_pct = cat.progress_pct;
    refreshRowConflicts(rowIdx);
    markDirty();
  }

  // --- Category picker (click an empty cell) ---
  let pickerTarget = $state<{ rowIdx: number; tatamiId: number } | null>(null);
  let catPickSearch = $state("");
  let pickerShowFestival = $state(false);

  let pickerOptions = $derived.by(() => {
    if (!pickerTarget) return [];
    const q = catPickSearch.trim().toLowerCase();
    return categories
      .filter((c) => !assignedCategoryIds.has(c.id))
      .filter((c) => pickerShowFestival || !c.is_festival)
      .filter((c) => !q || c.nama.toLowerCase().includes(q) || c.age_group.toLowerCase().includes(q))
      // Categories without athletes go last: there is nothing to schedule yet.
      .sort(
        (a, b) =>
          Number(a.atlet_count === 0) - Number(b.atlet_count === 0) ||
          getAgeGroupRank(a.age_group) - getAgeGroupRank(b.age_group) ||
          a.nama.localeCompare(b.nama)
      );
  });

  /** Parts of split categories still to place (e.g. a final kept for a later session). */
  let pickerPartOptions = $derived.by(() => {
    if (!pickerTarget) return [];
    const q = catPickSearch.trim().toLowerCase();
    const out: { cat: TimetableCategoryOption; part: "top" | "bottom" | "final" }[] = [];
    missingPartsByCat.forEach((parts, id) => {
      const cat = categories.find((c) => c.id === id);
      if (!cat || (q && !cat.nama.toLowerCase().includes(q) && !cat.age_group.toLowerCase().includes(q))) return;
      parts.forEach((part) => out.push({ cat, part }));
    });
    return out;
  });

  function openPicker(rowIdx: number, tatamiId: number) {
    pickerTarget = { rowIdx, tatamiId };
    catPickSearch = "";
  }

  function closePicker() {
    pickerTarget = null;
  }

  function pickCategory(cat: TimetableCategoryOption) {
    if (!pickerTarget) return;
    placeCategory(cat, pickerTarget.rowIdx, pickerTarget.tatamiId);
    pickerTarget = null;
  }

  function focusFirst(node: HTMLElement) {
    node.querySelector<HTMLButtonElement>("button:not(:disabled)")?.focus();
  }

  function addRowAtEnd() {
    addSlotRow();
    if (activeDay) void showRow(activeDay.rows.length - 1);
  }

  function focusOnMount(node: HTMLInputElement) {
    node.focus();
  }

  // --- Place mode: pick a category (or missing split part) in the pool, then click an empty cell ---
  let placeSource = $state<{ cat: TimetableCategoryOption; part: SplitPart | null } | null>(null);

  function startPlace(cat: TimetableCategoryOption) {
    moveSource = null;
    const missing = missingPartsByCat.get(cat.id);
    const part: SplitPart | null = missing && missing.length > 0 ? missing[0] : null;
    placeSource = placeSource?.cat.id === cat.id && placeSource?.part === part ? null : { cat, part };
  }

  function cancelPlace() {
    placeSource = null;
  }

  function dropPlaceOn(rowIdx: number, tatamiId: number) {
    const src = placeSource;
    placeSource = null;
    if (!src || !activeDay) return;
    placeCategory(src.cat, rowIdx, tatamiId, src.part);
    const tNum = tatamis.find((t) => t.id === tatamiId)?.tatami_number ?? "";
    const sesiNum = sessionNumberAt(activeDay.rows, rowIdx);
    const partLabel = src.part ? ` (${SPLIT_PART_LABEL[src.part]})` : "";
    spoken = `${src.cat.nama}${partLabel} ditempatkan di Tatami ${tNum}, Sesi ${sesiNum}.`;
  }

  // --- Move / swap mode (supports same-day AND cross-day moves/swaps) ---
  let moveSource = $state<{ dayIndex: number; rowIdx: number; tatamiId: number; name: string; dayLabel: string } | null>(null);

  function startMove(rowIdx: number, tatamiId: number) {
    const cell = activeDay?.rows[rowIdx]?.cells.find((c) => c.tatami_id === tatamiId);
    if (!cellHasContent(cell) || !activeDay) return;
    // The same card again: put it down.
    if (moveSource?.dayIndex === activeDayIndex && moveSource.rowIdx === rowIdx && moveSource.tatamiId === tatamiId) {
      moveSource = null;
      return;
    }
    placeSource = null;
    moveSource = {
      dayIndex: activeDayIndex,
      rowIdx,
      tatamiId,
      name: cell!.nomor_tanding_id ? cellDisplayName(cell!) : cell!.custom_text || "Kategori",
      dayLabel: dayName(activeDay.label),
    };
  }

  function cancelMove() {
    moveSource = null;
  }

  /** Moves the selected cell to the target (same-day or cross-day); swaps when the target is occupied. */
  function dropMoveOn(rowIdx: number, tatamiId: number) {
    if (!activeDay || !moveSource) return;
    const src = moveSource;
    moveSource = null;
    const res = moveOrSwapCellAcrossDays(
      days,
      { dayIndex: src.dayIndex, rowIdx: src.rowIdx, tatamiId: src.tatamiId },
      { dayIndex: activeDayIndex, rowIdx, tatamiId },
      ensureCell,
      ntAthletesMap
    );
    if (!res.moved) return;
    markDirty();
    const tNum = tatamis.find((t) => t.id === tatamiId)?.tatami_number ?? "";
    const sesiNum = sessionNumberAt(activeDay.rows, rowIdx);
    const daySuffix = res.crossDay ? ` (${dayName(activeDay.label)})` : "";
    spoken = res.swapped
        ? `Ditukar dengan isi Tatami ${tNum}, Sesi ${sesiNum}${daySuffix}.`
        : `Dipindah ke Tatami ${tNum}, Sesi ${sesiNum}${daySuffix}.`;
  }

  function handleEditorKeydown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      if (showConfirmModal && !isConfirmLoading) {
        closeConfirmModal();
        e.preventDefault();
      } else if (printMode !== "none") {
        printMode = "none";
        e.preventDefault();
      } else if (menu) {
        closeMenu();
        e.preventDefault();
      } else if (pickerTarget) {
        closePicker();
        e.preventDefault();
      } else if (conflictModalOpen) {
        conflictModalOpen = false;
        e.preventDefault();
      } else if (splitTarget) {
        splitTarget = null;
        e.preventDefault();
      } else if (autoScheduleModalOpen) {
        autoScheduleModalOpen = false;
        e.preventDefault();
      } else if (festivalPromptOpen) {
        festivalPromptOpen = false;
        e.preventDefault();
      } else if (ishomaPromptOpen) {
        ishomaPromptOpen = false;
        e.preventDefault();
      } else if (moveSource) {
        cancelMove();
        e.preventDefault();
      } else if (placeSource) {
        cancelPlace();
        e.preventDefault();
      }
      return;
    }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s") {
      e.preventDefault();
      if (isDirty && !isSaving) handleSaveTimetable();
    }
    if ((e.ctrlKey || e.metaKey) && !e.shiftKey && e.key.toLowerCase() === "z" && !(e.target instanceof Element && e.target.closest("input, textarea, select"))) {
      e.preventDefault();
      undo();
    }
  }

  /** Next to each other in the grid is not at the same time: only what really overlaps. */
  function clashesOf(row: EnrichedTimetableRow): AthleteConflictDetail[] {
    const real = liveConflictsByDay[activeDayIndex] || [];
    return row.conflicts.filter((c) =>
      real.some((r) => r.athleteName === c.athlete_name && [r.category1Id, r.category2Id].includes(c.category1_id) && [r.category1Id, r.category2Id].includes(c.category2_id))
    );
  }

  /** Opens conflict modal for one specific slot row. */
  function openRowConflictModal(row: EnrichedTimetableRow, rIdx: number) {
    const sesiNum = activeDaySessionNumbers[rIdx] || rIdx + 1;
    conflictModalTitle = `Atlet bentrok di Sesi ${sesiNum}`;
    const dayConflicts = liveConflictsByDay[activeDayIndex] || [];
    conflictModalItems = clashesOf(row).map((c) => {
      const matched = dayConflicts.find(
        (dc) =>
          dc.athleteName === c.athlete_name &&
          ((dc.category1Id === c.category1_id && dc.category2Id === c.category2_id) ||
            (dc.category1Id === c.category2_id && dc.category2Id === c.category1_id))
      );
      if (matched) return matched;
      return {
        athleteName: c.athlete_name,
        tatami1Number: c.tatami1_number,
        category1Id: c.category1_id,
        category1Name: c.category1_name,
        tatami2Number: c.tatami2_number,
        category2Id: c.category2_id,
        category2Name: c.category2_name,
        source: "row" as const,
      };
    });
    conflictModalOpen = true;
  }

  /** Opens the first day with live athlete clashes (wall-clock overlaps or same-session). */
  function showFirstConflict() {
    for (let d = 0; d < days.length; d++) {
      const idx = (activeDayIndex + d) % days.length;
      const list = liveConflictsByDay[idx] || [];
      if (list.length > 0) {
        activeDayIndex = idx;
        conflictModalTitle = `Atlet bentrok di ${dayName(days[idx].label)}`;
        conflictModalItems = list;
        conflictModalOpen = true;
        return;
      }
    }
  }

  function showUnscheduled() {
    isSidebarOpen = true;
    poolGroupFilter = "ALL";
    poolSearch = "";
    poolOnlyOpen = true;
  }

  function clearCell(rowIdx: number, tatamiId: number) {
    if (!activeDay) return;
    const cell = activeDay.rows[rowIdx]?.cells.find((c) => c.tatami_id === tatamiId);
    if (!cell) return;

    cell.nomor_tanding_id = null;
    cell.nomor_tanding_nama = null;
    cell.part = null;
    cell.custom_text = "";
    cell.atlet_count = 0;
    cell.matches = 0;
    cell.est_duration_minutes = 0;
    cell.is_festival = false;
    cell.is_break = false;
    cell.progress_status = "belum_disentuh";
    refreshRowConflicts(rowIdx);
    markDirty();
  }

  // ==================== SPLIT A CATEGORY OVER TWO TATAMIS ====================
  // Pool atas on this tatami, pool bawah on another in the same session; the final goes with
  // one of them or is left to place in a later session (it then shows in the cell picker).
  let splitTarget = $state<{ rowIdx: number; tatamiId: number } | null>(null);
  let splitOtherTatami = $state<number | null>(null);
  let splitFinal = $state<"top" | "bottom" | "separate">("top");

  function splitCandidates(rowIdx: number, tatamiId: number) {
    const row = activeDay?.rows[rowIdx];
    return tatamis
      .filter((t) => t.id !== tatamiId)
      .map((t) => ({ t, free: !cellHasContent(row?.cells.find((c) => c.tatami_id === t.id)) }));
  }

  function openSplit(rowIdx: number, tatamiId: number) {
    splitTarget = { rowIdx, tatamiId };
    splitOtherTatami = splitCandidates(rowIdx, tatamiId).find((x) => x.free)?.t.id ?? null;
    splitFinal = "top";
  }

  function applySplit() {
    if (!activeDay || !splitTarget || splitOtherTatami == null) return;
    const { rowIdx, tatamiId } = splitTarget;
    const cell = activeDay.rows[rowIdx]?.cells.find((c) => c.tatami_id === tatamiId);
    const cat = categories.find((c) => c.id === cell?.nomor_tanding_id);
    if (!cell || !cat) return;
    placeCategory(cat, rowIdx, tatamiId, splitFinal === "top" ? "top_final" : "top");
    placeCategory(cat, rowIdx, splitOtherTatami, splitFinal === "bottom" ? "bottom_final" : "bottom");
    const tNum = (id: number) => tatamis.find((t) => t.id === id)?.tatami_number ?? "";
    notify(
      splitFinal === "separate"
        ? `${cat.nama} dibagi ke Tatami ${tNum(tatamiId)} dan ${tNum(splitOtherTatami)}. Final belum terjadwal: klik sel kosong lalu pilih ${cat.nama} (FINAL).`
        : `${cat.nama} dibagi ke Tatami ${tNum(tatamiId)} dan ${tNum(splitOtherTatami)}.`
    );
    splitTarget = null;
  }

  /** Puts the whole category back on this cell and removes its other parts everywhere. */
  function mergeSplit(rowIdx: number, tatamiId: number) {
    if (!activeDay) return;
    const cell = activeDay.rows[rowIdx]?.cells.find((c) => c.tatami_id === tatamiId);
    const cat = categories.find((c) => c.id === cell?.nomor_tanding_id);
    if (!cell || !cat) return;
    days.forEach((d) =>
      d.rows.forEach((r) => {
        let touched = false;
        r.cells.forEach((c) => {
          if (c !== cell && c.nomor_tanding_id === cat.id && c.part) {
            Object.assign(c, { ...emptyCellFor(tatamis.find((t) => t.id === c.tatami_id) ?? ({ id: c.tatami_id, tatami_number: c.tatami_number } as TatamiItem)), id: c.id, row_id: c.row_id });
            touched = true;
          }
        });
        if (touched && r.row_type === "slot") r.conflicts = detectRowConflicts(r.cells);
      })
    );
    placeCategory(cat, rowIdx, tatamiId, null);
    notify(`${cat.nama} digabung kembali di Tatami ${cell.tatami_number}.`);
  }

  // --- Save Timetable Transaction ---
  async function handleSaveTimetable(): Promise<boolean> {
    if (!eventId) return false;
    isSaving = true;
    try {
      const daysPayload: SaveTimetableDayInput[] = days.map((d) => {
        const rowsPayload: SaveTimetableRowInput[] = d.rows.map((r, rIdx) => {
          const cellsPayload: SaveTimetableCellInput[] =
            r.row_type === "slot"
              ? r.cells.map((c) => ({
                  tatami_id: c.tatami_id,
                  nomor_tanding_id: c.nomor_tanding_id,
                  custom_text: c.custom_text || "",
                  part: c.nomor_tanding_id ? (c.part ?? null) : null,
                }))
              : [];

          return {
            id: r.id > 0 ? r.id : null,
            order: rIdx,
            row_type: r.row_type,
            time_label: r.time_label || "",
            label_text: r.label_text || "",
            cells: cellsPayload,
          };
        });

        return {
          day_id: d.id,
          tanggal: d.tanggal,
          rows: rowsPayload,
        };
      });

      await invoke("save_timetable_data", { eventId, payload: { days: daysPayload } });
      if (typeof window !== "undefined") {
        window.dispatchEvent(new CustomEvent("ambrilindo:timetable_updated", { detail: { eventId } }));
      }
      if (festivalSession) {
        // The festival roster tells the tables which class they have: it has to be the same tatami.
        await syncFestivalTatamis(eventId, $state.snapshot(days) as EnrichedTimetableDay[]).catch((err) => notify(`Jadwal tersimpan, tapi tatami di roster festival belum ikut berubah: ${err}`));
      }
      spoken = "Jadwal tersimpan.";
      await loadTimetable();
      return true;
    } catch (err: any) {
      console.error("Gagal menyimpan jadwal:", err);
      notify(`Gagal menyimpan jadwal: ${err}`);
      return false;
    } finally {
      isSaving = false;
    }
  }

  function promptResetAllTimetable() {
    if (!eventId) return;
    openConfirmModal({
      action: "reset_all",
      title: "Reset Seluruh Jadwal Pertandingan",
      message:
        "Semua sesi di semua hari dihapus permanen dan tidak bisa diurungkan. Kategori dan bagannya tetap ada.",
      confirmText: "Reset Seluruh Jadwal",
      isDestructive: true,
    });
  }

  function triggerPrint() {
    if (printProblems.length > 0 && !printAnyway) return;
    const prevTitle = document.title;
    const name = (eventName || "").replace(/[\\/:*?"<>|]+/g, " ").replace(/\s+/g, " ").trim();
    document.title = `${printMode === "tatami" ? "ROSTER PER TATAMI" : "ROSTER JADWAL"} ${name}`.trim();
    const restore = () => {
      document.title = prevTitle;
      window.removeEventListener("afterprint", restore);
    };
    window.addEventListener("afterprint", restore);
    printWithOrientation(printMode === "tatami" ? "portrait" : "landscape", "6mm");
    setTimeout(restore, 1000);
  }

  $effect(() => {
    if (eventId) {
      loadTimetable();
    }
  });

  // Ask before the shell navigates away from unsaved edits.
  onMount(() =>
    registerUnsavedGuard({
      label: "Jadwal pertandingan",
      isDirty: () => isDirty,
      save: handleSaveTimetable,
    })
  );
</script>

<svelte:window onkeydown={handleEditorKeydown} />

{#if printMode === "none"}

<div class="h-full flex flex-col p-6 select-none bg-[#14161b] text-zinc-200 overflow-hidden font-sans relative">
  <!-- Top Live Tatamis Strip (Matching Ambrilindo Local Live Banner) -->
  {#if summary.tatamis_live && summary.tatamis_live.some((t) => t.is_running)}
    <div class="mb-3 px-3.5 py-2 bg-[#181a20] border border-white/[0.08] rounded-xl flex items-center justify-between shrink-0 overflow-x-auto gap-3 scrollbar-none">
      <div class="flex items-center space-x-2 shrink-0">
        <span class="w-2 h-2 rounded-full bg-emerald-400" aria-hidden="true"></span>
        <span class="text-xs font-semibold text-zinc-400">Live</span>
      </div>

      <div class="flex items-center space-x-4 overflow-x-auto text-xs scrollbar-none">
        {#each summary.tatamis_live as tLive}
          <div class="flex items-center space-x-2 shrink-0 px-2.5 py-1 rounded-lg border {tLive.is_running ? 'bg-emerald-500/[0.08] border-emerald-500/30 text-emerald-300' : 'bg-white/[0.02] border-white/[0.06] text-zinc-400'}">
            <span class="font-bold">Tatami {tLive.tatami_number}:</span>
            {#if tLive.is_running}
              <span class="font-semibold text-white">{tLive.category_name}</span>
              <span class="text-[11px] text-zinc-400">({tLive.atlet1_name || 'Aka'} vs {tLive.atlet2_name || 'Ao'})</span>
            {:else}
              <span class="text-[11px] text-zinc-500">Siap</span>
            {/if}
          </div>
        {/each}
      </div>
    </div>
  {/if}

  <!-- Header Bar -->
  <div class="flex flex-wrap items-center justify-between gap-3 pb-4 border-b border-white/[0.08] shrink-0">
    <div class="flex items-center gap-2.5 min-w-0">
      <h2 class="text-xl font-black text-white tracking-tight uppercase whitespace-nowrap">
        Jadwal
      </h2>
      {#if isDirty}
        <span in:pop out:popOut class="inline-flex items-center gap-1.5 px-2 py-0.5 rounded text-sm font-semibold bg-amber-500/15 text-amber-300 border border-amber-500/35 whitespace-nowrap" role="status">
          <span class="w-1.5 h-1.5 rounded-full bg-amber-400" aria-hidden="true"></span>
          Belum disimpan
        </span>
      {/if}
    </div>

    <div class="flex items-center gap-2 shrink-0 transition-opacity" class:opacity-40={loadFailed} inert={isLoading || isRefreshing || loadFailed}>
      <button type="button" onclick={undo} disabled={undoSteps.length === 0 || isSaving} class="reveal bg-white/[0.04] hover:bg-white/[0.12] text-zinc-200 hover:text-white border-white/[0.1] disabled:opacity-35" aria-label="Urungkan perubahan terakhir">
        <svg class="w-[18px] h-[18px] shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M9 14L4 9l5-5M4 9h10a6 6 0 010 12h-3" /></svg>
        <span class="reveal-label"><span>Urungkan</span></span>
      </button>
      <button type="button" onclick={() => openPrint("master")} class="reveal bg-white/[0.04] hover:bg-white/[0.12] text-zinc-200 hover:text-white border-white/[0.1]" aria-label="Cetak roster">
        <svg class="w-[18px] h-[18px] shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M7 8V3h10v5M7 17H4v-7a2 2 0 012-2h12a2 2 0 012 2v7h-3M7 14h10v7H7z" /></svg>
        <span class="reveal-label"><span>Cetak roster</span></span>
      </button>
      <button type="button" onclick={(e) => openMenuAt(e, "page")} class="reveal bg-white/[0.04] hover:bg-white/[0.12] text-zinc-200 hover:text-white border-white/[0.1]" aria-label="Pilihan lain untuk jadwal" aria-haspopup="menu" aria-expanded={menu?.kind === "page"}>
        <svg class="w-[18px] h-[18px] shrink-0" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><circle cx="5" cy="12" r="1.8" /><circle cx="12" cy="12" r="1.8" /><circle cx="19" cy="12" r="1.8" /></svg>
        <span class="reveal-label"><span>Lainnya</span></span>
      </button>
      <button
        type="button"
        onclick={openAutoScheduleModal}
        disabled={!activeDay}
        class="h-10 px-4 rounded-xl border border-amber-500/40 bg-amber-500/15 hover:bg-amber-500/25 text-amber-200 text-sm font-bold flex items-center gap-2 transition cursor-pointer disabled:opacity-40"
      >
        <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M13 10V3L4 14h7v7l9-11h-7z" /></svg>
        Susun otomatis
      </button>
      <button
        type="button"
        onclick={handleSaveTimetable}
        disabled={isSaving || !isDirty}
        class="h-10 min-w-[122px] px-4 rounded-xl text-sm font-bold flex items-center justify-center transition cursor-pointer disabled:cursor-default {isDirty || isSaving ? 'bg-white text-black hover:bg-zinc-200 shadow-md' : 'bg-emerald-500/10 text-emerald-300'} {isSaving ? 'working' : ''}"
      >
        {#key isSaving ? "saving" : isDirty}
          <span in:pop class="flex items-center gap-1.5 whitespace-nowrap">
            {#if isSaving}
              Menyimpan…
            {:else if isDirty}
              Simpan
            {:else}
              <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M5 13l4 4L19 7" /></svg>
              Tersimpan
            {/if}
          </span>
        {/key}
      </button>
    </div>
  </div>

  <!-- Auto-Schedule Result Banner with Undo -->
  {#if autoResultBanner}
    <div transition:slide={{ duration: isCalm() ? 0 : 220 }} class="mt-3 px-4 py-2.5 bg-emerald-500/10 border border-emerald-500/30 rounded-xl flex items-center justify-between gap-3 shrink-0" role="status">
      <div class="flex items-center gap-2.5 min-w-0">
        <svg class="w-5 h-5 text-emerald-400 shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M5 13l4 4L19 7" /></svg>
        <div class="min-w-0">
          <strong class="block text-sm text-emerald-200 font-bold">{autoResultBanner.title}</strong>
          <span class="block text-xs text-zinc-200 mt-0.5">{autoResultBanner.summary}</span>
          {#each autoResultBanner.problems as problem}
            <span class="block text-xs font-semibold text-amber-200 mt-0.5">{problem}</span>
          {/each}
        </div>
      </div>
      <div class="flex items-center gap-2 shrink-0">
        <button type="button" onclick={undo} class="h-9 px-3 bg-white/[0.08] hover:bg-white/[0.14] text-zinc-100 rounded-lg font-semibold text-sm">Urungkan</button>
        <button type="button" onclick={() => (autoResultBanner = null)} class="w-9 h-9 rounded-lg flex items-center justify-center text-zinc-400 hover:text-white" aria-label="Tutup pesan">
          <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M6 18L18 6M6 6l12 12" /></svg>
        </button>
      </div>
    </div>
  {/if}

  <!-- Compact stats strip (one line, leaves the height to the grid) -->
  <div class="relative flex flex-wrap items-center gap-x-5 gap-y-1.5 my-3 px-3.5 py-2 bg-[#181a20] border border-white/[0.08] rounded-xl shrink-0 text-sm min-h-[46px]" class:invisible={loadFailed}>
    {#if isLoading}
      <div out:bonesOut class="bones absolute inset-0 px-3.5 flex items-center gap-5" aria-hidden="true">
        {#each ["w-20", "w-44", "w-40"] as width (width)}
          <span class="bone h-4 {width}"></span>
        {/each}
      </div>
    {:else if !loadFailed}
      {#if summary.finished_matches > 0}
        <span class="text-zinc-300"><strong class="tabular-nums text-white">{summary.finished_matches} dari {summary.total_matches}</strong> partai selesai</span>
      {:else}
        <span class="text-zinc-300"><strong class="tabular-nums text-white">{summary.total_matches}</strong> partai</span>
      {/if}
      {#key unscheduledTournamentCount > 0}
        <span in:pop class="flex">
          {#if unscheduledTournamentCount > 0}
            <button type="button" onclick={showUnscheduled} class="inline-flex items-center gap-1.5 h-8 px-2.5 -mx-1 rounded-lg text-amber-300 hover:bg-amber-500/10 transition cursor-pointer">
              <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M12 9v4m0 4h.01M10.3 3.9L1.8 18a2 2 0 001.7 3h17a2 2 0 001.7-3L13.7 3.9a2 2 0 00-3.4 0z" /></svg>
              <strong class="tabular-nums">{unscheduledTournamentCount}</strong> kategori belum terjadwal
            </button>
          {:else}
            <span class="inline-flex items-center gap-1.5 text-emerald-300"><svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M5 13l4 4L19 7" /></svg> Semua kategori terjadwal</span>
          {/if}
        </span>
      {/key}
      {#key liveTotalConflicts > 0}
        <span in:pop class="flex">
          {#if liveTotalConflicts > 0}
            <button type="button" onclick={showFirstConflict} class="inline-flex items-center gap-1.5 h-8 px-2.5 -mx-1 rounded-lg text-rose-300 hover:bg-rose-500/10 transition cursor-pointer">
              <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M12 9v4m0 4h.01M10.3 3.9L1.8 18a2 2 0 001.7 3h17a2 2 0 001.7-3L13.7 3.9a2 2 0 00-3.4 0z" /></svg>
              <strong class="tabular-nums">{liveTotalConflicts}</strong> atlet bentrok
            </button>
          {:else}
            <span class="inline-flex items-center gap-1.5 text-emerald-300"><svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M5 13l4 4L19 7" /></svg> Tidak ada atlet bentrok</span>
          {/if}
        </span>
      {/key}
      {#each activeWarnings as w (w.kind)}
        <button type="button" onclick={() => settleWarning(w)} title={w.text} class="inline-flex items-center gap-1.5 h-8 px-2.5 -mx-1 rounded-lg text-amber-300 hover:bg-amber-500/10 transition cursor-pointer">
          <svg class="w-4 h-4 shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M12 9v4m0 4h.01M10.3 3.9L1.8 18a2 2 0 001.7 3h17a2 2 0 001.7-3L13.7 3.9a2 2 0 00-3.4 0z" /></svg>
          {w.short}
        </button>
      {/each}
    {/if}
  </div>

  <!-- Main Body: Category Pool Sidebar + Timetable Grid -->
  <div class="flex-1 flex min-h-0 gap-3 overflow-hidden" inert={isRefreshing} aria-busy={isLoading || isRefreshing}>
    <!-- 1. Left Category Pool Sidebar (Collapsible) -->
    {#if isSidebarOpen}
      <aside in:slide={{ axis: "x", duration: isCalm() ? 0 : 260 }} class="w-72 bg-[#181a20] border border-white/[0.08] rounded-2xl flex flex-col shrink-0 p-3 overflow-hidden shadow-lg">
        <div class="flex items-center justify-between pb-2 border-b border-white/[0.06] shrink-0">
          <h4 class="text-base font-bold text-white">Kategori</h4>
          <button
            onclick={() => (isSidebarOpen = false)}
            class="w-9 h-9 -my-1 -mr-1 text-zinc-400 hover:text-white rounded-lg hover:bg-white/[0.06] transition flex items-center justify-center"
            title="Sembunyikan daftar kategori"
            aria-label="Sembunyikan daftar kategori"
          >
            <svg class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor">
              <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M15 19l-7-7 7-7" />
            </svg>
          </button>
        </div>

        <!-- Filter & Search in Pool -->
        <div class="py-2.5 space-y-2 shrink-0 border-b border-white/[0.06]">
          <div class="grid grid-cols-2 p-1 rounded-xl bg-[#111215] border border-white/[0.08]" role="radiogroup" aria-label="Kategori yang ditampilkan">
            {#each [{ open: true, label: "Belum", count: unscheduledTournamentCount }, { open: false, label: "Semua", count: categories.length }] as view (view.open)}
              <button
                type="button"
                role="radio"
                aria-checked={poolOnlyOpen === view.open}
                aria-label="{view.open ? 'Belum terjadwal' : 'Semua kategori'}: {view.count}"
                onclick={() => (poolOnlyOpen = view.open)}
                class="relative isolate h-9 rounded-lg text-sm font-semibold flex items-center justify-center gap-1.5 transition-colors cursor-pointer {poolOnlyOpen === view.open ? 'text-black' : 'text-zinc-400 hover:text-white'}"
              >
                {view.label}
                <span class="tabular-nums opacity-70" class:invisible={isLoading || loadFailed}>{view.count}</span>
                <span class="mark bg-white" use:glideMark={{ group: "timetable-pool", on: poolOnlyOpen === view.open }} aria-hidden="true"></span>
              </button>
            {/each}
          </div>
          <input
            type="text"
            bind:value={poolSearch}
            placeholder="Cari kategori"
            aria-label="Cari kategori"
            class="w-full h-9 bg-[#14161b] text-sm text-white px-3 rounded-lg border border-white/[0.08] focus:border-white/40 outline-none select-text"
          />

          <select
            bind:value={poolGroupFilter}
            aria-label="Filter kategori"
            class="w-full h-9 bg-[#14161b] text-sm text-zinc-300 px-2.5 rounded-lg border border-white/[0.08] focus:border-white/40 outline-none"
          >
            <option value="ALL">Semua kelompok umur</option>
            {#each ORDERED_GROUPS.filter((g) => categories.some((x) => x.age_group === g)) as grp}
              <option value={grp}>{grp}</option>
            {/each}
            <option value="SOLO">Hanya 1 atlet atau kosong</option>
            <option value="VALID_TOURNAMENT">Lebih dari 1 atlet</option>
            {#if hasFestivalCategories}
              <option value="TOURNAMENT">Bukan festival</option>
              <option value="FESTIVAL">Festival</option>
            {/if}
          </select>
        </div>

        <!-- Chips Pool List (Ultra-Compact) -->
        <div class="relative flex-1 overflow-y-auto space-y-1.5 pt-2 pr-1 scrollbar-thin">
          {#if isLoading}
            <div out:bonesOut class="bones absolute inset-0 pt-2 pr-1 space-y-1.5" aria-hidden="true">
              {#each { length: 8 } as _, i (i)}
                <div class="h-[76px] rounded-xl border border-white/[0.06] bg-[#14161b] px-2.5 py-3 space-y-2.5">
                  <div class="bone h-4 {i % 3 === 1 ? 'w-3/5' : 'w-4/5'}"></div>
                  <div class="bone h-3 w-1/2"></div>
                </div>
              {/each}
            </div>
          {/if}
          {#each poolSortedCategories as cat (cat.id)}
            {@const isAssigned = assignedCategoryIds.has(cat.id)}
            {@const missing = missingPartsByCat.get(cat.id)}
            {@const isPicked = placeSource?.cat.id === cat.id}
            <div
              data-card="pool:{cat.id}"
              class="relative rounded-xl border transition-colors {isPicked
                ? 'bg-sky-500/10 border-sky-400 ring-2 ring-sky-400/30'
                : isAssigned && !missing
                  ? 'bg-[#14161b]/40 border-white/[0.04]'
                  : 'bg-[#14161b] border-white/[0.08] hover:border-white/25'}"
            >
              <button
                type="button"
                onclick={() => startPlace(cat)}
                disabled={isAssigned && !missing}
                aria-pressed={isPicked}
                class="w-full text-left px-2.5 pt-2 pb-1.5 rounded-xl cursor-pointer disabled:cursor-default focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/40"
                title={isAssigned && !missing
                  ? "Sudah terjadwal"
                  : missing && missing.length > 0
                    ? `Pilih untuk menempatkan ${SPLIT_PART_LABEL[missing[0]]}, lalu klik sel kosong di jadwal`
                    : "Pilih, lalu klik sel kosong di jadwal"}
              >
                <span class="block text-sm font-semibold leading-snug line-clamp-2 {isAssigned && !missing ? 'text-zinc-500' : 'text-white'}" title={cat.nama}>{cat.nama}</span>
                <span class="mt-0.5 flex items-center gap-1.5 text-xs text-zinc-400">
                  <span class={cat.discipline === "kata" ? "text-purple-300/90" : "text-sky-300/90"}>{cat.discipline === "kata" ? "Kata" : "Kumite"}</span>
                  <span aria-hidden="true">·</span>
                  <span class="truncate">{cat.age_group}</span>
                  <span aria-hidden="true">·</span>
                  <span class="shrink-0 tabular-nums">{cat.atlet_count} atlet</span>
                </span>
              </button>

              <div class="px-2.5 pb-2 flex items-center gap-1 flex-wrap">
                {#if isAssigned && missing}
                  <span class="w-full text-[11px] font-semibold text-amber-300">{missing.map((p) => SPLIT_PART_LABEL[p]).join(", ")} belum terjadwal</span>
                  <span class="text-xs text-zinc-400 mr-0.5">Taruh {SPLIT_PART_LABEL[missing[0]]} di tatami</span>
                  {#each tatamis as t (t.id)}
                    <button
                      type="button"
                      onclick={() => quickAssignFromPool(cat, t.id, missing[0])}
                      class="h-8 min-w-8 px-2 rounded-lg bg-amber-500/15 hover:bg-amber-400 hover:text-black text-amber-200 border border-amber-500/30 text-sm font-bold tabular-nums transition cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-amber-400/50"
                      title={`Taruh ${SPLIT_PART_LABEL[missing[0]]} di sesi kosong pertama Tatami ${t.tatami_number}`}
                      aria-label={`Taruh ${cat.nama} ${SPLIT_PART_LABEL[missing[0]]} di Tatami ${t.tatami_number}`}
                    >
                      {t.tatami_number}
                    </button>
                  {/each}
                {:else if isAssigned}
                  <span class="inline-flex items-center gap-1 text-[11px] text-emerald-400/80">
                    <svg class="w-3 h-3" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="3" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M5 13l4 4L19 7" /></svg>
                    Terjadwal
                  </span>
                {:else}
                  <span class="text-xs text-zinc-400 mr-0.5">Taruh di tatami</span>
                  {#each tatamis as t (t.id)}
                    <button
                      type="button"
                      onclick={() => quickAssignFromPool(cat, t.id)}
                      class="h-8 min-w-8 px-2 rounded-lg bg-white/[0.06] hover:bg-white hover:text-black text-zinc-200 text-sm font-bold tabular-nums transition cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/40"
                      title={`Taruh di sesi kosong pertama Tatami ${t.tatami_number}`}
                      aria-label={`Taruh ${cat.nama} di Tatami ${t.tatami_number}`}
                    >
                      {t.tatami_number}
                    </button>
                  {/each}
                {/if}
              </div>
            </div>
          {/each}
          {#if poolFilteredCategories.length === 0 && !isLoading && !loadFailed}
            <div class="py-10 flex flex-col items-center gap-2 text-center text-sm {poolOnlyOpen && !poolSearch && unscheduledTournamentCount === 0 ? 'text-emerald-300' : 'text-zinc-400'}">
              {#if poolOnlyOpen && !poolSearch && unscheduledTournamentCount === 0 && categories.length > 0}
                <svg class="w-7 h-7" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M5 13l4 4L19 7" /></svg>
                Semua sudah terjadwal
              {:else}
                Tidak ada kategori
              {/if}
            </div>
          {/if}
        </div>
      </aside>
    {:else}
      <!-- Compact Vertical Toggle Button adjacent to Category Pool / Grid -->
      <button
        onclick={() => (isSidebarOpen = true)}
        class="h-auto my-auto py-3 px-1.5 bg-[#181a20] hover:bg-white/[0.08] text-zinc-400 hover:text-white border border-white/[0.08] rounded-r-xl flex flex-col items-center justify-center space-y-2 shrink-0 shadow-lg group transition cursor-pointer"
        title="Tampilkan daftar kategori"
        aria-label="Tampilkan daftar kategori"
      >
        <svg class="w-3.5 h-3.5 text-zinc-400 group-hover:text-white transition" fill="none" viewBox="0 0 24 24" stroke="currentColor">
          <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M9 5l7 7-7 7" />
        </svg>
        <span class="text-[11px] font-semibold [writing-mode:vertical-rl] rotate-180">Kategori</span>
        {#if unscheduledTournamentCount > 0}
          <span class="px-1 py-0.5 rounded text-[11px] font-mono font-bold bg-amber-500/20 text-amber-300">
            {unscheduledTournamentCount}
          </span>
        {/if}
      </button>
    {/if}

    <!-- 2. Right Timetable Workspace Grid -->
    <div class="relative flex-1 flex flex-col min-w-0 overflow-hidden">
      <!-- Day tabs | start time, date, + Sesi, + Tatami -->
      <div class="flex flex-wrap items-center justify-between gap-2 pb-3 shrink-0 transition-opacity" class:opacity-40={loadFailed} inert={isLoading || loadFailed}>
        <div class="flex items-center gap-1.5 overflow-x-auto scrollbar-none">
          {#if isLoading}
            <span class="bone h-9 w-20 rounded-xl" aria-hidden="true"></span>
          {/if}
          {#each days as day, idx}
            <div class="relative isolate flex items-center rounded-xl border transition-colors {activeDayIndex === idx ? 'text-black border-transparent' : 'bg-white/[0.04] text-zinc-300 border-white/[0.08] hover:bg-white/[0.08]'}">
              <button onclick={() => (activeDayIndex = idx)} class="h-9 pl-3.5 {activeDayIndex === idx && days.length > 1 ? 'pr-1.5' : 'pr-3.5'} text-sm font-semibold whitespace-nowrap cursor-pointer">
                {dayName(day.label)}
              </button>
              {#if activeDayIndex === idx && days.length > 1}
                <button
                  onclick={promptDeleteCurrentDay}
                  disabled={isConfirmLoading}
                  class="h-9 pr-2.5 pl-1 text-zinc-500 hover:text-rose-600 transition cursor-pointer"
                  title="Hapus {dayName(day.label)}"
                  aria-label="Hapus {dayName(day.label)}"
                >
                  <svg class="w-3 h-3" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2.5" d="M6 18L18 6M6 6l12 12" /></svg>
                </button>
              {/if}
              <span class="mark bg-white" use:glideMark={{ group: "timetable-day", on: activeDayIndex === idx }} aria-hidden="true"></span>
            </div>
          {/each}
          <button
            onclick={handleAddDay}
            class="h-9 px-3 bg-white/[0.03] hover:bg-white/[0.06] text-zinc-400 hover:text-white text-sm font-semibold rounded-xl border border-dashed border-white/[0.15] transition cursor-pointer whitespace-nowrap"
          >
            + Hari
          </button>
        </div>

        <div class="flex flex-wrap items-center gap-2">
          <label class="h-9 flex items-center gap-2 bg-[#181a20] px-3 rounded-xl border border-white/[0.08]">
            <span class="text-sm text-zinc-400 whitespace-nowrap">Jam mulai</span>
            <input type="time" bind:value={startTimeStr} onchange={() => saveStartTime(eventId, startTimeStr)} class="bg-transparent text-sm text-white outline-none cursor-pointer" />
          </label>
          {#if isLoading}
            <span class="bone h-9 w-52 rounded-xl" aria-hidden="true"></span>
          {/if}
          {#if activeDay}
            <label class="h-9 flex items-center gap-2 bg-[#181a20] px-3 rounded-xl border border-white/[0.08]">
              <span class="text-sm text-zinc-400">Tanggal</span>
              <input type="date" bind:this={dateInputEl} bind:value={activeDay.tanggal} onchange={markDirty} class="bg-transparent text-sm text-white outline-none cursor-pointer" />
            </label>
          {/if}

          <button onclick={handleAddTatami} class="h-9 px-3 bg-white/[0.04] hover:bg-white/[0.08] text-zinc-300 hover:text-white text-sm font-semibold whitespace-nowrap rounded-xl border border-white/[0.08] transition flex items-center gap-1.5 cursor-pointer">+ Tatami</button>
        </div>
      </div>

      <!-- Timetable Grid Table Container -->
      <div bind:this={gridEl} class="relative flex-1 overflow-y-auto min-h-0 rounded-2xl border border-white/[0.08] bg-[#181a20] shadow-lg flex flex-col scrollbar-thin">
        {#if isLoading}
          <TimetableSkeleton columns={expectedTatamis} />
        {:else if loadFailed}
          <div class="flex-1 flex flex-col items-center justify-center gap-3 py-20" role="alert">
            <span class="text-base font-semibold text-zinc-200">Jadwal belum bisa dibuka</span>
            <button onclick={loadTimetable} class="h-11 px-5 bg-white text-black hover:bg-zinc-200 font-bold text-sm rounded-xl shadow-md">Coba lagi</button>
          </div>
        {:else if !activeDay || activeDay.rows.length === 0}
          <div class="flex-1 flex flex-col items-center justify-center py-20 text-zinc-500">
            <span class="text-base font-semibold text-zinc-200">Belum ada sesi di hari ini</span>
            <div class="flex items-center space-x-2 mt-3">
              <button onclick={openAutoScheduleModal} class="h-11 px-5 bg-white text-black hover:bg-zinc-200 font-bold text-sm rounded-xl shadow-md transition flex items-center gap-2">
                <svg class="w-4 h-4 text-amber-600" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M13 10V3L4 14h7v7l9-11h-7z" /></svg>
                Susun otomatis
              </button>
              <button onclick={addRowAtEnd} class="h-11 px-5 bg-white/[0.04] text-zinc-200 border border-white/[0.1] hover:bg-white/[0.08] font-semibold text-sm rounded-xl transition">Isi sendiri</button>
            </div>
          </div>
        {:else}
          <table class="w-full text-left border-collapse">
            <thead class="bg-[#111215] text-zinc-400 text-sm sticky top-0 z-10 border-b border-white/[0.08]">
              <tr>
                <th class="sticky left-0 z-[1] bg-[#111215] py-3 px-4 w-36 min-w-36 font-semibold">Sesi</th>
                {#each tatamis as tatami}
                  {@const tMeta = tatamiTimelines[tatami.id]}
                  <th class="group/head py-2.5 px-3 min-w-[200px] font-semibold border-l border-white/[0.06]">
                    <div class="flex items-center justify-between gap-1.5">
                      <div>
                        <span class="text-white font-bold">Tatami {tatami.tatami_number}</span>
                        {#if tMeta}
                          <span class="block text-xs text-zinc-400 font-normal tabular-nums">
                            {tMeta.totalMatches} partai{#if tMeta.totalMatches > 0}, selesai ± {tMeta.finishTime}{/if}
                          </span>
                        {/if}
                      </div>

                      <!-- Direct remove tatami button (replaced 1-item dropdown) -->
                      {#if tatamis.length > 1}
                        <button
                          type="button"
                          onclick={() => promptRemoveTatami(tatami.id)}
                          title={`Hapus Tatami ${tatami.tatami_number}`}
                          aria-label={`Hapus Tatami ${tatami.tatami_number}`}
                          class="w-8 h-8 rounded-lg text-zinc-400 hover:text-rose-300 hover:bg-rose-500/10 flex items-center justify-center transition cursor-pointer shrink-0 [@media(hover:hover)]:opacity-0 group-hover/head:opacity-100 focus-visible:opacity-100"
                        >
                          <svg class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true">
                            <path stroke-linecap="round" stroke-linejoin="round" d="M19 7l-.867 12.142A2 2 0 0116.138 21H7.862a2 2 0 01-1.995-1.858L5 7m5 4v6m4-6v6m1-10V4a1 1 0 00-1-1h-4a1 1 0 00-1 1v3M4 7h16" />
                          </svg>
                        </button>
                      {/if}
                    </div>
                  </th>
                {/each}
                <th class="py-3 px-2 w-14 text-center font-semibold border-l border-white/[0.06]"><span class="sr-only">Aksi sesi</span></th>
              </tr>
            </thead>
            <tbody class="divide-y divide-white/[0.04] text-xs">
              {#each activeDay.rows as row, rIdx}
                {#if row.row_type === "label"}
                  <!-- ISHOMA / Break Banner Row -->
                  <tr data-card="row:{row.label_text}:{row.time_label}" class="relative bg-amber-500/[0.04] hover:bg-amber-500/[0.07] transition group">
                    <td class="sticky left-0 z-[7] bg-[#1c1b1d] border-r border-white/[0.06] py-3 px-4 align-middle">
                      <input
                        type="text"
                        bind:value={row.time_label}
                        onchange={markDirty}
                        placeholder="Jam" aria-label="Jam istirahat"
                        class="w-full bg-[#14161b] text-amber-300 text-sm px-2.5 py-1.5 rounded-lg border border-amber-500/20 outline-none"
                      />
                    </td>
                    <td colspan={tatamis.length} class="py-3 px-4 align-middle border-l border-white/[0.06]">
                      <div class="flex items-center space-x-2">
                        <span class="px-1.5 py-0.5 rounded text-[11px] font-semibold bg-amber-500/20 text-amber-300">{isLunchText(row.label_text) || isJedaText(row.label_text) ? "Istirahat" : "Acara"}</span>
                        <input
                          type="text"
                          bind:value={row.label_text}
                          onchange={markDirty}
                          placeholder="Nama istirahat" aria-label="Nama istirahat"
                          class="flex-1 bg-[#14161b] text-amber-200 font-bold text-sm px-3 py-1.5 rounded-lg border border-amber-500/20 outline-none uppercase"
                        />
                      </div>
                    </td>
                    <td class="py-3 px-3 text-center align-middle border-l border-white/[0.06]">
                      <button type="button" onclick={(e) => openMenuAt(e, "row", rIdx)} class="w-9 h-9 rounded-lg inline-flex items-center justify-center text-zinc-400 hover:text-white hover:bg-white/[0.08] cursor-pointer" aria-label="Pilihan untuk istirahat ini" aria-haspopup="menu">
                        <svg class="w-4 h-4" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><circle cx="5" cy="12" r="1.8" /><circle cx="12" cy="12" r="1.8" /><circle cx="19" cy="12" r="1.8" /></svg>
                      </button>
                    </td>
                  </tr>
                {:else}
                  <!-- Slot Row -->
                  {@const sesiNum = activeDaySessionNumbers[rIdx] || rIdx + 1}
                  {@const rowClashes = clashesOf(row)}
                  <tr class="hover:bg-white/[0.02] transition group {rowClashes.length > 0 ? 'bg-rose-500/[0.03]' : ''}">
                    <!-- Time Column -->
                    <td class="sticky left-0 z-[7] bg-[#181a20] border-r border-white/[0.06] py-3 px-4 align-top w-36 min-w-36">
                      <div class="space-y-1">
                        <span class="text-sm font-bold text-zinc-200 block px-0.5">
                          Sesi <span class="tabular-nums">{sesiNum}</span>
                        </span>
                        <input
                          type="text"
                          bind:value={row.time_label}
                          onchange={markDirty}
                          placeholder="Catatan"
                          title="Label bebas untuk sesi ini. Jam mulai tiap kategori dihitung otomatis."
                          class="w-full bg-[#14161b] text-zinc-200 text-xs px-2 py-1 rounded-lg border border-white/[0.08] focus:border-white/40 outline-none placeholder:text-zinc-600 select-text"
                        />
                        {#if rowClashes.length > 0}
                          <button
                            onclick={() => openRowConflictModal(row, rIdx)}
                            class="w-full mt-1 px-2 py-1 bg-rose-500/10 border border-rose-500/40 rounded-md text-xs font-semibold text-rose-300 text-left flex items-center space-x-1 hover:bg-rose-500/20 transition cursor-pointer"
                          >
                            <svg class="w-3 h-3 text-rose-400 shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor">
                              <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M12 9v2m0 4h.01m-6.938 4h13.856c1.54 0 2.502-1.667 1.732-3L13.732 4c-.77-1.333-2.694-1.333-3.464 0L3.34 16c-.77 1.333.192 3 1.732 3z"/>
                            </svg>
                            <span class="truncate">{rowClashes.length} atlet bentrok</span>
                          </button>
                        {/if}
                      </div>
                    </td>

                    <!-- Tatami Cells -->
                    {#each tatamis as tatami}
                      {@const cell = row.cells.find((c) => c.tatami_id === tatami.id)}
                      {@const time = cellTimes[`${rIdx}:${tatami.id}`]}
                      {@const isMoveSource = moveSource?.dayIndex === activeDayIndex && moveSource?.rowIdx === rIdx && moveSource?.tatamiId === tatami.id}
                      <td class="py-2.5 px-3 align-top border-l border-white/[0.06] relative">
                        {#if placeSource && !cellHasContent(cell)}
                          <button
                            type="button"
                            onclick={() => dropPlaceOn(rIdx, tatami.id)}
                            in:pop class="group/target absolute inset-1.5 z-[5] rounded-xl border-2 border-dashed border-sky-400/40 bg-[#15202b] hover:bg-[#173247] hover:border-sky-400 transition flex items-center justify-center"
                            aria-label="Tempatkan {placeSource.cat.nama} di Tatami {tatami.tatami_number} sesi {sesiNum}"
                          >
                            <span class="px-2 py-0.5 rounded-full bg-sky-500/20 group-hover/target:bg-sky-400 text-sky-200 group-hover/target:text-black text-sm font-bold transition">
                              Taruh di sini
                            </span>
                          </button>
                        {/if}
                        {#if moveSource && !isMoveSource}
                          <button
                            type="button"
                            onclick={() => dropMoveOn(rIdx, tatami.id)}
                            in:pop class="group/target absolute inset-1.5 z-[5] rounded-xl border-2 border-dashed border-sky-400/40 hover:border-sky-400 transition flex {cellHasContent(cell) ? 'items-start justify-end p-1.5 bg-sky-500/[0.06] hover:bg-sky-500/20' : 'items-center justify-center bg-[#15202b] hover:bg-[#173247]'}"
                            aria-label="{cellHasContent(cell) ? 'Tukar dengan' : 'Pindahkan ke'} Tatami {tatami.tatami_number} sesi {sesiNum}"
                          >
                            <span class="px-2.5 py-1 rounded-full bg-[#16384f] group-hover/target:bg-sky-400 text-sky-100 group-hover/target:text-black text-sm font-bold transition">
                              {cellHasContent(cell) ? "Tukar" : "Pindah ke sini"}
                            </span>
                          </button>
                        {/if}
                        {#if cell && cell.nomor_tanding_id}
                          <!-- Category card: the whole card picks it up, everything else is in its menu -->
                          <div
                            data-card="{cell.nomor_tanding_id}:{cell.part ?? ''}"
                            data-from="pool:{cell.nomor_tanding_id}"
                            class="relative bg-[#14161b] hover:bg-[#1d2027] border rounded-xl p-2.5 group/cell transition-colors shadow-sm {isMoveSource ? 'border-sky-400 ring-2 ring-sky-400/30' : 'border-white/[0.1] hover:border-white/40'}"
                          >
                            <div class="flex items-center justify-between gap-1.5 mb-1 h-7">
                              <span class="px-1.5 py-0.5 rounded text-xs font-semibold shrink-0 {cell.discipline === 'kata' ? 'bg-purple-500/15 text-purple-300' : 'bg-sky-500/15 text-sky-300'}">
                                {cell.discipline === "kata" ? "Kata" : "Kumite"}
                              </span>
                              <span class="pick-hint ml-auto text-xs font-semibold text-sky-300" aria-hidden="true">{isMoveSource ? "Batal" : "Pindahkan"}</span>
                              <button
                                type="button"
                                onclick={(e) => openMenuAt(e, "cell", rIdx, tatami.id)}
                                class="relative z-[1] -mr-1 w-8 h-8 shrink-0 rounded-lg flex items-center justify-center text-zinc-400 hover:text-white hover:bg-white/[0.1] cursor-pointer"
                                aria-label="Pilihan untuk {cell.nomor_tanding_nama || `Kategori #${cell.nomor_tanding_id}`}"
                                aria-haspopup="menu"
                              >
                                <svg class="w-4 h-4" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><circle cx="5" cy="12" r="1.8" /><circle cx="12" cy="12" r="1.8" /><circle cx="19" cy="12" r="1.8" /></svg>
                              </button>
                            </div>

                            <button
                              type="button"
                              data-own-hover
                              onclick={() => startMove(rIdx, tatami.id)}
                              aria-pressed={isMoveSource}
                              aria-label="Pindahkan {cellDisplayName(cell)}"
                              class="block w-full text-left font-bold text-white text-[13px] leading-snug line-clamp-2 cursor-pointer outline-none after:absolute after:inset-0 after:rounded-xl focus-visible:after:ring-2 focus-visible:after:ring-white/60"
                            >
                              {cell.nomor_tanding_nama || `Kategori #${cell.nomor_tanding_id}`}
                            </button>
                            {#if cell.part}
                              <span class="inline-block mt-1 px-1.5 py-0.5 rounded text-[11px] font-semibold bg-amber-500/20 text-amber-300">{SPLIT_PART_LABEL[cell.part]}</span>
                            {/if}
                            {#if time}
                              <div class="mt-1 text-xs tabular-nums text-zinc-300" title="Perkiraan {cell.est_duration_minutes} menit">{time.start}–{time.end}</div>
                            {/if}

                            <div class="flex items-center justify-between mt-2 pt-1.5 border-t border-white/[0.06] text-xs text-zinc-400">
                              <span class="truncate">{cell.atlet_count} atlet · {cell.matches} partai</span>
                              <span class="shrink-0 tabular-nums text-zinc-500 ml-2">{cell.est_duration_minutes} menit</span>
                            </div>

                            {#if cell.progress_status === 'selesai'}
                              <div class="mt-1 flex items-center gap-1 text-[11px] font-semibold text-emerald-400">
                                <svg class="w-3 h-3" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="3" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M5 13l4 4L19 7" /></svg>
                                <span>Selesai</span>
                              </div>
                            {:else if cell.progress_status === 'running'}
                              <div class="mt-1 flex items-center gap-1 text-[11px] font-semibold text-amber-300">
                                <svg class="w-3 h-3" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M8 5v14l11-7z" /></svg>
                                <span>Sedang main</span>
                              </div>
                            {/if}
                          </div>
                        {:else if cell && cell.custom_text}
                          {@const festCard = isFestivalText(cell.custom_text)}
                          <!-- Custom Text Card -->
                          <div data-card="text:{tatami.id}:{cell.custom_text}" data-from="" class="rounded-xl p-2.5 relative group/cell transition-colors {festCard ? 'bg-emerald-500/[0.12] border border-emerald-500/40 hover:border-emerald-400/70' : 'bg-[#14161b] border border-amber-500/20 hover:border-amber-500/40'}">
                            <div class="flex items-center justify-between mb-1">
                              <span class="px-1.5 py-0.5 rounded text-[11px] font-semibold {festCard ? 'bg-emerald-500/25 text-emerald-200' : 'bg-amber-500/20 text-amber-300'}">
                                {cell.is_festival ? 'Festival' : isJedaText(cell.custom_text) ? 'Jeda' : cell.is_break ? 'Istirahat' : 'Catatan'}
                              </span>
                              <button type="button" onclick={(e) => openMenuAt(e, "cell", rIdx, tatami.id)} class="-mr-1 w-8 h-8 rounded-lg flex items-center justify-center text-zinc-400 hover:text-white hover:bg-white/[0.1] cursor-pointer" aria-label="Pilihan untuk {cell.custom_text}" aria-haspopup="menu">
                                <svg class="w-4 h-4" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><circle cx="5" cy="12" r="1.8" /><circle cx="12" cy="12" r="1.8" /><circle cx="19" cy="12" r="1.8" /></svg>
                              </button>
                            </div>
                            {#if festCard}
                              <div class="font-black text-emerald-100 text-sm tracking-wide">FESTIVAL</div>
                              <div class="mt-1 text-xs text-emerald-200">
                                {customTextAthletes(cell.custom_text)} atlet · {customTextMatches(cell.custom_text)} partai · {customTextMinutes(cell.custom_text)} menit
                              </div>
                            {:else}
                              <div class="font-bold text-amber-200 text-xs line-clamp-2">
                                {cell.custom_text}
                              </div>
                            {/if}
                            {#if time}
                              <div class="mt-1.5 text-xs tabular-nums {festCard ? 'text-emerald-200' : 'text-amber-200'}">{time.start}–{time.end}</div>
                            {/if}
                          </div>
                        {:else}
                          <!-- Empty Placeholder -->
                          <button
                            type="button"
                            onclick={() => openPicker(rIdx, tatami.id)}
                            class="w-full h-20 rounded-xl border border-dashed border-white/[0.1] hover:border-white/30 hover:bg-white/[0.03] text-zinc-400 hover:text-white transition flex items-center justify-center text-sm font-semibold focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/40"
                            aria-label="Pilih kategori untuk Tatami {tatami.tatami_number} sesi {sesiNum}"
                          >
                            + Isi
                          </button>
                        {/if}
                      </td>
                    {/each}

                    <!-- Row Actions (Only in Edit Mode) -->
                    <td class="py-3 px-2 text-center align-top border-l border-white/[0.06]">
                      <button type="button" onclick={(e) => openMenuAt(e, "row", rIdx)} class="w-9 h-9 rounded-lg inline-flex items-center justify-center text-zinc-400 hover:text-white hover:bg-white/[0.08] cursor-pointer" aria-label="Pilihan untuk sesi {sesiNum}" aria-haspopup="menu">
                        <svg class="w-4 h-4" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><circle cx="5" cy="12" r="1.8" /><circle cx="12" cy="12" r="1.8" /><circle cx="19" cy="12" r="1.8" /></svg>
                      </button>
                    </td>
                  </tr>
                {/if}
              {/each}
            </tbody>
          </table>
        {/if}
      </div>

      {#if activeDay && activeDay.rows.length > 0 && !isLoading}
        <div class="pt-3 flex items-center gap-2 shrink-0">
          <button type="button" onclick={addRowAtEnd} class="h-10 px-4 rounded-xl border border-dashed border-white/[0.18] text-zinc-300 hover:text-white hover:border-white/40 hover:bg-white/[0.05] text-sm font-semibold transition cursor-pointer whitespace-nowrap flex-1">+ Sesi</button>
          <button type="button" onclick={() => (ishomaPromptOpen = true)} class="h-10 px-4 rounded-xl border border-dashed border-white/[0.18] text-zinc-300 hover:text-white hover:border-white/40 hover:bg-white/[0.05] text-sm font-semibold transition cursor-pointer whitespace-nowrap">+ Istirahat</button>
          <!-- one block "FESTIVAL" hides which class is on; with festival classes those are placed themselves -->
          {#if !hasFestivalCategories}
            <button type="button" onclick={() => (festivalPromptOpen = true)} class="h-10 px-4 rounded-xl border border-dashed border-white/[0.18] text-zinc-300 hover:text-white hover:border-white/40 hover:bg-white/[0.05] text-sm font-semibold transition cursor-pointer whitespace-nowrap">+ Festival</button>
          {/if}
        </div>
      {/if}

      <!-- Placing or moving: floats over the grid, so nothing shifts while the target is chosen -->
      {#if placeSource || moveSource}
        <div in:pop out:popOut class="absolute bottom-16 left-1/2 -translate-x-1/2 z-20 max-w-[calc(100%-2rem)] pl-4 pr-2 py-2 rounded-2xl bg-sky-500 text-black shadow-2xl flex items-center gap-3" role="status">
          <span class="text-sm font-semibold truncate">
            {#if placeSource}
              Klik tempat untuk <strong>{placeSource.cat.nama}{placeSource.part ? ` (${SPLIT_PART_LABEL[placeSource.part]})` : ""}</strong>
            {:else if moveSource}
              Klik tujuan untuk <strong>{moveSource.name}</strong>{moveSource.dayIndex !== activeDayIndex ? ` dari ${moveSource.dayLabel}` : ""}
            {/if}
          </span>
          <button type="button" onclick={() => (placeSource ? cancelPlace() : cancelMove())} class="h-9 px-3.5 rounded-xl bg-black/15 hover:bg-black/25 text-sm font-bold shrink-0 cursor-pointer">Batal</button>
        </div>
      {/if}
    </div>
  </div>
</div>

<div class="sr-only" role="status">{spoken}</div>

<!-- "⋯" menu -->
{#if menu && menuItems.length > 0}
  <button type="button" class="fixed inset-0 z-40 cursor-default" tabindex="-1" aria-label="Tutup menu" onclick={closeMenu}></button>
  <div role="menu" tabindex="-1" style={menu.style} class="fixed z-50 w-60 bg-[#1b1e25] border border-white/[0.16] rounded-xl shadow-2xl p-1.5" onkeydown={menuKeys} use:focusFirst>
    {#each menuItems as item (item.label)}
      <button
        type="button"
        role="menuitem"
        disabled={item.disabled}
        onclick={() => {
          closeMenu();
          item.run();
        }}
        class="w-full h-10 px-3 rounded-lg text-left text-sm font-medium transition cursor-pointer disabled:opacity-35 disabled:cursor-default outline-none focus-visible:bg-white/[0.08] {item.danger ? 'text-rose-300 hover:bg-rose-500/15' : 'text-zinc-200 hover:bg-white/[0.08] hover:text-white'}"
      >
        {item.label}
      </button>
    {/each}
  </div>
{/if}

<!-- Category Picker (click an empty cell in edit mode) -->
{#if pickerTarget}
  {@const pickTatami = tatamis.find((t) => t.id === pickerTarget?.tatamiId)}
  <div class="fixed inset-0 z-50 flex items-start justify-center pt-[12vh] p-4 bg-black/70 backdrop-blur-xs">
    <button type="button" class="absolute inset-0 cursor-default" aria-label="Tutup pemilih kategori" onclick={closePicker}></button>
    <div
      class="relative bg-[#181a20] border border-white/[0.12] rounded-2xl shadow-2xl w-full max-w-xl flex flex-col max-h-[70vh]"
      role="dialog"
      aria-modal="true"
      aria-labelledby="picker-title"
    >
      <div class="px-4 pt-4 pb-3 border-b border-white/[0.08]">
        <div class="flex items-center justify-between">
          <h3 id="picker-title" class="text-sm font-black tracking-tight text-white">
            Isi Tatami <span class="tabular-nums">{pickTatami?.tatami_number}</span>, Sesi <span class="tabular-nums">{activeDaySessionNumbers[pickerTarget.rowIdx] || pickerTarget.rowIdx + 1}</span>
          </h3>
          <span class="text-xs text-zinc-500">{pickerOptions.length + pickerPartOptions.length} belum terjadwal</span>
        </div>
        <input
          use:focusOnMount
          type="text"
          bind:value={catPickSearch}
          onkeydown={(e) => {
            if (e.key === "Enter" && pickerPartOptions.length > 0 && pickerTarget) {
              e.preventDefault();
              const first = pickerPartOptions[0];
              placeCategory(first.cat, pickerTarget.rowIdx, pickerTarget.tatamiId, first.part);
              pickerTarget = null;
            } else if (e.key === "Enter" && pickerOptions.length > 0) {
              e.preventDefault();
              pickCategory(pickerOptions[0]);
            }
          }}
          placeholder="Cari kategori"
          class="mt-3 w-full bg-[#14161b] text-sm text-white px-3 py-2 rounded-lg border border-white/[0.1] focus:border-white/30 outline-none"
        />
        {#if hasFestivalCategories}
          <label class="mt-2 inline-flex items-center gap-2 text-xs text-zinc-400 cursor-pointer">
            <input type="checkbox" bind:checked={pickerShowFestival} class="accent-amber-500" />
            Tampilkan kategori festival
          </label>
        {/if}
      </div>
      <div class="flex-1 overflow-y-auto p-2 scrollbar-thin">
        {#each pickerPartOptions as opt (`${opt.cat.id}:${opt.part}`)}
          {@const share = splitPartShare(opt.cat.atlet_count, opt.cat.matches, opt.cat.est_duration_minutes, opt.part)}
          <button
            type="button"
            onclick={() => {
              if (!pickerTarget) return;
              placeCategory(opt.cat, pickerTarget.rowIdx, pickerTarget.tatamiId, opt.part);
              pickerTarget = null;
            }}
            class="w-full text-left px-3 py-2 rounded-lg hover:bg-white/[0.06] focus:bg-white/[0.06] outline-none transition flex items-center gap-3"
          >
            <span class="px-1.5 py-0.5 rounded text-xs font-bold shrink-0 {opt.cat.discipline === 'kata' ? 'bg-purple-500/20 text-purple-300' : 'bg-sky-500/20 text-sky-300'}">{opt.cat.discipline}</span>
            <span class="flex-1 min-w-0">
              <span class="block text-sm font-bold text-white leading-snug">{opt.cat.nama}</span>
              <span class="inline-block mt-0.5 px-1.5 py-0.5 rounded text-xs font-bold bg-amber-500/20 text-amber-300">{SPLIT_PART_LABEL[opt.part]}</span>
            </span>
            <span class="shrink-0 text-right text-xs text-zinc-400 tabular-nums">
              {share.entries} atlet · {share.matches} partai<br />~{share.minutes} menit
            </span>
          </button>
        {/each}
        {#each pickerOptions as cat (cat.id)}
          <button
            type="button"
            onclick={() => pickCategory(cat)}
            class="w-full text-left px-3 py-2 rounded-lg hover:bg-white/[0.06] focus:bg-white/[0.06] outline-none transition flex items-center gap-3"
          >
            <span class="px-1.5 py-0.5 rounded text-xs font-bold shrink-0 {cat.discipline === 'kata' ? 'bg-purple-500/20 text-purple-300' : 'bg-sky-500/20 text-sky-300'}">{cat.discipline}</span>
            <span class="flex-1 min-w-0">
              <span class="block text-sm font-bold text-white leading-snug">{cat.nama}</span>
              <span class="block text-xs text-zinc-500">{cat.age_group}</span>
            </span>
            <span class="shrink-0 text-right text-xs text-zinc-400 tabular-nums">
              {cat.atlet_count} atlet · {cat.matches} partai<br />~{cat.est_duration_minutes} menit
            </span>
          </button>
        {:else}
          <div class="py-10 text-center text-sm text-zinc-500">
            {pickerPartOptions.length > 0 ? "" : catPickSearch ? "Tidak ada kategori yang cocok." : "Semua kategori sudah terjadwal."}
          </div>
        {/each}
      </div>
    </div>
  </div>
{/if}

<!-- Bagi kategori ke 2 tatami -->
{#if splitTarget && activeDay}
  {@const srcCell = activeDay.rows[splitTarget.rowIdx]?.cells.find((c) => c.tatami_id === splitTarget?.tatamiId)}
  {@const srcCat = categories.find((c) => c.id === srcCell?.nomor_tanding_id)}
  {@const candidates = splitCandidates(splitTarget.rowIdx, splitTarget.tatamiId)}
  {@const thisNum = tatamis.find((t) => t.id === splitTarget?.tatamiId)?.tatami_number}
  {@const otherNum = tatamis.find((t) => t.id === splitOtherTatami)?.tatami_number}
  <div
    class="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/70 backdrop-blur-xs"
    role="presentation"
    onclick={(e) => { if (e.target === e.currentTarget) splitTarget = null; }}
  >
    <div class="bg-[#181a20] border border-white/10 rounded-2xl p-6 shadow-2xl max-w-md w-full" role="dialog" aria-modal="true" aria-labelledby="split-title">
      <div class="flex items-center justify-between pb-3 border-b border-white/[0.08]">
        <h3 id="split-title" class="text-base font-black text-white tracking-tight">Bagi ke 2 tatami</h3>
        <button onclick={() => (splitTarget = null)} class="text-zinc-400 hover:text-white p-1" title="Tutup dialog" aria-label="Tutup dialog">
          <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12"/></svg>
        </button>
      </div>
      {#if srcCat}
        {@const top = splitPartShare(srcCat.atlet_count, srcCat.matches, srcCat.est_duration_minutes, "top")}
        {@const bottom = splitPartShare(srcCat.atlet_count, srcCat.matches, srcCat.est_duration_minutes, "bottom")}
        <div class="py-4 space-y-4 text-sm text-zinc-300">
          <div class="font-bold text-white text-sm leading-snug">{srcCat.nama}</div>

          <div class="grid grid-cols-2 gap-2">
            <div class="bg-[#14161b] border border-white/[0.08] rounded-xl p-3">
              <div class="text-xs font-bold text-amber-300">Pool Atas</div>
              <div class="mt-1 text-white">Tatami {thisNum}</div>
              <div class="mt-1 text-xs text-zinc-500">{top.entries} atlet · {top.matches} partai</div>
            </div>
            <div class="bg-[#14161b] border border-white/[0.08] rounded-xl p-3">
              <div class="text-xs font-bold text-amber-300">Pool Bawah</div>
              <select
                bind:value={splitOtherTatami}
                class="mt-1 w-full bg-[#181a20] text-sm text-white px-2 py-1 rounded-lg border border-white/[0.1] focus:border-white outline-none"
                aria-label="Tatami untuk pool bawah"
              >
                {#each candidates as c (c.t.id)}
                  <option value={c.t.id} disabled={!c.free}>Tatami {c.t.tatami_number}{c.free ? "" : " (terisi)"}</option>
                {/each}
              </select>
              <div class="mt-1 text-xs text-zinc-500">{bottom.entries} atlet · {bottom.matches} partai</div>
            </div>
          </div>

          <fieldset class="space-y-1.5">
            <legend class="text-xs font-bold text-zinc-400 mb-1.5">Final</legend>
            <label class="flex items-center gap-2 cursor-pointer">
              <input type="radio" bind:group={splitFinal} value="top" class="accent-white" />
              Tatami {thisNum}, setelah pool atas
            </label>
            <label class="flex items-center gap-2 cursor-pointer">
              <input type="radio" bind:group={splitFinal} value="bottom" class="accent-white" disabled={splitOtherTatami == null} />
              Tatami {otherNum ?? "-"}, setelah pool bawah
            </label>
            <label class="flex items-center gap-2 cursor-pointer">
              <input type="radio" bind:group={splitFinal} value="separate" class="accent-white" />
              Sesi lain, dipilih nanti
            </label>
          </fieldset>

          {#if candidates.every((c) => !c.free)}
            <div class="text-rose-300 text-xs">Semua tatami lain sudah terisi di sesi ini. Kosongkan salah satu dulu.</div>
          {/if}
        </div>
        <div class="flex justify-end gap-2 pt-3 border-t border-white/[0.08]">
          <button onclick={() => (splitTarget = null)} class="h-11 px-3.5 bg-white/[0.04] text-zinc-200 border border-white/[0.1] font-semibold text-sm rounded-xl">Batal</button>
          <button
            onclick={applySplit}
            disabled={splitOtherTatami == null}
            class="h-11 px-4 bg-white text-black hover:bg-zinc-200 font-bold text-sm rounded-xl shadow-md disabled:opacity-40"
          >Bagi</button>
        </div>
      {/if}
    </div>
  </div>
{/if}

<!-- Auto-Jadwal Cerdas Modal -->
{#if autoScheduleModalOpen}
  <div class="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/70 backdrop-blur-xs">
    <div class="bg-[#181a20] border border-amber-500/30 rounded-2xl p-6 shadow-2xl max-w-lg w-full flex flex-col max-h-[85vh]">
      <div class="flex items-center justify-between pb-3 border-b border-white/[0.08] shrink-0">
        <div class="flex items-center space-x-2">
          <svg class="w-5 h-5 text-amber-400" fill="none" viewBox="0 0 24 24" stroke="currentColor">
            <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M13 10V3L4 14h7v7l9-11h-7z" />
          </svg>
          <h3 class="text-base font-black text-white tracking-tight">Susun otomatis</h3>
        </div>
        <button onclick={() => (autoScheduleModalOpen = false)} class="text-zinc-400 hover:text-white p-1" title="Tutup dialog">
          <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12"/></svg>
        </button>
      </div>

      <div class="py-4 space-y-4 overflow-y-auto pr-1 scrollbar-thin">
        <div class="space-y-2">
          <span class="block text-sm font-bold text-zinc-300">Isi {dayName(activeDay?.label ?? "")}</span>
          <div class="grid grid-cols-2 p-1 rounded-xl bg-[#111215] border border-white/[0.08]" role="radiogroup" aria-label="Isi hari ini">
            {#each [{ all: true, label: "Susun dari awal" }, { all: false, label: "Tambahkan sisanya" }] as way (way.all)}
              <button
                type="button"
                role="radio"
                aria-checked={autoOverwriteExisting === way.all}
                onclick={() => (autoOverwriteExisting = way.all)}
                class="relative isolate h-11 rounded-lg text-sm font-bold transition-colors cursor-pointer {autoOverwriteExisting === way.all ? 'text-black' : 'text-zinc-400 hover:text-white'}"
              >
                {way.label}
                <span class="mark bg-white" use:glideMark={{ group: "timetable-auto", on: autoOverwriteExisting === way.all }} aria-hidden="true"></span>
              </button>
            {/each}
          </div>
        </div>

        {#if days.length > 1 && autoOverwriteExisting}
          <div class="grid grid-cols-2 p-1 rounded-xl bg-[#111215] border border-white/[0.08]" role="radiogroup" aria-label="Hari yang disusun">
            {#each [{ all: true, label: `Semua ${days.length} hari` }, { all: false, label: `${dayName(activeDay?.label ?? "").split(",")[0]} saja` }] as way (way.all)}
              <button
                type="button"
                role="radio"
                aria-checked={autoAllDays === way.all}
                onclick={() => (autoAllDays = way.all)}
                class="relative isolate h-11 rounded-lg text-sm font-bold transition-colors cursor-pointer {autoAllDays === way.all ? 'text-black' : 'text-zinc-300 hover:text-white'}"
              >
                {way.label}
                <span class="mark bg-white" use:glideMark={{ group: "timetable-auto-days", on: autoAllDays === way.all }} aria-hidden="true"></span>
              </button>
            {/each}
          </div>
        {/if}

        <div class="grid grid-cols-2 gap-3">
          <label class="space-y-2 block text-sm font-bold text-zinc-200">
            Jam mulai
            <input
              type="time"
              bind:value={startTimeStr}
              onchange={() => saveStartTime(eventId, startTimeStr)}
              class="w-full h-11 bg-[#14161b] text-white text-sm px-3.5 rounded-xl border border-white/10 outline-none focus:border-white"
            />
          </label>
          <label class="space-y-2 block text-sm font-bold text-zinc-200">
            Target selesai
            <input
              type="time"
              bind:value={rosterSettings.targetEnd}
              onchange={settingsChanged}
              class="w-full h-11 bg-[#14161b] text-white text-sm px-3.5 rounded-xl border border-white/10 outline-none focus:border-white"
            />
          </label>
        </div>

        <div class="space-y-2">
          <label class="flex items-center gap-3 min-h-11 px-3.5 rounded-xl bg-[#14161b] border border-white/[0.08] hover:border-white/30 transition-colors cursor-pointer text-sm font-semibold text-white">
            <input type="checkbox" bind:checked={autoIncludeIshoma} class="w-4 h-4 accent-amber-500" />
            Istirahat siang {rosterSettings.lunchStart}–{rosterSettings.lunchEnd}
          </label>
          <label class:hidden={!hasFestivalCategories} class="flex items-center gap-3 min-h-11 px-3.5 rounded-xl bg-[#14161b] border border-white/[0.08] hover:border-white/30 transition-colors cursor-pointer text-sm font-semibold text-white">
            <input type="checkbox" bind:checked={autoIncludeFestival} class="w-4 h-4 accent-amber-500" />
            Kelas festival
          </label>
        </div>

        <button type="button" onclick={() => (autoMoreOpen = !autoMoreOpen)} aria-expanded={autoMoreOpen} class="h-10 px-3 -mx-1 rounded-lg flex items-center gap-2 text-sm font-semibold text-zinc-300 hover:text-white cursor-pointer">
          <svg class="w-4 h-4 transition-transform {autoMoreOpen ? 'rotate-180' : ''}" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M19 9l-7 7-7-7" /></svg>
          Pengaturan lain
        </button>
        {#if autoMoreOpen}
          <div transition:slide={{ duration: isCalm() ? 0 : 260 }} class="space-y-4">
            <RosterSettingsFields bind:settings={rosterSettings} dayCount={days.length} onchange={settingsChanged} />
        <!-- Age Groups Checkboxes -->
        <div>
          <div class="flex items-center justify-between mb-1.5">
            <span class="text-xs text-zinc-400">Kelompok umur</span>
            <div class="flex items-center space-x-2 text-sm">
              <button onclick={() => selectAllAgeGroups(true)} class="text-amber-400 hover:underline">Semua</button>
              <span>•</span>
              <button onclick={() => selectAllAgeGroups(false)} class="text-zinc-500 hover:underline">Kosongkan</button>
            </div>
          </div>
          <div class="grid grid-cols-2 gap-1.5">
            {#each ORDERED_GROUPS as grp}
              <label class="flex items-center space-x-2 px-2.5 py-1.5 rounded-lg bg-[#14161b] border border-white/[0.06] text-sm cursor-pointer">
                <input
                  type="checkbox"
                  checked={autoSelectedAgeGroups[grp] !== false}
                  onchange={() => toggleAgeGroup(grp)}
                  class="rounded accent-amber-500"
                />
                <span class="truncate">{grp}</span>
              </label>
            {/each}
          </div>
        </div>
          </div>
        {/if}
      </div>

      <div class="flex items-center justify-end space-x-2 pt-3 border-t border-white/[0.08] shrink-0">
        <button
          onclick={() => (autoScheduleModalOpen = false)}
          class="h-11 px-3.5 bg-white/[0.04] text-zinc-300 hover:text-white text-sm font-semibold rounded-xl border border-white/10"
        >
          Batal
        </button>
        <button
          onclick={executeAutoScheduler}
          disabled={autoWorking}
          class="h-11 px-4 bg-white hover:bg-zinc-200 text-black font-bold text-sm rounded-xl shadow-md transition disabled:opacity-60"
        >
          {autoWorking ? "Menyusun…" : "Susun jadwal"}
        </button>
      </div>
    </div>
  </div>
{/if}

<!-- Sesi Festival Prompt Modal -->
{#if festivalPromptOpen}
  <div class="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/70 backdrop-blur-xs">
    <div class="bg-[#181a20] border border-amber-500/30 rounded-2xl p-6 shadow-2xl max-w-sm w-full">
      <div class="flex items-center justify-between pb-2 border-b border-white/[0.08]">
        <h3 class="text-base font-bold text-white">Tambah sesi festival</h3>
        <button onclick={() => (festivalPromptOpen = false)} class="text-zinc-400 hover:text-white p-1" title="Tutup dialog">
          <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12"/></svg>
        </button>
      </div>

      <div class="my-4 space-y-3">
        <div>
          <label for="fest-title-input" class="block text-xs text-zinc-400 mb-1">Nama sesi</label>
          <input
            id="fest-title-input"
            type="text"
            bind:value={festivalTitleInput}
            class="w-full bg-[#14161b] text-white text-sm px-3 py-2 rounded-xl border border-white/10 outline-none"
          />
        </div>
        <div>
          <label for="fest-ath-input" class="block text-xs text-zinc-400 mb-1">Jumlah atlet festival</label>
          <input
            id="fest-ath-input"
            type="number"
            bind:value={festivalAthletesInput}
            min="1"
            class="w-full bg-[#14161b] text-white text-sm px-3 py-2 rounded-xl border border-white/10 outline-none"
          />
        </div>
      </div>

      <div class="flex items-center justify-end space-x-2">
        <button onclick={() => (festivalPromptOpen = false)} class="h-11 px-3.5 bg-white/[0.04] text-zinc-300 text-sm font-semibold rounded-xl border border-white/10">Batal</button>
        <button onclick={insertFestivalSession} class="h-11 px-4 bg-amber-500 text-black font-bold text-sm rounded-xl shadow-md">Tambah</button>
      </div>
    </div>
  </div>
{/if}

<!-- ISHOMA Prompt Modal -->
{#if ishomaPromptOpen}
  <div class="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/70 backdrop-blur-xs">
    <div class="bg-[#181a20] border border-amber-500/30 rounded-2xl p-6 shadow-2xl max-w-sm w-full">
      <div class="flex items-center justify-between pb-2 border-b border-white/[0.08]">
        <h3 class="text-base font-bold text-white">Tambah istirahat</h3>
        <button onclick={() => (ishomaPromptOpen = false)} class="text-zinc-400 hover:text-white p-1" title="Tutup dialog">
          <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12"/></svg>
        </button>
      </div>
      <div class="my-4 space-y-3">
        <div>
          <label for="ishoma-time-input" class="block text-xs text-zinc-400 mb-1">Jam</label>
          <input
            id="ishoma-time-input"
            type="text"
            bind:value={ishomaTimeInput}
            class="w-full bg-[#14161b] text-white text-sm px-3 py-2 rounded-xl border border-white/10 outline-none"
          />
        </div>
        <div>
          <label for="ishoma-title-input" class="block text-xs text-zinc-400 mb-1">Nama istirahat</label>
          <input
            id="ishoma-title-input"
            type="text"
            bind:value={ishomaTitleInput}
            class="w-full bg-[#14161b] text-white text-sm px-3 py-2 rounded-xl border border-white/10 outline-none"
          />
        </div>
      </div>
      <div class="flex items-center justify-end space-x-2">
        <button onclick={() => (ishomaPromptOpen = false)} class="h-11 px-3.5 bg-white/[0.04] text-zinc-300 text-sm font-semibold rounded-xl border border-white/10">Batal</button>
        <button onclick={insertIshomaSession} class="h-11 px-4 bg-amber-500 text-black font-bold text-sm rounded-xl shadow-md">Tambah</button>
      </div>
    </div>
  </div>
{/if}

{:else}
{#snippet landscapePaper(content: Snippet)}
  <div class="roster-paper is-landscape">{@render content()}</div>
{/snippet}
{#snippet portraitPaper(content: Snippet)}
  <div class="roster-paper">{@render content()}</div>
{/snippet}
<!-- Roster on paper: preview and print -->
  <div class="print-overlay-wrapper fixed inset-0 z-50 bg-[#111215] flex flex-col overflow-y-auto p-6 select-text text-black">
    <!-- Screen-Only Toolbar -->
    <div class="no-print mb-4 pb-3 border-b border-white/10 flex flex-wrap items-center justify-between gap-3 text-zinc-200 mx-auto w-full max-w-[297mm]">
      <div class="grid grid-cols-2 p-1 rounded-xl bg-[#0c0d10] border border-white/[0.12]" role="radiogroup" aria-label="Bentuk roster">
        {#each [{ mode: "master", label: "Cetak roster" }, { mode: "tatami", label: "Cetak roster per tatami" }] as const as kind (kind.mode)}
          <button
            type="button"
            role="radio"
            aria-checked={printMode === kind.mode}
            onclick={() => (printMode = kind.mode)}
            class="h-9 px-4 rounded-lg text-sm font-bold cursor-pointer {printMode === kind.mode ? 'bg-white text-black' : 'text-zinc-100 hover:bg-white/10'}">{kind.label}</button
          >
        {/each}
      </div>
      <div class="flex items-center gap-2">
        <button type="button" onclick={() => (printMode = "none")} class="h-10 px-4 bg-white/[0.06] hover:bg-white/[0.12] text-zinc-100 border border-white/[0.14] font-semibold text-sm rounded-xl cursor-pointer transition">Tutup</button>
        <button
          type="button"
          onclick={triggerPrint}
          disabled={printProblems.length > 0 && !printAnyway}
          class="h-10 px-4 bg-white text-black hover:bg-zinc-200 font-bold text-sm rounded-xl shadow-md cursor-pointer transition disabled:opacity-40 disabled:cursor-not-allowed">Cetak / Simpan PDF</button
        >
      </div>
    </div>

    {#if printProblems.length > 0}
      <div class="no-print mb-4 px-4 py-3 rounded-xl bg-rose-500/10 border border-rose-500/50 text-sm text-rose-50 mx-auto w-full max-w-[297mm]" role="alert">
        <strong class="block font-bold">Roster belum lolos {printProblems.length} dari {printReport.checks.length} pemeriksaan.</strong>
        <ul class="mt-1.5 space-y-1.5">
          {#each printProblems as check}
            <li>
              <span class="font-semibold">{check.name}</span>
              <ul class="list-disc pl-5">
                {#each check.problems.slice(0, 4) as problem}<li>{problem}</li>{/each}
                {#if check.problems.length > 4}<li>dan {check.problems.length - 4} lagi</li>{/if}
              </ul>
            </li>
          {/each}
        </ul>
        <div class="mt-3 flex flex-wrap items-center gap-4">
          <button
            type="button"
            onclick={() => {
              printMode = "none";
              openAutoScheduleModal();
            }}
            class="h-9 px-3.5 rounded-lg bg-white text-black font-bold cursor-pointer">Susun ulang</button
          >
          <label class="flex items-center gap-2 font-semibold cursor-pointer">
            <input type="checkbox" bind:checked={printAnyway} class="w-4 h-4 accent-rose-500" />
            Tetap cetak sebagai draf
          </label>
        </div>
      </div>
    {/if}

    {#if printWarnings.length + printOverload.length > 0}
      <div class="no-print mb-4 px-4 py-3 rounded-xl bg-amber-500/10 border border-amber-500/40 text-sm text-amber-50 mx-auto w-full max-w-[297mm]" role="status">
        <ul class="list-disc pl-5 space-y-0.5">
          {#each printOverload as text}<li>{text}</li>{/each}
          {#each printWarnings as w}<li>{w.text}</li>{/each}
        </ul>
      </div>
    {/if}

    {#if printMode === "tatami"}
      <TatamiRosterSheet days={printSchedules} merged={mergedNames} timezone={rosterSettings.timezoneLabel} {eventName} {kopNama} {kopLogo} draft={printProblems.length > 0} frame={portraitPaper} bind:el={printEl} />
    {:else}
      <RosterSheet
        days={printSchedules}
        notPlayed={notPlayedList}
        waiting={waitingList}
        merged={mergedNames}
        timezone={rosterSettings.timezoneLabel}
        {eventName}
        {kopNama}
        {kopAlamat}
        {kopKontak}
        {kopLogo}
        draft={printProblems.length > 0}
        frame={landscapePaper}
        bind:el={printEl}
      />
    {/if}
  </div>
{/if}

<!-- Conflict Details Modal -->
{#if conflictModalOpen && conflictModalItems.length > 0}
  <div
    class="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/70 backdrop-blur-xs"
    role="presentation"
    onclick={(e) => { if (e.target === e.currentTarget) conflictModalOpen = false; }}
  >
    <div
      class="bg-[#181a20] border border-rose-500/30 rounded-2xl p-6 shadow-2xl w-full max-w-lg"
      role="dialog"
      aria-modal="true"
      aria-labelledby="conflict-modal-title"
    >
      <div class="flex items-center justify-between pb-3 border-b border-white/[0.08]">
        <div class="flex items-center space-x-2">
          <svg class="w-5 h-5 text-rose-400 shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor">
            <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M12 9v2m0 4h.01m-6.938 4h13.856c1.54 0 2.502-1.667 1.732-3L13.732 4c-.77-1.333-2.694-1.333-3.464 0L3.34 16c-.77 1.333.192 3 1.732 3z"/>
          </svg>
          <h3 id="conflict-modal-title" class="text-base font-bold text-white tracking-tight">
            {conflictModalTitle} ({conflictModalItems.length})
          </h3>
        </div>
        <button onclick={() => (conflictModalOpen = false)} class="text-zinc-400 hover:text-white p-1 cursor-pointer" title="Tutup dialog" aria-label="Tutup dialog">
          <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12"/></svg>
        </button>
      </div>

      <div class="my-4 space-y-2.5 max-h-80 overflow-y-auto scrollbar-thin">
        {#each conflictModalItems as conf}
          <div class="p-3 rounded-xl bg-rose-500/[0.06] border border-rose-500/20 text-sm">
            <div class="font-bold text-rose-300 text-sm">{conf.athleteName}</div>
            <div class="mt-2 space-y-1.5 text-zinc-300">
              <div class="flex items-center justify-between gap-2">
                <span class="text-zinc-400 shrink-0">
                  Tatami {conf.tatami1Number}{#if conf.time1} <span class="text-xs text-rose-200/80">({conf.time1})</span>{/if}:
                </span>
                <span class="font-semibold text-white text-right">{conf.category1Name}</span>
              </div>
              <div class="flex items-center justify-between gap-2">
                <span class="text-zinc-400 shrink-0">
                  Tatami {conf.tatami2Number}{#if conf.time2} <span class="text-xs text-rose-200/80">({conf.time2})</span>{/if}:
                </span>
                <span class="font-semibold text-white text-right">{conf.category2Name}</span>
              </div>
            </div>
          </div>
        {/each}
      </div>

      <div class="flex justify-end pt-2">
        <button onclick={() => (conflictModalOpen = false)} class="h-11 px-4 bg-white text-black font-bold text-sm rounded-xl hover:bg-zinc-200 transition cursor-pointer">
          Tutup
        </button>
      </div>
    </div>
  </div>
{/if}

<!-- Explicit Bulletproof Confirmation Modal (Zero Premature Execution) -->
{#if showConfirmModal}
  <div
    class="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/75 backdrop-blur-xs select-none"
    onclick={(e) => {
      if (e.target === e.currentTarget && !isConfirmLoading) closeConfirmModal();
    }}
    onkeydown={(e) => {
      if (e.key === "Escape" && !isConfirmLoading) closeConfirmModal();
    }}
    role="dialog"
    aria-modal="true"
    tabindex="-1"
  >
    <div
      class="bg-[#181a20] border border-white/10 rounded-2xl p-6 shadow-2xl max-w-md w-full relative text-zinc-200"
    >
      <div class="flex items-start space-x-3.5">
        <div
          class="w-10 h-10 rounded-xl flex items-center justify-center shrink-0 {confirmModalConfig.isDestructive
            ? 'bg-rose-500/15 text-rose-400 border border-rose-500/25'
            : 'bg-amber-500/15 text-amber-400 border border-amber-500/25'}"
        >
          {#if confirmModalConfig.isDestructive}
            <svg class="w-5 h-5" fill="none" viewBox="0 0 24 24" stroke="currentColor">
              <path
                stroke-linecap="round"
                stroke-linejoin="round"
                stroke-width="2"
                d="M19 7l-.867 12.142A2 2 0 0116.138 21H7.862a2 2 0 01-1.995-1.858L5 7m5 4v6m4-6v6m1-10V4a1 1 0 00-1-1h-4a1 1 0 00-1 1v3M4 7h16"
              />
            </svg>
          {:else}
            <svg class="w-5 h-5" fill="none" viewBox="0 0 24 24" stroke="currentColor">
              <path
                stroke-linecap="round"
                stroke-linejoin="round"
                stroke-width="2"
                d="M12 9v2m0 4h.01m-6.938 4h13.856c1.54 0 2.502-1.667 1.732-3L13.732 4c-.77-1.333-2.694-1.333-3.464 0L3.34 16c-.77 1.333.192 3 1.732 3z"
              />
            </svg>
          {/if}
        </div>

        <div class="flex-1 min-w-0">
          <h3 class="text-base font-bold text-white tracking-tight">
            {confirmModalConfig.title}
          </h3>
          <p class="text-sm text-zinc-300 mt-1.5 leading-relaxed break-words whitespace-pre-line">
            {confirmModalConfig.message}
          </p>
        </div>
      </div>

      <div class="flex items-center justify-end space-x-2.5 mt-6 pt-4 border-t border-white/[0.08]">
        <button
          type="button"
          onclick={closeConfirmModal}
          disabled={isConfirmLoading}
          class="h-11 px-4 bg-white/[0.06] hover:bg-white/[0.1] text-zinc-300 font-semibold text-sm rounded-xl border border-white/[0.1] transition-all disabled:opacity-50 cursor-pointer"
        >
          Batal
        </button>

        <button
          type="button"
          onclick={handleExecuteConfirmedAction}
          disabled={isConfirmLoading}
          class="h-11 px-4 {confirmModalConfig.isDestructive
            ? 'bg-rose-600 hover:bg-rose-500 text-white'
            : 'bg-white text-black hover:bg-zinc-200'} font-bold text-sm rounded-xl shadow-md transition-all flex items-center space-x-1.5 disabled:opacity-50 cursor-pointer"
        >
          {#if isConfirmLoading}
            <span class="w-3.5 h-3.5 border-2 border-current border-t-transparent rounded-full animate-spin"></span>
            <span>Memproses...</span>
          {:else}
            <span>{confirmModalConfig.confirmText}</span>
          {/if}
        </button>
      </div>
    </div>
  </div>
{/if}

<style>
  /* What a click on the card does; its place is kept free so nothing shifts. */
  .pick-hint {
    opacity: 0;
    translate: 6px 0;
    transition:
      opacity 100ms,
      translate 180ms cubic-bezier(0.3, 1.6, 0.5, 1);
  }
  :global([data-card]):is(:hover, :focus-within) .pick-hint {
    opacity: 1;
    translate: 0 0;
  }

  /* One A4 page with the 6 mm print margin, so the preview matches the printed page. */
  .roster-paper {
    width: 210mm;
    height: 297mm;
    padding: 6mm;
    margin: 0 auto 24px;
    box-sizing: border-box;
    background: #ffffff;
    color: #0f172a;
    box-shadow: 0 10px 25px -5px rgba(0, 0, 0, 0.45);
    flex-shrink: 0;
  }
  .roster-paper.is-landscape {
    width: 297mm;
    height: 210mm;
  }

  /* PRINT ENGINE (@media print) */
  @media print {
    @page {
      size: A4 landscape;
      margin: 0;
    }

    @page roster-portrait {
      size: A4 portrait;
      margin: 0;
    }

    *, *::before, *::after {
      box-shadow: none !important;
      text-shadow: none !important;
    }

    :global(html), :global(body) {
      width: 100% !important;
      max-width: 100% !important;
      height: auto !important;
      min-height: auto !important;
      overflow: visible !important;
      position: static !important;
      background: #ffffff !important;
      color: #0f172a !important;
      margin: 0 !important;
      padding: 0 !important;
      -webkit-print-color-adjust: exact !important;
      print-color-adjust: exact !important;
    }

    :global(.app-shell),
    :global(.workspace-column),
    :global(.main-content),
    :global(main) {
      overflow: visible !important;
      height: auto !important;
      position: static !important;
      width: 100% !important;
      max-width: 100% !important;
      margin: 0 !important;
      padding: 0 !important;
      background: transparent !important;
    }

    .no-print {
      display: none !important;
    }

    .print-overlay-wrapper {
      position: static !important;
      overflow: visible !important;
      height: auto !important;
      width: 100% !important;
      max-width: 100% !important;
      background: #ffffff !important;
      padding: 0 !important;
      margin: 0 !important;
      display: block !important;
      border: none !important;
    }

    /* a hair less than the 285 mm (landscape 198 mm) between the margins, or a blank page follows */
    .roster-paper {
      width: 100% !important;
      height: auto !important;
      min-height: 0 !important;
      padding: 0 !important;
      margin: 0 !important;
      break-after: page;
      page-break-after: always;
    }
    .roster-paper.is-landscape {
      height: 197.4mm !important;
      overflow: hidden !important;
    }
    .roster-paper:last-of-type {
      break-after: auto;
      page-break-after: auto;
    }
  }
</style>
