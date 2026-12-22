<script lang="ts">
  import { cellDisplayName, missingSplitParts, splitPartShare, SPLIT_PART_LABEL, MIN_SPLIT_ENTRIES } from "$lib/timetable_split";
  import { onMount } from "svelte";
  import { registerUnsavedGuard } from "$lib/unsavedGuard.svelte";
  import { invoke } from "$lib/api_client";
  import { printWithOrientation } from "$lib/print_helper";
  import RosterSheet from "$lib/components/RosterSheet.svelte";
  import {
    AUTO_SORT_MODES,
    computeColumnTimes,
    customTextAthletes,
    customTextMatches,
    customTextMinutes,
    festivalSessionText,
    formatMinutesToTime,
    getAgeGroupRank,
    isFestivalText,
    isJedaText,
    parseTimeToMinutes,
    rowConflicts,
    runAutoSchedule,
    textCell,
    type AutoSortMode,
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
    onShowToast?: (msg: string) => void;
    onOpenCategoryBagan?: (categoryId: number, categoryName: string) => void;
  }

  let { eventId, eventName, onShowToast, onOpenCategoryBagan }: Props = $props();

  // --- Main Data State ---
  let isLoading = $state(true);
  let isSaving = $state(false);
  let isDirty = $state(false);
  /** Open header dropdown (Atur Jadwal, + Sesi). */
  let openMenu = $state<"atur" | "sesi" | null>(null);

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
        notify("Seluruh jadwal pertandingan berhasil di-reset!");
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
        markDirty();
        notify("Hari berhasil dihapus dan urutan hari diperbarui. Klik Simpan untuk menerapkan.");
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
          markDirty();
          notify("Tatami berhasil dihapus.");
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
          notify(`Jadwal pada ${activeDay.label} telah dikosongkan.`);
        }
        showConfirmModal = false;
      } else if (confirmModalConfig.action === "discard_changes") {
        showConfirmModal = false;
        moveSource = null;
        placeSource = null;
        autoResultBanner = null;
        backupDaysForUndo = null;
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
  let startTimeStr = $state("08:30");

  // --- Category Pool Sidebar State ---
  let isSidebarOpen = $state(true);
  let poolSearch = $state("");
  let poolGroupFilter = $state("ALL"); // 'ALL' | 'TOURNAMENT' | 'FESTIVAL' | or Age Group

  // --- Auto-Jadwal Cerdas State ---
  let autoScheduleModalOpen = $state(false);
  let autoIncludeFestival = $state(true);
  let autoFestivalDur = $state(45); // in minutes
  let autoIncludeIshoma = $state(true);
  let autoOverwriteExisting = $state(true);
  let autoSortMode = $state<AutoSortMode>("kata_then_kumite");
  let autoEqualMatches = $state(true);
  let autoPreventConflicts = $state(true);
  let autoSelectedAgeGroups = $state<Record<string, boolean>>({});
  let autoResultBanner = $state<{ title: string; summary: string } | null>(null);
  let backupDaysForUndo = $state<EnrichedTimetableDay[] | null>(null);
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
  let printMode = $state<"none" | "simple_roster">("none");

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

  function markDirty() {
    isDirty = true;
  }

  // --- Data Loading ---
  async function loadTimetable() {
    if (!eventId) return;
    isLoading = true;
    try {
      const data = await invoke<TimetableEditorData>("get_timetable_editor_data", { eventId });
      tatamis = data.tatamis;
      days = data.days;
      festivalSession = data.festival_session ?? null;
      // In the roster format festival is one session per tatami, never single categories.
      categories = festivalSession ? data.categories.filter((c) => !c.is_festival) : data.categories;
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
    } catch (err: any) {
      console.error("Gagal memuat jadwal:", err);
      notify(`Gagal memuat jadwal: ${err}`);
    } finally {
      isLoading = false;
    }
  }

  // --- Derived Calculations ---
  let activeDay = $derived(days[activeDayIndex] || null);

  let totalSlotsCount = $derived.by(() => {
    return days.reduce((sum, d) => sum + d.rows.filter((r) => r.row_type === "slot").length, 0);
  });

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

  function isFestivalSessionCell(c: EnrichedTimetableCell | undefined | null): boolean {
    return !!c && !c.nomor_tanding_id && isFestivalText(c.custom_text);
  }

  /** Cells of the roster-format FESTIVAL session, one per tatami (empty where the roster has none). */
  function buildFestivalSessionCells(): EnrichedTimetableCell[] {
    return tatamis.map((t) => {
      const plan = festivalSession?.find((f) => f.tatami_id === t.id);
      const tNumber = t.tatami_number ?? 1;
      if (!plan) return { ...textCell(t.id, tNumber, ""), custom_text: "" };
      return textCell(t.id, tNumber, festivalSessionText(plan.athletes, plan.matches, plan.est_minutes));
    });
  }

  /** A FESTIVAL session already exists on another day (the roster runs once). */
  let festivalSessionOnOtherDay = $derived(
    days.some((d, i) => i !== activeDayIndex && d.rows.some((r) => r.cells.some(isFestivalSessionCell)))
  );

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
      } else if (poolGroupFilter === "UNASSIGNED") {
        matchGroup = !fullyScheduled;
      } else if (poolGroupFilter === "ASSIGNED") {
        matchGroup = fullyScheduled;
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

      return matchSearch && matchGroup;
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
      timelines[+tid] = { totalMatches: c.matches, totalAthletes: c.athletes, finishTime: formatMinutesToTime(c.finish) };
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

  // "Roster 1 halaman": the sheet has the exact A4-portrait content box used in print, and
  // the roster is shrunk (CSS zoom) when it is taller than one page.
  let rosterPageEl = $state<HTMLDivElement | null>(null);
  let rosterFitZoom = $state(1);
  /** A short roster prints on A4 landscape; one that does not fit there at full size goes portrait. */
  let rosterLandscape = $state(true);

  $effect(() => {
    const el = rosterPageEl;
    if (printMode !== "simple_roster" || !el) return;
    void rosterDays.map((d) => d.rows.length).join(",");
    void tatamis.length;
    // 1. try landscape at full size; 2. too tall -> portrait, shrunk if still needed
    rosterFitZoom = 1;
    rosterLandscape = true;
    let frame = requestAnimationFrame(() => {
      if (el.scrollHeight <= el.clientHeight + 1) return;
      rosterLandscape = false;
      frame = requestAnimationFrame(() => {
        const need = el.scrollHeight;
        const have = el.clientHeight;
        rosterFitZoom = need > have + 1 ? Math.max(0.3, have / need) : 1;
      });
    });
    return () => cancelAnimationFrame(frame);
  });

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

  function executeAutoScheduler() {
    if (!activeDay) return;
    if (tatamis.length === 0) {
      notify("Tidak ada tatami aktif untuk event ini.");
      autoScheduleModalOpen = false;
      return;
    }

    const assignedOnOtherDays = new Set<number>();
    days.forEach((d, dIdx) => {
      if (dIdx === activeDayIndex) return;
      d.rows.forEach((r) => r.cells.forEach((c) => c.nomor_tanding_id && assignedOnOtherDays.add(c.nomor_tanding_id)));
    });

    const result = runAutoSchedule(
      {
        dayId: activeDay.id,
        categories: $state.snapshot(categories) as TimetableCategoryOption[],
        tatamis: tatamis.map((t) => ({ id: t.id, tatami_number: t.tatami_number })),
        dayRows: $state.snapshot(activeDay.rows) as EnrichedTimetableRow[],
        assignedOnOtherDays,
        ntAthletes: $state.snapshot(ntAthletesMap),
      },
      {
        startMin: parseTimeToMinutes(startTimeStr),
        sortMode: autoSortMode,
        includeFestival: autoIncludeFestival,
        festivalSessionMinutes: autoFestivalDur,
        festivalSession: festivalSession
          ? festivalSession.map((f) => ({
              tatamiId: f.tatami_id,
              text: festivalSessionText(f.athletes, f.matches, f.est_minutes),
              minutes: f.est_minutes,
            }))
          : null,
        festivalSessionElsewhere: festivalSessionOnOtherDay,
        includeLunch: autoIncludeIshoma,
        balanceFinish: autoEqualMatches,
        preventClashes: autoPreventConflicts,
        rebuildDay: autoOverwriteExisting,
        isAgeGroupSelected: (c) => {
          const grp = ORDERED_GROUPS[getAgeGroupRank(c.age_group, c.nama)] || "Lainnya";
          return autoSelectedAgeGroups[grp] !== false && autoSelectedAgeGroups[c.age_group] !== false;
        },
      }
    );

    if (result.scheduled === 0 && !result.festivalSessionAdded) {
      const empty = result.skippedEmpty.length > 0 ? ` (${result.skippedEmpty.length} kategori tanpa atlet dilewati)` : "";
      notify(`Tidak ada kategori yang bisa dijadwalkan otomatis${empty}.`);
      autoScheduleModalOpen = false;
      return;
    }

    backupDaysForUndo = $state.snapshot(days) as EnrichedTimetableDay[];
    activeDay.rows = result.rows;
    markDirty();
    autoScheduleModalOpen = false;

    const parts = [`${result.scheduled} kategori`, `${result.clashes.length} bentrok atlet`];
    if (result.festivalSessionAdded) parts.unshift("sesi FESTIVAL");
    if (result.skippedEmpty.length > 0) parts.push(`${result.skippedEmpty.length} kategori tanpa atlet dilewati`);
    autoResultBanner = {
      title: `Auto-jadwal diterapkan: ${parts.join(" • ")}`,
      summary: result.perTatami
        .map((t) => `Tatami ${t.tatamiNumber}: ${t.matches} partai, selesai ${formatMinutesToTime(t.finish)}`)
        .join(" • "),
    };
    notify(`Auto-jadwal selesai: ${result.scheduled} kategori, ${result.clashes.length} bentrok.`);
  }

  function undoLastAutoSchedule() {
    if (backupDaysForUndo) {
      days = backupDaysForUndo;
      backupDaysForUndo = null;
      autoResultBanner = null;
      markDirty();
      notify("Auto-jadwal berhasil diurungkan.");
    }
  }

  // --- Quick Session Prompts ---
  function openFestivalSessionPrompt() {
    if (!festivalSession) {
      festivalPromptOpen = true;
      return;
    }
    if (!activeDay) return;
    if (activeDay.rows.some((r) => r.cells.some(isFestivalSessionCell)) || festivalSessionOnOtherDay) {
      notify("Sesi FESTIVAL sudah ada di jadwal.");
      return;
    }
    activeDay.rows = [
      ...activeDay.rows,
      {
        id: 0,
        day_id: activeDay.id,
        order: activeDay.rows.length,
        row_type: "slot",
        time_label: "",
        label_text: "",
        cells: buildFestivalSessionCells(),
        conflicts: [],
      },
    ];
    markDirty();
    notify("Sesi FESTIVAL ditambahkan di semua tatami (sesuai roster festival).");
  }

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
    notify("Sesi Festival serentak berhasil ditambahkan.");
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
    notify("Sesi ISHOMA serentak berhasil ditambahkan.");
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

      markDirty();
      notify(`Tatami ${nextNum} berhasil ditambahkan`);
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
      message: `Apakah Anda yakin ingin menghapus Tatami ${t?.tatami_number}? Seluruh jadwal kategori pada tatami ini akan dilepas dan dikembalikan ke status belum terjadwal di Pool Kategori.`,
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
      notify(`Hari ${dayNum} berhasil ditambahkan`);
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
      title: `Hapus ${activeDay.label}`,
      message: `Apakah Anda yakin ingin menghapus ${activeDay.label}? Semua sesi pertandingan pada hari ini akan dihapus dan urutan hari berikutnya akan otomatis diurutkan ulang mulai dari Day 1.`,
      confirmText: "Hapus Hari",
      isDestructive: true,
      dayId: activeDay.id,
    });
  }

  function promptDiscardChanges() {
    openConfirmModal({
      action: "discard_changes",
      title: "Batalkan Perubahan",
      message: "Buang semua perubahan jadwal yang belum disimpan dan muat ulang jadwal terakhir yang tersimpan?",
      confirmText: "Buang Perubahan",
      isDestructive: true,
    });
  }

  function promptClearDaySlots() {
    if (!activeDay) return;
    openConfirmModal({
      action: "clear_day",
      title: `Kosongkan ${activeDay.label}`,
      message: `Kosongkan semua sesi kategori pada ${activeDay.label}? Nomor tanding akan kembali ke status belum terjadwal di Pool Kategori.`,
      confirmText: "Kosongkan Sesi",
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
    notify(`${cat.nama}${partLabel} ditempatkan di Tatami ${tNum}, sesi #${sesiNum}.`);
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
    notify(`${src.cat.nama}${partLabel} ditempatkan di Tatami ${tNum}, sesi #${sesiNum}.`);
  }

  // --- Move / swap mode (supports same-day AND cross-day moves/swaps) ---
  let moveSource = $state<{ dayIndex: number; rowIdx: number; tatamiId: number; name: string; dayLabel: string } | null>(null);

  function startMove(rowIdx: number, tatamiId: number) {
    const cell = activeDay?.rows[rowIdx]?.cells.find((c) => c.tatami_id === tatamiId);
    if (!cellHasContent(cell) || !activeDay) return;
    placeSource = null;
    moveSource = {
      dayIndex: activeDayIndex,
      rowIdx,
      tatamiId,
      name: cell!.nomor_tanding_id ? cellDisplayName(cell!) : cell!.custom_text || "Kategori",
      dayLabel: activeDay.label,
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
    const daySuffix = res.crossDay ? ` (${activeDay.label})` : "";
    notify(
      res.swapped
        ? `Ditukar dengan isi Tatami ${tNum}, sesi #${sesiNum}${daySuffix}.`
        : `Dipindah ke Tatami ${tNum}, sesi #${sesiNum}${daySuffix}.`
    );
  }

  function handleEditorKeydown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      if (showConfirmModal && !isConfirmLoading) {
        closeConfirmModal();
        e.preventDefault();
      } else if (printMode !== "none") {
        printMode = "none";
        e.preventDefault();
      } else if (openMenu) {
        openMenu = null;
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
  }

  /** Opens conflict modal for one specific slot row. */
  function openRowConflictModal(row: EnrichedTimetableRow, rIdx: number) {
    const sesiNum = activeDaySessionNumbers[rIdx] || rIdx + 1;
    conflictModalTitle = `Bentrok Jadwal Atlet • Sesi #${sesiNum}`;
    const dayConflicts = liveConflictsByDay[activeDayIndex] || [];
    conflictModalItems = row.conflicts.map((c) => {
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
        conflictModalTitle = `Bentrok Jadwal Atlet • ${days[idx].label}`;
        conflictModalItems = list;
        conflictModalOpen = true;
        return;
      }
    }
  }

  function showUnscheduled() {
    isSidebarOpen = true;
    poolGroupFilter = "UNASSIGNED";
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
      notify("Jadwal tersimpan.");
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
        "Apakah Anda yakin ingin me-reset seluruh jadwal pertandingan? Semua sesi dan baris di semua hari akan dikosongkan secara permanen, dan semua nomor tanding akan kembali ke status belum terjadwal di Pool Kategori.",
      confirmText: "Reset Seluruh Jadwal",
      isDestructive: true,
    });
  }

  // Trigger browser print for "Roster 1 halaman"
  function triggerPrint() {
    const prevTitle = document.title;
    const name = (eventName || "").replace(/[\\/:*?"<>|]+/g, " ").replace(/\s+/g, " ").trim();
    document.title = `ROSTER JADWAL ${name}`.trim();
    const restore = () => {
      document.title = prevTitle;
      window.removeEventListener("afterprint", restore);
    };
    window.addEventListener("afterprint", restore);
    printWithOrientation(rosterLandscape ? "landscape" : "portrait", "6mm");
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
  <div class="flex items-center justify-between gap-3 pb-4 border-b border-white/[0.08] shrink-0">
    <div class="flex items-center gap-2.5 min-w-0">
      <h2 class="text-xl font-black text-white tracking-tight uppercase whitespace-nowrap">
        Jadwal Pertandingan
      </h2>
      <span class="px-2 py-0.5 rounded text-[11px] font-mono font-bold bg-white/[0.06] text-zinc-300 border border-white/[0.1] whitespace-nowrap">
        {days.length} hari · {totalSlotsCount} sesi
      </span>
      {#if isDirty}
        <span class="inline-flex items-center gap-1.5 px-2 py-0.5 rounded text-xs font-semibold bg-amber-500/15 text-amber-300 border border-amber-500/35 whitespace-nowrap" role="status">
          <span class="w-1.5 h-1.5 rounded-full bg-amber-400" aria-hidden="true"></span>
          Belum disimpan
        </span>
      {/if}
    </div>

    <div class="flex items-center gap-2 shrink-0">
      {#if openMenu}
        <!-- Click outside closes the open menu -->
        <div class="fixed inset-0 z-30" onclick={() => (openMenu = null)} aria-hidden="true"></div>
      {/if}

      <!-- Direct 1-click Cetak Roster button (replaced 1-item dropdown) -->
      <button
        type="button"
        onclick={() => { openMenu = null; printMode = "simple_roster"; }}
        class="h-9 px-3.5 bg-white/[0.04] hover:bg-white/[0.08] text-zinc-200 hover:text-white font-semibold text-xs rounded-xl border border-white/[0.1] transition flex items-center gap-1.5 cursor-pointer"
        title="Pratinjau & cetak roster jadwal 1 halaman"
      >
        <svg class="w-3.5 h-3.5 text-zinc-400" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M17 17h2a2 2 0 002-2v-4a2 2 0 00-2-2H5a2 2 0 00-2 2v4a2 2 0 002 2h2m2 4h6a2 2 0 002-2v-4H7v4a2 2 0 002 2zm8-12V5a2 2 0 00-2-2H9a2 2 0 00-2 2v4h10z"/></svg>
        <span>Cetak Roster</span>
      </button>

      <!-- Atur Jadwal -->
      <div class="relative">
        <button
          onclick={() => (openMenu = openMenu === "atur" ? null : "atur")}
          class="h-9 px-3.5 bg-white/[0.04] hover:bg-white/[0.08] text-zinc-200 hover:text-white font-semibold text-xs rounded-xl border border-white/[0.1] transition flex items-center gap-1.5 {openMenu === 'atur' ? 'relative z-40' : ''}"
          aria-haspopup="menu"
          aria-expanded={openMenu === "atur"}
        >
          <svg class="w-3.5 h-3.5 text-amber-400" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2.5" d="M13 10V3L4 14h7v7l9-11h-7z"/></svg>
          <span>Atur Jadwal</span>
          <svg class="w-3 h-3 text-zinc-500" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M19 9l-7 7-7-7" /></svg>
        </button>
        {#if openMenu === "atur"}
          <div class="absolute right-0 mt-2 w-60 bg-[#181a20] border border-white/10 rounded-xl shadow-2xl py-1.5 z-40" role="menu">
            <button role="menuitem" class="w-full px-3.5 py-2 text-left text-xs font-semibold text-zinc-300 hover:text-white hover:bg-white/[0.06] transition flex items-center gap-2 disabled:opacity-40 disabled:pointer-events-none" onclick={() => { openMenu = null; openAutoScheduleModal(); }}>
              <svg class="w-3.5 h-3.5 text-amber-400" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2.5" d="M13 10V3L4 14h7v7l9-11h-7z"/></svg>
              <span>Auto-Jadwal…</span>
            </button>
            <div class="my-1 border-t border-white/[0.08]"></div>
            <button role="menuitem" class="w-full px-3.5 py-2 text-left text-xs font-semibold text-zinc-300 hover:text-white hover:bg-white/[0.06] transition flex items-center gap-2 disabled:opacity-40 disabled:pointer-events-none" disabled={!activeDay} onclick={() => { openMenu = null; promptClearDaySlots(); }}>
              Kosongkan {activeDay?.label ?? "hari ini"}
            </button>
            <button
              role="menuitem"
              class="w-full px-3.5 py-2 text-left text-xs font-semibold text-rose-400 hover:text-rose-200 hover:bg-rose-500/10 transition flex items-center gap-2"
              onclick={() => { openMenu = null; promptResetAllTimetable(); }}
            >
              Reset seluruh jadwal
            </button>
          </div>
        {/if}
      </div>

      {#if isDirty}
        <button onclick={promptDiscardChanges} disabled={isSaving} class="h-9 px-3.5 bg-white/[0.04] hover:bg-white/[0.08] text-zinc-200 hover:text-white font-semibold text-xs rounded-xl border border-white/[0.1] transition flex items-center gap-1.5 disabled:opacity-50">
          Batalkan
        </button>
      {/if}

      <button
        onclick={handleSaveTimetable}
        disabled={isSaving || !isDirty}
        title="Simpan (Ctrl+S)"
        class="h-9 px-4 bg-white text-black hover:bg-zinc-200 font-bold text-xs rounded-xl shadow-md transition active:scale-95 flex items-center gap-1.5 disabled:opacity-40 disabled:active:scale-100 disabled:hover:bg-white"
      >
        {#if isSaving}
          <span class="w-3.5 h-3.5 border-2 border-black border-t-transparent rounded-full animate-spin"></span>
          <span>Menyimpan...</span>
        {:else}
          <svg class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor">
            <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2.5" d="M5 13l4 4L19 7" />
          </svg>
          <span>Simpan</span>
        {/if}
      </button>
    </div>
  </div>

  <!-- Auto-Schedule Result Banner with Undo -->
  {#if autoResultBanner}
    <div class="my-3 px-4 py-2.5 bg-emerald-500/10 border border-emerald-500/30 rounded-xl flex items-center justify-between text-xs shrink-0 animate-in fade-in">
      <div class="flex items-center space-x-2.5">
        <svg class="w-4 h-4 text-emerald-400 shrink-0" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M5 13l4 4L19 7"/></svg>
        <div>
          <strong class="text-emerald-300 font-bold">{autoResultBanner.title}</strong>
          <p class="text-[11px] text-zinc-400 font-mono mt-0.5">{autoResultBanner.summary}</p>
        </div>
      </div>
      <div class="flex items-center space-x-2">
        <button
          onclick={undoLastAutoSchedule}
          class="px-2.5 py-1 bg-white/[0.06] hover:bg-white/[0.12] text-zinc-200 rounded-lg font-semibold text-[11px] border border-white/10"
        >
          Urungkan (Undo)
        </button>
        <button
          onclick={() => (autoResultBanner = null)}
          class="p-1 text-zinc-500 hover:text-white"
          title="Tutup banner"
        >
          <svg class="w-3.5 h-3.5" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12"/></svg>
        </button>
      </div>
    </div>
  {/if}

  <!-- Compact stats strip (one line, leaves the height to the grid) -->
  <div class="flex flex-wrap items-center gap-x-5 gap-y-1.5 my-3 px-3.5 py-2 bg-[#181a20] border border-white/[0.08] rounded-xl shrink-0 text-xs min-h-9">
    {#if isLoading}
      <span class="text-zinc-500 font-mono text-[11px]">Memuat ringkasan…</span>
    {:else}
    <span class="text-zinc-400">Sesi <strong class="font-mono tabular-nums text-white">{totalSlotsCount}</strong></span>
    <span class="text-zinc-400">Tatami <strong class="font-mono tabular-nums text-white">{tatamis.length}</strong></span>
    <span class="text-zinc-400">
      Pertandingan <strong class="font-mono tabular-nums text-white">{summary.finished_matches}</strong><span class="font-mono tabular-nums text-zinc-500">/{summary.total_matches}</span>
      <span class="ml-1 font-mono tabular-nums text-emerald-400">{summary.overall_pct}%</span>
    </span>
    {#if unscheduledTournamentCount > 0}
      <button
        type="button"
        onclick={showUnscheduled}
        class="inline-flex items-center gap-1.5 h-7 px-2 -mx-1 rounded-lg text-amber-300 hover:bg-amber-500/10 transition cursor-pointer"
        title="Tampilkan kategori yang belum terjadwal"
      >
        <svg class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M12 9v4m0 4h.01M10.3 3.9L1.8 18a2 2 0 001.7 3h17a2 2 0 001.7-3L13.7 3.9a2 2 0 00-3.4 0z" /></svg>
        Belum terjadwal <strong class="font-mono tabular-nums">{unscheduledTournamentCount}</strong>
      </button>
    {:else}
      <span class="inline-flex items-center gap-1.5 text-emerald-400">
        <svg class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M5 13l4 4L19 7" /></svg>
        Semua terjadwal
      </span>
    {/if}
    {#if liveTotalConflicts > 0}
      <button
        type="button"
        onclick={showFirstConflict}
        class="inline-flex items-center gap-1.5 h-7 px-2 -mx-1 rounded-lg text-rose-300 hover:bg-rose-500/10 transition cursor-pointer"
        title="Lihat daftar bentrok jadwal atlet (termasuk irisan jam antar tatami)"
      >
        <svg class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M12 9v4m0 4h.01M10.3 3.9L1.8 18a2 2 0 001.7 3h17a2 2 0 001.7-3L13.7 3.9a2 2 0 00-3.4 0z" /></svg>
        Bentrok atlet <strong class="font-mono tabular-nums">{liveTotalConflicts}</strong>
      </button>
    {:else}
      <span class="text-zinc-400">Bentrok atlet <strong class="font-mono tabular-nums text-white">0</strong></span>
    {/if}
    <span class="ml-auto text-[11px] text-zinc-500">
      <span class="font-mono">Esc</span> batal · <span class="font-mono">Ctrl+S</span> simpan
    </span>
    {/if}
  </div>

  <!-- Main Body: Category Pool Sidebar + Timetable Grid -->
  <div class="flex-1 flex min-h-0 gap-3 overflow-hidden">
    <!-- 1. Left Category Pool Sidebar (Collapsible) -->
    {#if isSidebarOpen}
      <aside class="w-72 bg-[#181a20] border border-white/[0.08] rounded-2xl flex flex-col shrink-0 p-3 overflow-hidden shadow-lg">
        <div class="flex items-center justify-between pb-2 border-b border-white/[0.06] shrink-0">
          <div>
            <h4 class="text-sm font-bold text-white">Kategori <span class="text-zinc-500 font-normal tabular-nums">({categories.length})</span></h4>
            {#if isLoading}
              <span class="text-xs text-zinc-500">Memuat…</span>
            {:else}
              <span class="text-xs {unscheduledTournamentCount === 0 ? 'text-emerald-400' : 'text-amber-300'}">
                {unscheduledTournamentCount === 0 ? 'Semua terjadwal' : `${unscheduledTournamentCount} belum terjadwal`}
              </span>
            {/if}
          </div>
          <button
            onclick={() => (isSidebarOpen = false)}
            class="text-zinc-400 hover:text-white p-1 rounded-lg hover:bg-white/[0.06] transition flex items-center space-x-1"
            title="Sembunyikan daftar kategori"
            aria-label="Sembunyikan daftar kategori"
          >
            <svg class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor">
              <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M15 19l-7-7 7-7" />
            </svg>
          </button>
        </div>

        <!-- Filter & Search in Pool -->
        <div class="py-2 space-y-1.5 shrink-0 border-b border-white/[0.06]">
          <input
            type="text"
            bind:value={poolSearch}
            placeholder="Cari kategori"
            aria-label="Cari kategori"
            class="w-full h-8 bg-[#14161b] text-sm text-white px-2.5 rounded-lg border border-white/[0.08] focus:border-white/40 outline-none select-text"
          />

          <select
            bind:value={poolGroupFilter}
            aria-label="Filter kategori"
            class="w-full h-8 bg-[#14161b] text-sm text-zinc-300 px-2 rounded-lg border border-white/[0.08] focus:border-white/40 outline-none"
          >
            <option value="ALL">Semua Kategori ({categories.length})</option>
            <option value="UNASSIGNED">Belum Terjadwal ({unscheduledTournamentCount})</option>
            <option value="ASSIGNED">Sudah Terjadwal ({categories.length - unscheduledTournamentCount})</option>
            <option value="VALID_TOURNAMENT">Turnamen Valid (&gt;1 Atlet)</option>
            <option value="SOLO">Tunggal (Solo)</option>
            {#if hasFestivalCategories}
              <option value="TOURNAMENT">Turnamen Saja</option>
              <option value="FESTIVAL">Festival Saja</option>
            {/if}
            {#each ORDERED_GROUPS as grp}
              <option value={grp}>{grp}</option>
            {/each}
          </select>
        </div>

        <!-- Chips Pool List (Ultra-Compact) -->
        <div class="flex-1 overflow-y-auto space-y-1.5 pt-2 pr-1 scrollbar-thin">
          {#each poolSortedCategories as cat (cat.id)}
            {@const isAssigned = assignedCategoryIds.has(cat.id)}
            {@const missing = missingPartsByCat.get(cat.id)}
            {@const isPicked = placeSource?.cat.id === cat.id}
            <div
              class="rounded-xl border transition {isPicked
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
                <span class="block text-[13px] font-semibold leading-snug line-clamp-2 {isAssigned && !missing ? 'text-zinc-500' : 'text-white'}" title={cat.nama}>{cat.nama}</span>
                <span class="mt-0.5 flex items-center gap-1.5 text-[11px] text-zinc-500">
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
                  <span class="text-[11px] text-zinc-500 mr-0.5">Taruh {SPLIT_PART_LABEL[missing[0]]}</span>
                  {#each tatamis as t (t.id)}
                    <button
                      type="button"
                      onclick={() => quickAssignFromPool(cat, t.id, missing[0])}
                      class="h-7 min-w-9 px-2 rounded-lg bg-amber-500/15 hover:bg-amber-400 hover:text-black text-amber-200 border border-amber-500/30 text-[11px] font-bold font-mono transition cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-amber-400/50"
                      title={`Taruh ${SPLIT_PART_LABEL[missing[0]]} di sesi kosong pertama Tatami ${t.tatami_number}`}
                      aria-label={`Taruh ${cat.nama} ${SPLIT_PART_LABEL[missing[0]]} di Tatami ${t.tatami_number}`}
                    >
                      T{t.tatami_number}
                    </button>
                  {/each}
                {:else if isAssigned}
                  <span class="inline-flex items-center gap-1 text-[11px] text-emerald-400/80">
                    <svg class="w-3 h-3" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="3" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M5 13l4 4L19 7" /></svg>
                    Terjadwal
                  </span>
                {:else}
                  <span class="text-[11px] text-zinc-500 mr-0.5">Taruh cepat</span>
                  {#each tatamis as t (t.id)}
                    <button
                      type="button"
                      onclick={() => quickAssignFromPool(cat, t.id)}
                      class="h-7 min-w-9 px-2 rounded-lg bg-white/[0.06] hover:bg-white hover:text-black text-zinc-200 text-[11px] font-bold font-mono transition cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/40"
                      title={`Taruh di sesi kosong pertama Tatami ${t.tatami_number}`}
                      aria-label={`Taruh ${cat.nama} di Tatami ${t.tatami_number}`}
                    >
                      T{t.tatami_number}
                    </button>
                  {/each}
                {/if}
              </div>
            </div>
          {/each}
          {#if poolFilteredCategories.length === 0}
            <div class="py-10 text-center text-zinc-500 text-sm">
              Tidak ada kategori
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
    <div class="flex-1 flex flex-col min-w-0 overflow-hidden">
      <!-- Day tabs | start time, date, + Sesi, + Tatami -->
      <div class="flex flex-wrap items-center justify-between gap-2 pb-3 shrink-0">
        <div class="flex items-center gap-1.5 overflow-x-auto scrollbar-none">
          {#each days as day, idx}
            <div class="flex items-center rounded-xl border transition {activeDayIndex === idx ? 'bg-white text-black border-white shadow-sm' : 'bg-white/[0.04] text-zinc-300 border-white/[0.08] hover:bg-white/[0.08]'}">
              <button onclick={() => (activeDayIndex = idx)} class="h-8 pl-3.5 {activeDayIndex === idx && days.length > 1 ? 'pr-1.5' : 'pr-3.5'} text-xs font-semibold cursor-pointer">
                {day.label}
              </button>
              {#if activeDayIndex === idx && days.length > 1}
                <button
                  onclick={promptDeleteCurrentDay}
                  disabled={isConfirmLoading}
                  class="h-8 pr-2.5 pl-1 text-zinc-500 hover:text-rose-600 transition cursor-pointer"
                  title="Hapus {day.label}"
                  aria-label="Hapus {day.label}"
                >
                  <svg class="w-3 h-3" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2.5" d="M6 18L18 6M6 6l12 12" /></svg>
                </button>
              {/if}
            </div>
          {/each}
          <button
            onclick={handleAddDay}
            class="h-8 px-2.5 bg-white/[0.03] hover:bg-white/[0.06] text-zinc-400 hover:text-white text-xs font-semibold rounded-xl border border-dashed border-white/[0.15] transition cursor-pointer whitespace-nowrap"
          >
            + Hari
          </button>
        </div>

        <div class="flex items-center gap-2">
          <label class="h-8 flex items-center gap-1.5 bg-[#181a20] px-2.5 rounded-xl border border-white/[0.08]">
            <span class="text-[10px] font-mono text-zinc-400 uppercase">Mulai</span>
            <input type="time" bind:value={startTimeStr} class="bg-transparent text-xs text-white outline-none font-mono cursor-pointer" />
          </label>
          {#if activeDay}
            <label class="h-8 flex items-center gap-1.5 bg-[#181a20] px-2.5 rounded-xl border border-white/[0.08]">
              <span class="text-[10px] font-mono text-zinc-400 uppercase">Tanggal</span>
              <input type="date" bind:value={activeDay.tanggal} onchange={markDirty} class="bg-transparent text-xs text-white outline-none font-mono cursor-pointer" />
            </label>
          {/if}

          <div class="relative">
            <button
              onclick={() => (openMenu = openMenu === "sesi" ? null : "sesi")}
              class="h-8 px-2.5 bg-white/[0.04] hover:bg-white/[0.08] text-zinc-300 hover:text-white text-xs font-semibold rounded-xl border border-white/[0.08] transition flex items-center gap-1.5 cursor-pointer {openMenu === 'sesi' ? 'relative z-40' : ''}"
              aria-haspopup="menu"
              aria-expanded={openMenu === "sesi"}
            >
              <span>+ Sesi</span>
              <svg class="w-3 h-3 text-zinc-500" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M19 9l-7 7-7-7" /></svg>
            </button>
            {#if openMenu === "sesi"}
              <div class="absolute right-0 mt-2 w-48 bg-[#181a20] border border-white/10 rounded-xl shadow-2xl py-1.5 z-40" role="menu">
                <button role="menuitem" class="w-full px-3.5 py-2 text-left text-xs font-semibold text-zinc-300 hover:text-white hover:bg-white/[0.06] transition flex items-center gap-2 disabled:opacity-40 disabled:pointer-events-none" disabled={!activeDay} onclick={() => { openMenu = null; addSlotRow(); }}>Sesi kosong</button>
                <button role="menuitem" class="w-full px-3.5 py-2 text-left text-xs font-semibold text-zinc-300 hover:text-white hover:bg-white/[0.06] transition flex items-center gap-2 disabled:opacity-40 disabled:pointer-events-none" disabled={!activeDay} onclick={() => { openMenu = null; openFestivalSessionPrompt(); }}>{festivalSession ? "Sesi Festival" : "Sesi Festival…"}</button>
                <button role="menuitem" class="w-full px-3.5 py-2 text-left text-xs font-semibold text-zinc-300 hover:text-white hover:bg-white/[0.06] transition flex items-center gap-2 disabled:opacity-40 disabled:pointer-events-none" disabled={!activeDay} onclick={() => { openMenu = null; ishomaPromptOpen = true; }}>ISHOMA…</button>
              </div>
            {/if}
          </div>

          <button onclick={handleAddTatami} class="h-8 px-2.5 bg-white/[0.04] hover:bg-white/[0.08] text-zinc-300 hover:text-white text-xs font-semibold rounded-xl border border-white/[0.08] transition flex items-center gap-1.5 cursor-pointer">+ Tatami</button>
        </div>
      </div>

      {#if placeSource}
        <div class="mb-2 px-3.5 py-2 rounded-xl border border-sky-500/30 bg-sky-500/10 flex items-center justify-between gap-3 shrink-0" role="status">
          <span class="text-sm text-sky-200 truncate">
            Menempatkan <strong class="text-white">{placeSource.cat.nama}{placeSource.part ? ` (${SPLIT_PART_LABEL[placeSource.part]})` : ""}</strong>. Klik sel kosong di jadwal.
          </span>
          <button
            type="button"
            onclick={cancelPlace}
            class="shrink-0 px-2.5 py-1 rounded-lg text-xs font-semibold text-sky-200 border border-sky-500/30 hover:bg-sky-500/20 transition"
          >
            Batal <span class="font-mono text-[11px] opacity-70">Esc</span>
          </button>
        </div>
      {/if}

      {#if moveSource}
        <div class="mb-2 px-3.5 py-2 rounded-xl border border-sky-500/30 bg-sky-500/10 flex items-center justify-between gap-3 shrink-0" role="status">
          <span class="text-xs text-sky-200 truncate">
            Memindahkan <strong class="text-white">{moveSource.name}</strong>{#if activeDay && moveSource.dayIndex !== activeDayIndex} <span class="text-sky-300">(dari {moveSource.dayLabel} → {activeDay.label})</span>{/if}. Klik sel tujuan; sel yang sudah terisi akan ditukar.
          </span>
          <button
            type="button"
            onclick={cancelMove}
            class="shrink-0 px-2.5 py-1 rounded-lg text-xs font-semibold text-sky-200 border border-sky-500/30 hover:bg-sky-500/20 transition"
          >
            Batal <span class="font-mono text-[10px] opacity-70">Esc</span>
          </button>
        </div>
      {/if}

      <!-- Timetable Grid Table Container -->
      <div class="flex-1 overflow-y-auto min-h-0 rounded-2xl border border-white/[0.08] bg-[#181a20] shadow-lg flex flex-col scrollbar-thin">
        {#if isLoading}
          <div class="flex-1 flex items-center justify-center py-20 text-zinc-500">
            <div class="w-5 h-5 border-2 border-white/20 border-t-white rounded-full animate-spin mr-3"></div>
            <span class="text-xs font-mono">Memuat jadwal pertandingan...</span>
          </div>
        {:else if !activeDay || activeDay.rows.length === 0}
          <div class="flex-1 flex flex-col items-center justify-center py-20 text-zinc-500">
            <span class="text-sm font-semibold text-zinc-300">Belum ada sesi di hari ini</span>
            <div class="flex items-center space-x-2 mt-3">
              <button
                onclick={openAutoScheduleModal}
                class="h-9 px-4 bg-white text-black hover:bg-zinc-200 font-bold text-xs rounded-xl shadow-md transition flex items-center gap-1.5"
              >
                <svg class="w-4 h-4 text-amber-600" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true">
                  <path stroke-linecap="round" stroke-linejoin="round" d="M13 10V3L4 14h7v7l9-11h-7z" />
                </svg>
                <span>Auto-jadwal</span>
              </button>
              <button
                onclick={addSlotRow}
                class="h-9 px-3.5 bg-white/[0.04] text-zinc-200 border border-white/[0.1] hover:bg-white/[0.08] font-semibold text-xs rounded-xl transition"
              >
                Tambah sesi manual
              </button>
            </div>
          </div>
        {:else}
          <table class="w-full text-left border-collapse">
            <thead class="bg-[#111215] text-zinc-400 font-mono text-[11px] uppercase tracking-wider sticky top-0 z-10 border-b border-white/[0.08]">
              <tr>
                <th class="py-3 px-4 w-40 min-w-36 font-semibold">Sesi</th>
                {#each tatamis as tatami}
                  {@const tMeta = tatamiTimelines[tatami.id]}
                  <th class="py-2.5 px-3 font-semibold border-l border-white/[0.06]">
                    <div class="flex items-center justify-between gap-1.5">
                      <div>
                        <span class="text-white font-bold">Tatami {tatami.tatami_number}</span>
                        {#if tMeta}
                          <span class="block text-[11px] font-mono text-zinc-400 font-normal normal-case tracking-normal">
                            <span title="Perkiraan selesai">{tMeta.totalMatches} partai · ~{tMeta.finishTime}</span>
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
                          class="w-7 h-7 rounded-lg text-zinc-500 hover:text-rose-300 hover:bg-rose-500/10 flex items-center justify-center transition cursor-pointer shrink-0"
                        >
                          <svg class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true">
                            <path stroke-linecap="round" stroke-linejoin="round" d="M19 7l-.867 12.142A2 2 0 0116.138 21H7.862a2 2 0 01-1.995-1.858L5 7m5 4v6m4-6v6m1-10V4a1 1 0 00-1-1h-4a1 1 0 00-1 1v3M4 7h16" />
                          </svg>
                        </button>
                      {/if}
                    </div>
                  </th>
                {/each}
                <th class="py-3 px-2 w-20 text-center font-semibold border-l border-white/[0.06]"><span class="sr-only">Aksi sesi</span></th>
              </tr>
            </thead>
            <tbody class="divide-y divide-white/[0.04] text-xs">
              {#each activeDay.rows as row, rIdx}
                {#if row.row_type === "label"}
                  <!-- ISHOMA / Break Banner Row -->
                  <tr class="bg-amber-500/[0.04] hover:bg-amber-500/[0.07] transition group">
                    <td class="py-3 px-4 align-middle">
                      <input
                        type="text"
                        bind:value={row.time_label}
                        onchange={markDirty}
                        placeholder="Waktu break"
                        class="w-full bg-[#14161b] text-amber-300 font-mono text-xs px-2.5 py-1.5 rounded-lg border border-amber-500/20 outline-none"
                      />
                    </td>
                    <td colspan={tatamis.length} class="py-3 px-4 align-middle border-l border-white/[0.06]">
                      <div class="flex items-center space-x-2">
                        <span class="px-1.5 py-0.5 rounded text-[11px] font-semibold bg-amber-500/20 text-amber-300">Jeda</span>
                        <input
                          type="text"
                          bind:value={row.label_text}
                          onchange={markDirty}
                          placeholder="Keterangan Break / Upacara"
                          class="flex-1 bg-[#14161b] text-amber-200 font-bold text-xs px-3 py-1.5 rounded-lg border border-amber-500/20 outline-none uppercase"
                        />
                      </div>
                    </td>
                    <td class="py-3 px-3 text-center align-middle border-l border-white/[0.06]">
                      <div class="grid grid-cols-2 gap-0.5 place-items-center opacity-70 group-hover:opacity-100 focus-within:opacity-100 transition">
                        <button onclick={() => moveRow(rIdx, "up")} disabled={rIdx === 0} class="w-7 h-7 rounded-md flex items-center justify-center text-zinc-400 hover:text-white hover:bg-white/[0.06] disabled:opacity-20" title="Geser ke atas" aria-label="Geser sesi ke atas">
                          <svg class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M5 15l7-7 7 7"/></svg>
                        </button>
                        <button onclick={() => moveRow(rIdx, "down")} disabled={rIdx === activeDay.rows.length - 1} class="w-7 h-7 rounded-md flex items-center justify-center text-zinc-400 hover:text-white hover:bg-white/[0.06] disabled:opacity-20" title="Geser ke bawah" aria-label="Geser sesi ke bawah">
                          <svg class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M19 9l-7 7-7-7"/></svg>
                        </button>
                        <button onclick={() => deleteRow(rIdx)} class="w-7 h-7 rounded-md flex items-center justify-center text-zinc-500 hover:text-rose-300 hover:bg-rose-500/10" title="Hapus sesi" aria-label="Hapus sesi">
                          <svg class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12"/></svg>
                        </button>
                      </div>
                    </td>
                  </tr>
                {:else}
                  <!-- Slot Row -->
                  {@const sesiNum = activeDaySessionNumbers[rIdx] || rIdx + 1}
                  <tr class="hover:bg-white/[0.02] transition group {row.conflicts.length > 0 ? 'bg-rose-500/[0.03]' : ''}">
                    <!-- Time Column -->
                    <td class="py-3 px-4 align-top w-40 min-w-36">
                      <div class="space-y-1">
                        <span class="text-sm font-bold text-zinc-200 block px-0.5">
                          Sesi <span class="font-mono tabular-nums">{sesiNum}</span>
                        </span>
                        <input
                          type="text"
                          bind:value={row.time_label}
                          onchange={markDirty}
                          placeholder="Catatan (opsional)"
                          title="Label bebas untuk sesi ini. Jam mulai tiap kategori dihitung otomatis."
                          class="w-full bg-[#14161b] text-zinc-200 text-xs px-2 py-1 rounded-lg border border-white/[0.08] focus:border-white/40 outline-none placeholder:text-zinc-600 select-text"
                        />
                        {#if row.conflicts.length > 0}
                          <button
                            onclick={() => openRowConflictModal(row, rIdx)}
                            class="w-full mt-1 px-2 py-1 bg-rose-500/10 border border-rose-500/40 rounded-md text-xs font-semibold text-rose-300 text-left flex items-center space-x-1 hover:bg-rose-500/20 transition cursor-pointer"
                          >
                            <svg class="w-3 h-3 text-rose-400 shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor">
                              <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M12 9v2m0 4h.01m-6.938 4h13.856c1.54 0 2.502-1.667 1.732-3L13.732 4c-.77-1.333-2.694-1.333-3.464 0L3.34 16c-.77 1.333.192 3 1.732 3z"/>
                            </svg>
                            <span class="truncate">{row.conflicts.length} bentrok</span>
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
                            class="group/target absolute inset-1.5 z-[5] rounded-xl border-2 border-dashed border-sky-400/40 bg-[#14161b]/60 hover:bg-sky-500/15 hover:border-sky-400 transition flex items-center justify-center"
                            aria-label="Tempatkan {placeSource.cat.nama} di Tatami {tatami.tatami_number} sesi {sesiNum}"
                          >
                            <span class="px-2 py-0.5 rounded-full bg-sky-500/20 group-hover/target:bg-sky-400 text-sky-200 group-hover/target:text-black text-[11px] font-bold transition">
                              Taruh di sini
                            </span>
                          </button>
                        {/if}
                        {#if moveSource && !isMoveSource}
                          <button
                            type="button"
                            onclick={() => dropMoveOn(rIdx, tatami.id)}
                            class="group/target absolute inset-1.5 z-[5] rounded-xl border-2 border-dashed border-sky-400/40 bg-[#14161b]/60 hover:bg-sky-500/15 hover:border-sky-400 transition flex items-center justify-center"
                            aria-label="{cellHasContent(cell) ? 'Tukar dengan' : 'Pindahkan ke'} Tatami {tatami.tatami_number} sesi {sesiNum}"
                          >
                            <span class="px-2 py-0.5 rounded-full bg-sky-500/20 group-hover/target:bg-sky-400 text-sky-200 group-hover/target:text-black text-[11px] font-bold transition">
                              {cellHasContent(cell) ? "Tukar" : "Pindah ke sini"}
                            </span>
                          </button>
                        {/if}
                        {#if cell && cell.nomor_tanding_id}
                          <!-- Category Card -->
                          <div class="bg-[#14161b] border rounded-xl p-2.5 relative group/cell transition shadow-sm {isMoveSource ? 'border-sky-400 ring-2 ring-sky-400/30' : 'border-white/[0.1] hover:border-white/20'}">
                            <div class="flex items-center justify-between gap-1.5 mb-1">
                              <div class="flex items-center gap-1.5 min-w-0">
                                <span class="px-1.5 py-0.5 rounded text-[11px] font-semibold shrink-0 {cell.discipline === 'kata' ? 'bg-purple-500/15 text-purple-300' : 'bg-sky-500/15 text-sky-300'}">
                                  {cell.discipline === "kata" ? "Kata" : "Kumite"}
                                </span>
                              </div>

                            <div class="flex items-center gap-0.5 opacity-40 group-hover/cell:opacity-100 focus-within:opacity-100 transition">
                              {#if onOpenCategoryBagan}
                                <button
                                  type="button"
                                  onclick={() => onOpenCategoryBagan?.(cell.nomor_tanding_id!, cell.nomor_tanding_nama || `Kategori #${cell.nomor_tanding_id}`)}
                                  class="w-6 h-6 flex items-center justify-center text-zinc-400 hover:text-amber-300 rounded-md hover:bg-amber-500/10 transition cursor-pointer"
                                  title="Buka bagan nomor tanding ini"
                                  aria-label="Buka bagan {cell.nomor_tanding_nama || `Kategori #${cell.nomor_tanding_id}`}"
                                >
                                  <svg class="w-3 h-3" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2">
                                    <path stroke-linecap="round" stroke-linejoin="round" d="M10 6H6a2 2 0 00-2 2v10a2 2 0 002 2h10a2 2 0 002-2v-4M14 4h6m0 0v6m0-6L10 14" />
                                  </svg>
                                </button>
                              {/if}
                              {#if cell.part}
                                <button
                                  onclick={() => mergeSplit(rIdx, tatami.id)}
                                  class="w-6 h-6 flex items-center justify-center text-zinc-400 hover:text-amber-300 rounded-md hover:bg-amber-500/10 transition"
                                  title="Gabung kembali jadi satu tatami"
                                  aria-label="Gabung kembali pool atas, pool bawah dan final ke tatami ini"
                                >
                                  <svg class="w-3 h-3" fill="none" viewBox="0 0 24 24" stroke="currentColor">
                                    <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M8 7h8M8 17h8M12 7v10" />
                                  </svg>
                                </button>
                              {:else if !cell.is_festival && tatamis.length > 1 && cell.atlet_count >= MIN_SPLIT_ENTRIES}
                                <button
                                  onclick={() => openSplit(rIdx, tatami.id)}
                                  class="w-6 h-6 flex items-center justify-center text-zinc-400 hover:text-amber-300 rounded-md hover:bg-amber-500/10 transition"
                                  title="Bagi ke 2 tatami (pool atas / pool bawah)"
                                  aria-label="Bagi kategori ini ke 2 tatami"
                                >
                                  <svg class="w-3 h-3" fill="none" viewBox="0 0 24 24" stroke="currentColor">
                                    <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M12 4v16M4 8h5M4 16h5M15 8h5M15 16h5" />
                                  </svg>
                                </button>
                              {/if}
                              <button
                                onclick={() => startMove(rIdx, tatami.id)}
                                class="w-6 h-6 flex items-center justify-center text-zinc-400 hover:text-sky-300 rounded-md hover:bg-sky-500/10 transition"
                                title="Pindah / tukar ke sel lain (bisa lintas hari)"
                                aria-label="Pindah atau tukar kategori ini"
                              >
                                <svg class="w-3 h-3" fill="none" viewBox="0 0 24 24" stroke="currentColor">
                                  <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M7 16V4m0 0L3 8m4-4l4 4m6 0v12m0 0l4-4m-4 4l-4-4" />
                                </svg>
                              </button>
                              <button
                                onclick={() => clearCell(rIdx, tatami.id)}
                                class="w-6 h-6 flex items-center justify-center text-zinc-400 hover:text-rose-300 rounded-md hover:bg-rose-500/10 transition"
                                title="Keluarkan dari jadwal"
                                aria-label="Hapus kategori dari tatami"
                              >
                                <svg class="w-3 h-3" fill="none" viewBox="0 0 24 24" stroke="currentColor">
                                  <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12" />
                                </svg>
                              </button>
                            </div>
                            </div>

                            {#if onOpenCategoryBagan}
                              <button
                                type="button"
                                onclick={() => onOpenCategoryBagan?.(cell.nomor_tanding_id!, cell.nomor_tanding_nama || `Kategori #${cell.nomor_tanding_id}`)}
                                class="font-bold text-white hover:text-amber-300 text-xs leading-snug line-clamp-2 text-left transition cursor-pointer focus-visible:outline-none focus-visible:underline"
                                title="Klik untuk membuka bagan nomor tanding ini"
                              >
                                {cell.nomor_tanding_nama || `Kategori #${cell.nomor_tanding_id}`}
                              </button>
                            {:else}
                              <div class="font-bold text-white text-xs leading-snug line-clamp-2">
                                {cell.nomor_tanding_nama || `Kategori #${cell.nomor_tanding_id}`}
                              </div>
                            {/if}
                            {#if cell.part}
                              <span class="inline-block mt-1 px-1.5 py-0.5 rounded text-[11px] font-semibold bg-amber-500/20 text-amber-300">{SPLIT_PART_LABEL[cell.part]}</span>
                            {/if}
                            {#if time}
                              <div class="mt-1 text-[11px] font-mono tabular-nums text-zinc-300" title="Perkiraan {cell.est_duration_minutes} menit">{time.start}–{time.end}</div>
                            {/if}

                            <div class="flex items-center justify-between mt-2 pt-1.5 border-t border-white/[0.04] text-[11px] text-zinc-400">
                              <span class="truncate">{cell.atlet_count} atlet · {cell.matches} partai</span>
                              <span class="shrink-0 tabular-nums text-zinc-500 ml-2">{cell.est_duration_minutes}m</span>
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
                          {@const festCard = isFestivalSessionCell(cell)}
                          <!-- Custom Text Card -->
                          <div class="rounded-xl p-2.5 relative group/cell transition {festCard ? 'bg-emerald-500/[0.12] border border-emerald-500/40 hover:border-emerald-400/70' : 'bg-[#14161b] border border-amber-500/20 hover:border-amber-500/40'}">
                            <div class="flex items-center justify-between mb-1">
                              <span class="px-1.5 py-0.5 rounded text-[11px] font-semibold {festCard ? 'bg-emerald-500/25 text-emerald-200' : 'bg-amber-500/20 text-amber-300'}">
                                {cell.is_festival ? 'Festival' : isJedaText(cell.custom_text) ? 'Jeda' : cell.is_break ? 'Istirahat' : 'Catatan'}
                              </span>
                              <div class="flex items-center gap-0.5 opacity-40 group-hover/cell:opacity-100 focus-within:opacity-100 transition">
                                <button
                                  onclick={() => startMove(rIdx, tatami.id)}
                                  class="w-6 h-6 flex items-center justify-center text-zinc-400 hover:text-sky-300 rounded-md hover:bg-sky-500/10 transition"
                                  title="Pindah / tukar ke sel lain"
                                  aria-label="Pindah atau tukar isi sel ini"
                                >
                                  <svg class="w-3 h-3" fill="none" viewBox="0 0 24 24" stroke="currentColor">
                                    <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M7 16V4m0 0L3 8m4-4l4 4m6 0v12m0 0l4-4m-4 4l-4-4" />
                                  </svg>
                                </button>
                                <button
                                  onclick={() => clearCell(rIdx, tatami.id)}
                                  class="w-6 h-6 flex items-center justify-center text-zinc-400 hover:text-rose-300 rounded-md hover:bg-rose-500/10 transition"
                                  title="Keluarkan dari jadwal"
                                  aria-label="Hapus isi sel"
                                >
                                  <svg class="w-3 h-3" fill="none" viewBox="0 0 24 24" stroke="currentColor">
                                    <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12" />
                                  </svg>
                                </button>
                              </div>
                            </div>
                            {#if festCard}
                              <div class="font-black text-emerald-100 text-sm tracking-wide">FESTIVAL</div>
                              <div class="mt-1 text-[11px] text-emerald-300/80">
                                {customTextAthletes(cell.custom_text)} atlet · {customTextMatches(cell.custom_text)} partai · {customTextMinutes(cell.custom_text)}m
                              </div>
                            {:else}
                              <div class="font-bold text-amber-200 text-xs line-clamp-2">
                                {cell.custom_text}
                              </div>
                            {/if}
                            {#if time}
                              <div class="mt-1.5 text-[11px] font-mono tabular-nums {festCard ? 'text-emerald-300/70' : 'text-amber-300/70'}">{time.start}–{time.end}</div>
                            {/if}
                          </div>
                        {:else}
                          <!-- Empty Placeholder -->
                          <button
                            type="button"
                            onclick={() => openPicker(rIdx, tatami.id)}
                            class="w-full h-18 rounded-xl border border-dashed border-white/[0.1] hover:border-white/30 hover:bg-white/[0.03] text-zinc-500 hover:text-zinc-200 transition flex items-center justify-center text-xs font-semibold focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/40"
                            aria-label="Pilih kategori untuk Tatami {tatami.tatami_number} sesi {sesiNum}"
                          >
                            + Pilih kategori
                          </button>
                        {/if}
                      </td>
                    {/each}

                    <!-- Row Actions (Only in Edit Mode) -->
                    <td class="py-3 px-2 text-center align-top border-l border-white/[0.06]">
                      <div class="grid grid-cols-2 gap-0.5 place-items-center opacity-70 group-hover:opacity-100 focus-within:opacity-100 transition">
                        <button onclick={() => moveRow(rIdx, "up")} disabled={rIdx === 0} class="w-7 h-7 rounded-md flex items-center justify-center text-zinc-400 hover:text-white hover:bg-white/[0.06] disabled:opacity-20" title="Geser ke atas" aria-label="Geser sesi ke atas">
                          <svg class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M5 15l7-7 7 7"/></svg>
                        </button>
                        <button onclick={() => moveRow(rIdx, "down")} disabled={rIdx === activeDay.rows.length - 1} class="w-7 h-7 rounded-md flex items-center justify-center text-zinc-400 hover:text-white hover:bg-white/[0.06] disabled:opacity-20" title="Geser ke bawah" aria-label="Geser sesi ke bawah">
                          <svg class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M19 9l-7 7-7-7"/></svg>
                        </button>
                        <button onclick={() => insertSlotRowAfter(rIdx)} class="w-7 h-7 rounded-md flex items-center justify-center text-zinc-400 hover:text-emerald-300 hover:bg-emerald-500/10" title="Sisipkan sesi kosong di bawah" aria-label="Sisipkan sesi kosong di bawah">
                          <svg class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M12 5v14m7-7H5"/></svg>
                        </button>
                        <button onclick={() => deleteRow(rIdx)} class="w-7 h-7 rounded-md flex items-center justify-center text-zinc-500 hover:text-rose-300 hover:bg-rose-500/10" title="Hapus sesi" aria-label="Hapus sesi">
                          <svg class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12"/></svg>
                        </button>
                      </div>
                    </td>
                  </tr>
                {/if}
              {/each}
            </tbody>
          </table>
          <div class="p-3 border-t border-white/[0.06]">
            <button
              type="button"
              onclick={addSlotRow}
              class="w-full py-2 rounded-xl border border-dashed border-white/[0.12] text-zinc-400 hover:text-white hover:border-white/30 hover:bg-white/[0.03] text-xs font-semibold transition"
            >
              + Tambah sesi di akhir hari
            </button>
          </div>
        {/if}
      </div>
    </div>
  </div>
</div>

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
          <h3 id="picker-title" class="text-sm font-black uppercase tracking-tight text-white">
            Isi Tatami <span class="font-mono tabular-nums">{pickTatami?.tatami_number}</span> • Sesi <span class="font-mono tabular-nums">#{activeDaySessionNumbers[pickerTarget.rowIdx] || pickerTarget.rowIdx + 1}</span>
          </h3>
          <span class="text-[10px] font-mono text-zinc-500">{pickerOptions.length + pickerPartOptions.length} belum terjadwal</span>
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
          placeholder="Cari nama kategori atau kelompok umur… (Enter = pilih teratas)"
          class="mt-3 w-full bg-[#14161b] text-sm text-white px-3 py-2 rounded-lg border border-white/[0.1] focus:border-white/30 outline-none"
        />
        {#if hasFestivalCategories}
          <label class="mt-2 inline-flex items-center gap-2 text-[11px] text-zinc-400 cursor-pointer">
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
            <span class="px-1.5 py-0.5 rounded text-[9px] font-mono font-bold uppercase shrink-0 {opt.cat.discipline === 'kata' ? 'bg-purple-500/20 text-purple-300' : 'bg-sky-500/20 text-sky-300'}">{opt.cat.discipline}</span>
            <span class="flex-1 min-w-0">
              <span class="block text-xs font-bold text-white leading-snug">{opt.cat.nama}</span>
              <span class="inline-block mt-0.5 px-1.5 py-0.5 rounded text-[9px] font-mono font-bold bg-amber-500/20 text-amber-300">{SPLIT_PART_LABEL[opt.part]}</span>
            </span>
            <span class="shrink-0 text-right text-[10px] font-mono text-zinc-400 tabular-nums">
              {share.entries} atlet • {share.matches} match<br />~{share.minutes} menit
            </span>
          </button>
        {/each}
        {#each pickerOptions as cat (cat.id)}
          <button
            type="button"
            onclick={() => pickCategory(cat)}
            class="w-full text-left px-3 py-2 rounded-lg hover:bg-white/[0.06] focus:bg-white/[0.06] outline-none transition flex items-center gap-3"
          >
            <span class="px-1.5 py-0.5 rounded text-[9px] font-mono font-bold uppercase shrink-0 {cat.discipline === 'kata' ? 'bg-purple-500/20 text-purple-300' : 'bg-sky-500/20 text-sky-300'}">{cat.discipline}</span>
            <span class="flex-1 min-w-0">
              <span class="block text-xs font-bold text-white leading-snug">{cat.nama}</span>
              <span class="block text-[10px] font-mono text-zinc-500">{cat.age_group}</span>
            </span>
            <span class="shrink-0 text-right text-[10px] font-mono text-zinc-400 tabular-nums">
              {cat.atlet_count} atlet • {cat.matches} match<br />~{cat.est_duration_minutes} menit
            </span>
          </button>
        {:else}
          <div class="py-10 text-center text-xs text-zinc-500">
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
        <h3 id="split-title" class="text-base font-black text-white uppercase tracking-tight">Bagi ke 2 Tatami</h3>
        <button onclick={() => (splitTarget = null)} class="text-zinc-400 hover:text-white p-1" title="Tutup dialog" aria-label="Tutup dialog">
          <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12"/></svg>
        </button>
      </div>
      {#if srcCat}
        {@const top = splitPartShare(srcCat.atlet_count, srcCat.matches, srcCat.est_duration_minutes, "top")}
        {@const bottom = splitPartShare(srcCat.atlet_count, srcCat.matches, srcCat.est_duration_minutes, "bottom")}
        <div class="py-4 space-y-4 text-xs text-zinc-300">
          <div class="font-bold text-white text-sm leading-snug">{srcCat.nama}</div>

          <div class="grid grid-cols-2 gap-2">
            <div class="bg-[#14161b] border border-white/[0.08] rounded-xl p-3">
              <div class="text-[10px] font-bold tracking-wider uppercase text-amber-300">Pool Atas</div>
              <div class="mt-1 font-mono text-white">Tatami {thisNum}</div>
              <div class="mt-1 font-mono text-[10px] text-zinc-500">{top.entries} atlet • {top.matches} match</div>
            </div>
            <div class="bg-[#14161b] border border-white/[0.08] rounded-xl p-3">
              <div class="text-[10px] font-bold tracking-wider uppercase text-amber-300">Pool Bawah</div>
              <select
                bind:value={splitOtherTatami}
                class="mt-1 w-full bg-[#181a20] text-xs text-white px-2 py-1 rounded-lg border border-white/[0.1] focus:border-white outline-none font-mono"
                aria-label="Tatami untuk pool bawah"
              >
                {#each candidates as c (c.t.id)}
                  <option value={c.t.id} disabled={!c.free}>Tatami {c.t.tatami_number}{c.free ? "" : " (terisi)"}</option>
                {/each}
              </select>
              <div class="mt-1 font-mono text-[10px] text-zinc-500">{bottom.entries} atlet • {bottom.matches} match</div>
            </div>
          </div>

          <fieldset class="space-y-1.5">
            <legend class="text-[10px] font-bold tracking-wider uppercase text-zinc-400 mb-1.5">Final</legend>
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
              Sesi terpisah (pilih selnya nanti)
            </label>
          </fieldset>

          {#if candidates.every((c) => !c.free)}
            <div class="text-rose-300 text-[11px]">Semua tatami lain sudah terisi di sesi ini. Kosongkan satu sel dulu.</div>
          {/if}
        </div>
        <div class="flex justify-end gap-2 pt-3 border-t border-white/[0.08]">
          <button onclick={() => (splitTarget = null)} class="h-9 px-3.5 bg-white/[0.04] text-zinc-200 border border-white/[0.1] font-semibold text-xs rounded-xl">Batal</button>
          <button
            onclick={applySplit}
            disabled={splitOtherTatami == null}
            class="h-9 px-4 bg-white text-black hover:bg-zinc-200 font-bold text-xs rounded-xl shadow-md disabled:opacity-40"
          >Bagi</button>
        </div>
      {/if}
    </div>
  </div>
{/if}

<!-- Auto-Jadwal Cerdas Modal -->
{#if autoScheduleModalOpen}
  <div class="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/70 backdrop-blur-xs animate-in fade-in duration-100">
    <div class="bg-[#181a20] border border-amber-500/30 rounded-2xl p-6 shadow-2xl max-w-lg w-full flex flex-col max-h-[85vh]">
      <div class="flex items-center justify-between pb-3 border-b border-white/[0.08] shrink-0">
        <div class="flex items-center space-x-2">
          <svg class="w-5 h-5 text-amber-400" fill="none" viewBox="0 0 24 24" stroke="currentColor">
            <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M13 10V3L4 14h7v7l9-11h-7z" />
          </svg>
          <h3 class="text-base font-black text-white uppercase tracking-tight">Auto-Jadwal Cerdas</h3>
        </div>
        <button onclick={() => (autoScheduleModalOpen = false)} class="text-zinc-400 hover:text-white p-1" title="Tutup dialog">
          <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12"/></svg>
        </button>
      </div>

      <div class="py-4 space-y-4 overflow-y-auto pr-1 scrollbar-thin">
        <p class="text-xs text-zinc-400">
          Algoritma mendistribusikan seluruh nomor tanding ke arena Tatami secara merata, menyelaraskan durasi waktu, serta <strong>mencegah bentrok jadwal atlet</strong>.
        </p>

        <!-- Start Time -->
        <div>
          <label for="auto-start-time-input" class="block text-[11px] font-mono text-zinc-400 uppercase mb-1">Jam Mulai Acara:</label>
          <input
            id="auto-start-time-input"
            type="time"
            bind:value={startTimeStr}
            class="w-full bg-[#14161b] text-white text-xs px-3 py-2 rounded-xl border border-white/10 outline-none"
          />
        </div>

        <!-- Overwrite Schedule Option -->
        <div class="p-3 rounded-xl bg-[#14161b] border border-white/[0.06]">
          <label class="flex items-start space-x-2.5 cursor-pointer">
            <input type="checkbox" bind:checked={autoOverwriteExisting} class="rounded accent-amber-500 mt-0.5" />
            <div>
              <span class="text-xs font-semibold text-white block">Susun Ulang Hari Ini</span>
              <span class="text-[10px] text-zinc-400 font-mono block mt-0.5">
                {autoOverwriteExisting
                  ? "Seluruh isi hari ini diganti. Kategori di hari lain tidak dipindah."
                  : "Isi hari ini dipertahankan; kategori yang belum terjadwal ditambahkan di bawahnya."}
              </span>
            </div>
          </label>
        </div>

        <!-- Festival Option -->
        <div class="p-3 rounded-xl bg-[#14161b] border border-white/[0.06] space-y-2">
          <label class="flex items-center space-x-2 cursor-pointer">
            <input type="checkbox" bind:checked={autoIncludeFestival} class="rounded accent-amber-500" />
            <span class="text-xs font-semibold text-white">
              {festivalSession
                ? "Sertakan Sesi FESTIVAL (1 sesi per tatami, dari roster festival)"
                : hasFestivalCategories
                  ? "Sertakan Kategori Festival"
                  : "Sertakan Sesi Festival Serentak di Tatami"}
            </span>
          </label>
          {#if autoIncludeFestival && !hasFestivalCategories && !festivalSession}
            <div class="pl-6">
              <label for="auto-festival-dur-select" class="block text-[10px] font-mono text-zinc-400 mb-1">Durasi Sesi Festival (Menit):</label>
              <select
                id="auto-festival-dur-select"
                bind:value={autoFestivalDur}
                class="bg-[#181a20] text-xs text-white px-2.5 py-1.5 rounded-lg border border-white/10 outline-none"
              >
                <option value={30}>30 Menit</option>
                <option value={45}>45 Menit</option>
                <option value={60}>60 Menit</option>
                <option value={90}>90 Menit</option>
              </select>
            </div>
          {/if}
        </div>

        <!-- ISHOMA Option -->
        <div class="p-3 rounded-xl bg-[#14161b] border border-white/[0.06]">
          <label class="flex items-center space-x-2 cursor-pointer">
            <input type="checkbox" bind:checked={autoIncludeIshoma} class="rounded accent-amber-500" />
            <span class="text-xs font-semibold text-white">Sertakan Istirahat Siang (ISHOMA 12:00 - 13:00)</span>
          </label>
        </div>

        <!-- Equal Matches & Conflict Prevention Options -->
        <div class="grid grid-cols-1 sm:grid-cols-2 gap-2">
          <div class="p-3 rounded-xl bg-[#14161b] border border-white/[0.06]">
            <label class="flex items-center space-x-2 cursor-pointer">
              <input type="checkbox" bind:checked={autoEqualMatches} class="rounded accent-amber-500" />
              <span class="text-xs font-semibold text-white">Ratakan Jam Selesai Antar Tatami</span>
            </label>
          </div>
          <div class="p-3 rounded-xl bg-[#14161b] border border-white/[0.06]">
            <label class="flex items-center space-x-2 cursor-pointer">
              <input type="checkbox" bind:checked={autoPreventConflicts} class="rounded accent-amber-500" />
              <span class="text-xs font-semibold text-white">Cegah Bentrok Jadwal Atlet</span>
            </label>
          </div>
        </div>

        <!-- Mode Prioritas Pengurutan -->
        <div>
          <label for="auto-sort-mode-select" class="block text-[11px] font-mono text-zinc-400 uppercase mb-1.5">Pola Prioritas Pengurutan:</label>
          <select
            id="auto-sort-mode-select"
            bind:value={autoSortMode}
            class="w-full bg-[#14161b] text-xs text-white px-3 py-2 rounded-xl border border-white/10 outline-none"
          >
            {#each AUTO_SORT_MODES as m}
              <option value={m.value}>{m.label}</option>
            {/each}
          </select>
        </div>

        <!-- Age Groups Checkboxes -->
        <div>
          <div class="flex items-center justify-between mb-1.5">
            <span class="text-[11px] font-mono text-zinc-400 uppercase">Kelompok Usia:</span>
            <div class="flex items-center space-x-2 text-[10px]">
              <button onclick={() => selectAllAgeGroups(true)} class="text-amber-400 hover:underline">Semua</button>
              <span>•</span>
              <button onclick={() => selectAllAgeGroups(false)} class="text-zinc-500 hover:underline">Kosongkan</button>
            </div>
          </div>
          <div class="grid grid-cols-2 gap-1.5">
            {#each ORDERED_GROUPS as grp}
              <label class="flex items-center space-x-2 px-2.5 py-1.5 rounded-lg bg-[#14161b] border border-white/[0.06] text-xs cursor-pointer">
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

      <div class="flex items-center justify-end space-x-2 pt-3 border-t border-white/[0.08] shrink-0">
        <button
          onclick={() => (autoScheduleModalOpen = false)}
          class="h-9 px-3.5 bg-white/[0.04] text-zinc-300 hover:text-white text-xs font-semibold rounded-xl border border-white/10"
        >
          Batal
        </button>
        <button
          onclick={executeAutoScheduler}
          class="h-9 px-4 bg-gradient-to-r from-amber-500 to-amber-600 hover:from-amber-600 hover:to-amber-700 text-black font-black text-xs rounded-xl shadow-md transition"
        >
          Jalankan &amp; Terapkan
        </button>
      </div>
    </div>
  </div>
{/if}

<!-- Sesi Festival Prompt Modal -->
{#if festivalPromptOpen}
  <div class="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/70 backdrop-blur-xs animate-in fade-in duration-100">
    <div class="bg-[#181a20] border border-amber-500/30 rounded-2xl p-6 shadow-2xl max-w-sm w-full">
      <div class="flex items-center justify-between pb-2 border-b border-white/[0.08]">
        <h3 class="text-base font-bold text-white uppercase">Tambah Sesi Festival</h3>
        <button onclick={() => (festivalPromptOpen = false)} class="text-zinc-400 hover:text-white p-1" title="Tutup dialog">
          <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12"/></svg>
        </button>
      </div>

      <div class="my-4 space-y-3">
        <div>
          <label for="fest-title-input" class="block text-[10px] font-mono text-zinc-400 uppercase mb-1">Judul Sesi:</label>
          <input
            id="fest-title-input"
            type="text"
            bind:value={festivalTitleInput}
            class="w-full bg-[#14161b] text-white text-xs px-3 py-2 rounded-xl border border-white/10 outline-none"
          />
        </div>
        <div>
          <label for="fest-ath-input" class="block text-[10px] font-mono text-zinc-400 uppercase mb-1">Total Atlet Festival:</label>
          <input
            id="fest-ath-input"
            type="number"
            bind:value={festivalAthletesInput}
            min="1"
            class="w-full bg-[#14161b] text-white text-xs px-3 py-2 rounded-xl border border-white/10 outline-none"
          />
        </div>
      </div>

      <div class="flex items-center justify-end space-x-2">
        <button onclick={() => (festivalPromptOpen = false)} class="h-9 px-3.5 bg-white/[0.04] text-zinc-300 text-xs font-semibold rounded-xl border border-white/10">Batal</button>
        <button onclick={insertFestivalSession} class="h-9 px-4 bg-amber-500 text-black font-bold text-xs rounded-xl shadow-md">Terapkan</button>
      </div>
    </div>
  </div>
{/if}

<!-- ISHOMA Prompt Modal -->
{#if ishomaPromptOpen}
  <div class="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/70 backdrop-blur-xs animate-in fade-in duration-100">
    <div class="bg-[#181a20] border border-amber-500/30 rounded-2xl p-6 shadow-2xl max-w-sm w-full">
      <div class="flex items-center justify-between pb-2 border-b border-white/[0.08]">
        <h3 class="text-base font-bold text-white uppercase">Tambah Sesi ISHOMA</h3>
        <button onclick={() => (ishomaPromptOpen = false)} class="text-zinc-400 hover:text-white p-1" title="Tutup dialog">
          <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12"/></svg>
        </button>
      </div>
      <div class="my-4 space-y-3">
        <div>
          <label for="ishoma-time-input" class="block text-[10px] font-mono text-zinc-400 uppercase mb-1">Waktu Break:</label>
          <input
            id="ishoma-time-input"
            type="text"
            bind:value={ishomaTimeInput}
            class="w-full bg-[#14161b] text-white text-xs px-3 py-2 rounded-xl border border-white/10 outline-none"
          />
        </div>
        <div>
          <label for="ishoma-title-input" class="block text-[10px] font-mono text-zinc-400 uppercase mb-1">Keterangan:</label>
          <input
            id="ishoma-title-input"
            type="text"
            bind:value={ishomaTitleInput}
            class="w-full bg-[#14161b] text-white text-xs px-3 py-2 rounded-xl border border-white/10 outline-none"
          />
        </div>
      </div>
      <div class="flex items-center justify-end space-x-2">
        <button onclick={() => (ishomaPromptOpen = false)} class="h-9 px-3.5 bg-white/[0.04] text-zinc-300 text-xs font-semibold rounded-xl border border-white/10">Batal</button>
        <button onclick={insertIshomaSession} class="h-9 px-4 bg-amber-500 text-black font-bold text-xs rounded-xl shadow-md">Terapkan</button>
      </div>
    </div>
  </div>
{/if}

{:else}
<!-- Printable Roster 1 Halaman Preview -->
  <div class="print-overlay-wrapper fixed inset-0 z-50 bg-[#111215] flex flex-col overflow-y-auto p-6 select-text text-black">
    <!-- Screen-Only Toolbar -->
    <div class="no-print mb-4 pb-3 border-b border-white/10 flex items-center justify-between text-zinc-200 mx-auto w-full {rosterLandscape ? 'max-w-[297mm]' : 'max-w-[210mm]'}">
      <div class="flex items-center space-x-3">
        <h3 class="text-sm font-black text-white uppercase tracking-tight">
          Cetak Roster
        </h3>
        <span class="px-2 py-0.5 rounded text-[11px] font-mono font-bold bg-white/[0.06] text-zinc-300 border border-white/[0.1]">
          A4 {rosterLandscape ? "LANDSCAPE" : "PORTRAIT"}{rosterFitZoom < 1 ? ` • DIPERKECIL ${Math.round(rosterFitZoom * 100)}%` : ""}
        </span>
      </div>
      <div class="flex items-center space-x-2">
        <button
          onclick={() => (printMode = "none")}
          class="h-9 px-3.5 bg-white/[0.04] hover:bg-white/[0.08] text-zinc-200 border border-white/[0.1] font-semibold text-xs rounded-xl cursor-pointer transition"
        >
          Tutup
        </button>
        <button
          onclick={triggerPrint}
          class="h-9 px-4 bg-white text-black hover:bg-zinc-200 font-bold text-xs rounded-xl shadow-md flex items-center space-x-1.5 cursor-pointer transition"
        >
          <svg class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor">
            <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M17 17h2a2 2 0 002-2v-4a2 2 0 00-2-2H5a2 2 0 00-2 2v4a2 2 0 002 2h2m2 4h6a2 2 0 002-2v-4H7v4a2 2 0 002 2zm8-12V5a2 2 0 00-2-2H9a2 2 0 00-2 2v4h10z" />
          </svg>
          <span>Cetak / Simpan PDF</span>
        </button>
      </div>
    </div>

    <!-- Print Paper Page Container -->
    <div class="print-page-box roster-a4-sheet {rosterLandscape ? 'is-landscape' : ''}">
      {#if rosterDays.length > 0}
        <!-- Roster 1 halaman: shared with the results booklet and Roster Bagan (Cetak) -->
        <RosterSheet
          {days}
          {tatamis}
          {categories}
          {eventName}
          {kopNama}
          {kopAlamat}
          {kopKontak}
          {kopLogo}
          fallbackDay={activeDay}
          startTime={startTimeStr}
          zoom={rosterFitZoom}
          bind:pageEl={rosterPageEl}
        />
      {/if}
    </div>
  </div>
{/if}

<!-- Conflict Details Modal -->
{#if conflictModalOpen && conflictModalItems.length > 0}
  <div
    class="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/70 backdrop-blur-xs animate-in fade-in duration-100"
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
          <h3 id="conflict-modal-title" class="text-base font-bold text-white uppercase tracking-tight">
            {conflictModalTitle} ({conflictModalItems.length})
          </h3>
        </div>
        <button onclick={() => (conflictModalOpen = false)} class="text-zinc-400 hover:text-white p-1 cursor-pointer" title="Tutup dialog" aria-label="Tutup dialog">
          <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12"/></svg>
        </button>
      </div>

      <div class="my-4 space-y-2.5 max-h-80 overflow-y-auto scrollbar-thin">
        {#each conflictModalItems as conf}
          <div class="p-3 rounded-xl bg-rose-500/[0.06] border border-rose-500/20 text-xs">
            <div class="font-bold text-rose-300 text-sm">{conf.athleteName}</div>
            <div class="mt-2 space-y-1.5 text-zinc-300">
              <div class="flex items-center justify-between gap-2">
                <span class="text-zinc-400 shrink-0">
                  Tatami {conf.tatami1Number}{#if conf.time1} <span class="font-mono text-[11px] text-rose-200/80">({conf.time1})</span>{/if}:
                </span>
                <span class="font-semibold text-white text-right">{conf.category1Name}</span>
              </div>
              <div class="flex items-center justify-between gap-2">
                <span class="text-zinc-400 shrink-0">
                  Tatami {conf.tatami2Number}{#if conf.time2} <span class="font-mono text-[11px] text-rose-200/80">({conf.time2})</span>{/if}:
                </span>
                <span class="font-semibold text-white text-right">{conf.category2Name}</span>
              </div>
            </div>
          </div>
        {/each}
      </div>

      <div class="flex justify-end pt-2">
        <button onclick={() => (conflictModalOpen = false)} class="h-9 px-4 bg-white text-black font-bold text-xs rounded-xl hover:bg-zinc-200 transition cursor-pointer">
          Tutup
        </button>
      </div>
    </div>
  </div>
{/if}

<!-- Explicit Bulletproof Confirmation Modal (Zero Premature Execution) -->
{#if showConfirmModal}
  <div
    class="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/75 backdrop-blur-xs select-none animate-in fade-in duration-150"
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
      class="bg-[#181a20] border border-white/10 rounded-2xl p-6 shadow-2xl max-w-md w-full relative animate-in zoom-in-95 duration-150 text-zinc-200"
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
          <h3 class="text-base font-bold text-white tracking-tight uppercase">
            {confirmModalConfig.title}
          </h3>
          <p class="text-xs text-zinc-300 mt-1.5 leading-relaxed break-words whitespace-pre-line">
            {confirmModalConfig.message}
          </p>
        </div>
      </div>

      <div class="flex items-center justify-end space-x-2.5 mt-6 pt-4 border-t border-white/[0.08]">
        <button
          type="button"
          onclick={closeConfirmModal}
          disabled={isConfirmLoading}
          class="h-9 px-4 bg-white/[0.06] hover:bg-white/[0.1] text-zinc-300 font-semibold text-xs rounded-xl border border-white/[0.1] transition-all disabled:opacity-50 cursor-pointer"
        >
          Batal
        </button>

        <button
          type="button"
          onclick={handleExecuteConfirmedAction}
          disabled={isConfirmLoading}
          class="h-9 px-4 {confirmModalConfig.isDestructive
            ? 'bg-rose-600 hover:bg-rose-500 text-white'
            : 'bg-white text-black hover:bg-zinc-200'} font-bold text-xs rounded-xl shadow-md transition-all active:scale-95 flex items-center space-x-1.5 disabled:opacity-50 cursor-pointer"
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
  /* A4 sheet preview for "Roster 1 halaman": 210 x 297 mm (or landscape 297 x 210 mm)
     with the 6 mm print margin, so the preview matches the printed page. */
  .roster-a4-sheet {
    width: 210mm;
    height: 297mm;
    padding: 6mm;
    margin: 0 auto;
    box-sizing: border-box;
    background: #ffffff;
    color: #0f172a;
    box-shadow: 0 10px 25px -5px rgba(0, 0, 0, 0.45);
    flex-shrink: 0;
    overflow: hidden;
  }
  .roster-a4-sheet.is-landscape {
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

    .print-page-box {
      position: static !important;
      overflow: visible !important;
      height: auto !important;
      width: 100% !important;
      max-width: 100% !important;
      box-shadow: none !important;
      border: none !important;
      background: transparent !important;
      padding: 0 !important;
      margin: 0 !important;
      display: block !important;
    }

    .print-page-box.roster-a4-sheet {
      width: 100% !important;
      height: 285mm !important;
      padding: 0 !important;
      overflow: hidden !important;
      display: block !important;
    }
    /* landscape: 210 mm minus the 6 mm margins */
    .print-page-box.roster-a4-sheet.is-landscape {
      height: 198mm !important;
    }
    /* Compact roster: never stretch the table to fill the page (the booklet roster does). */
    .roster-a4-sheet :global(.simple-roster-day-section) {
      flex: 0 0 auto !important;
      display: block !important;
    }
    .roster-a4-sheet :global(.simple-roster-table) {
      height: auto !important;
      flex: none !important;
    }
  }
</style>
