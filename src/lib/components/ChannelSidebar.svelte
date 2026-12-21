<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { invoke, withHostParam } from "$lib/api_client";
  import { listen } from "@tauri-apps/api/event";
  import type { ActiveChannel, AppMode, BaganItem, BracketGroup, EventItem, FestivalFormat, FestivalFormatInfo, TatamiItem } from "$lib/types";
  import { initLiveSync, getLiveTatamisForBagan, runningTatamis, subscribeBracketUpdates, subscribeLiveSync } from "$lib/liveSync";
  import {
    extractDayOptions,
    extractTatamiOptions,
    filterBagansBySchedule,
    resolveDefaultBaganFilter,
    type DayFilterValue,
    type TatamiFilterValue,
  } from "$lib/baganFilter";
  import { hasModule } from "$lib/license.svelte";
  import BaganCompletionRing from "$lib/components/BaganCompletionRing.svelte";

  interface MonitorOption {
    id: number;
    name: string;
    width: number;
    height: number;
    is_primary: boolean;
    label: string;
  }

  interface Props {
    activeChannel: ActiveChannel;
    mode: AppMode;
    activeEvent: EventItem | null;
    tatamis: TatamiItem[];
    bagans: BaganItem[];
    hostAddress: string;
    activeRole: string; // "admin_utama" | "admin_tatami_1" | etc.
    onSelectRole: (role: string) => void;
    onSelectChannel: (channel: ActiveChannel) => void;
    onOpenQrModal: () => void;
    onOpenDrawingModal?: () => void;
    /** Manual drawing: free (no license), separate from the licensed random drawing. */
    onOpenManualDrawing?: () => void;
    onOpenBobModal?: () => void;
    onOpenDrawingFestivalModal?: () => void;
    /** Festival format switched (bagans may have been deleted): reload the event. */
    onFestivalFormatChanged?: (format: FestivalFormat) => void;
    onNotify?: (msg: string) => void;
    onReturnToLanding: () => void;
    /** Event switcher (replaces the old event rail). */
    events?: EventItem[];
    onSelectEvent?: (eventId: number) => void;
    onAddEvent?: () => void;
    /** Optional preloaded schedule groups (when omitted, loaded via get_bracket_groups). */
    bracketGroups?: BracketGroup[];
  }

  let {
    events = [],
    onSelectEvent,
    onAddEvent,
    bracketGroups: bracketGroupsProp = undefined,
    activeChannel,
    mode,
    activeEvent,
    tatamis,
    bagans,
    hostAddress,
    activeRole,
    onSelectRole,
    onSelectChannel,
    onOpenQrModal,
    onOpenDrawingModal,
    onOpenManualDrawing,
    onOpenBobModal,
    onOpenDrawingFestivalModal,
    onFestivalFormatChanged,
    onNotify,
    onReturnToLanding,
  }: Props = $props();

  // --- Festival format (one per event): roster 1-vs-1 OR bagan with groups of 4 ---
  let festivalFormat = $state<FestivalFormatInfo | null>(null);
  let festivalSwitchConfirm = $state(false);
  let isBaganFormat = $derived(festivalFormat?.format !== "roster");
  let isSwitchingFestival = $state(false);

  async function loadFestivalFormat(eventId: number) {
    try {
      const info = await invoke<FestivalFormatInfo>("get_festival_format", { eventId });
      if (activeEvent?.id === eventId) festivalFormat = info;
    } catch (err) {
      console.warn("Gagal memuat format festival:", err);
      festivalFormat = null;
    }
  }

  // Reload when the event changes and when festival bagans appear/disappear (drawing, delete).
  $effect(() => {
    const id = activeEvent?.id;
    void festivalBagans.length;
    if (id) loadFestivalFormat(id);
    else festivalFormat = null;
  });

  async function applyFestivalFormat(format: FestivalFormat, deleteBagans: boolean) {
    if (!activeEvent || isSwitchingFestival) return;
    isSwitchingFestival = true;
    try {
      festivalFormat = await invoke<FestivalFormatInfo>("set_festival_format", {
        eventId: activeEvent.id,
        format,
        deleteBagans,
      });
      festivalSwitchConfirm = false;
      onFestivalFormatChanged?.(format);
      onNotify?.(format === "roster" ? "Festival memakai format Roster." : "Festival memakai format Bagan Grup.");
    } catch (err: any) {
      onNotify?.(`Gagal mengganti format festival: ${err?.message || err}`);
    } finally {
      isSwitchingFestival = false;
    }
  }

  function requestFestivalFormat(format: FestivalFormat) {
    if (!festivalFormat || festivalFormat.format === format) return;
    if (format === "roster" && festivalFormat.festival_bagan_count > 0) {
      festivalSwitchConfirm = true;
      return;
    }
    applyFestivalFormat(format, false);
  }

  // Live synchronization state version for reactivity
  let liveSyncVersion = $state(0);

  // ---------------------------------------------------------------------------
  // Navigation groups (labels + icons; matched to the active channel by type)
  // ---------------------------------------------------------------------------
  type NavItem = { type: ActiveChannel["type"]; id: string; name: string; subtitle: string; icon: string };
  const ICONS = {
    tatami: "M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM13 13h7v7h-7z",
    tv: "M3 5h18v12H3zM8 21h8M12 17v4",
    users: "M16 21v-2a4 4 0 00-4-4H6a4 4 0 00-4 4v2M9 11a4 4 0 100-8 4 4 0 000 8zM22 21v-2a4 4 0 00-3-3.87M16 3.13a4 4 0 010 7.75",
    flag: "M4 22V4M4 4h13l-2 4 2 4H4",
    school: "M3 21h18M5 21V8l7-5 7 5v13M9 21v-6h6v6",
    list: "M10 6h11M10 12h11M10 18h11M4 6h1M4 12h1M4 18h1",
    calendar: "M3 5h18v16H3zM16 3v4M8 3v4M3 10h18",
    referee: "M16 11l2 2 4-4M2 21v-2a4 4 0 014-4h6a4 4 0 014 4v2M9 11a4 4 0 100-8 4 4 0 000 8z",
    trophy: "M8 21h8M12 17v4M7 4h10v5a5 5 0 01-10 0V4zM17 5h3v2a3 3 0 01-3 3M7 5H4v2a3 3 0 003 3",
    medal: "M12 15a6 6 0 100-12 6 6 0 000 12zM8.2 13.9L7 22l5-3 5 3-1.2-8.1",
    printer: "M6 9V2h12v7M6 18H4a2 2 0 01-2-2v-5a2 2 0 012-2h16a2 2 0 012 2v5a2 2 0 01-2 2h-2M6 14h12v8H6z",
    book: "M4 19.5A2.5 2.5 0 016.5 17H20V2H6.5A2.5 2.5 0 004 4.5v15zM20 17v5H6.5A2.5 2.5 0 014 19.5",
    cloud: "M17.5 19H9a7 7 0 116.71-9h1.79a4.5 4.5 0 010 9z",
    database: "M12 8c4.97 0 9-1.34 9-3s-4.03-3-9-3-9 1.34-9 3 4.03 3 9 3zM3 5v14c0 1.66 4.03 3 9 3s9-1.34 9-3V5M3 12c0 1.66 4.03 3 9 3s9-1.34 9-3",
  } as const;

  const PERSIAPAN: NavItem[] = [
    { type: "perguruan", id: "perguruans", name: "Perguruan", subtitle: "Data perguruan", icon: ICONS.school },
    { type: "contingent", id: "contingents", name: "Kontingen", subtitle: "Data kontingen dan logo", icon: ICONS.flag },
    { type: "nomor_tanding", id: "categories", name: "Nomor tanding", subtitle: "Kategori dan nomor pertandingan", icon: ICONS.list },
    { type: "roster", id: "athletes", name: "Atlet", subtitle: "Daftar atlet dan roster peserta", icon: ICONS.users },
    { type: "wasit", id: "wasit-manager", name: "Wasit dan juri", subtitle: "Data wasit dan juri", icon: ICONS.referee },
  ];
  const HASIL: NavItem[] = [
    { type: "summary_bagan", id: "summary-bagan", name: "Juara per bagan", subtitle: "Daftar juara seluruh bagan", icon: ICONS.trophy },
    { type: "summary_juara", id: "summary-juara", name: "Juara umum", subtitle: "Perolehan medali kontingen dan perguruan", icon: ICONS.medal },
    { type: "cetak", id: "cetak", name: "Cetak", subtitle: "Buku hasil dan dokumen cetak", icon: ICONS.printer },
  ];
  const PENGATURAN: NavItem[] = [
    { type: "sync", id: "cloud-sync", name: "Sinkronisasi web", subtitle: "Live sync ke ambrilindo.com", icon: ICONS.cloud },
    { type: "master", id: "master-data", name: "Cadangan & Reset", subtitle: "Cadangan database dan reset data", icon: ICONS.database },
  ];
  const TATAMI_ITEM: NavItem = { type: "tatami", id: "tatami-manager", name: "Tatami", subtitle: "Arena dan akses venue", icon: ICONS.tatami };
  const JADWAL_ITEM: NavItem = { type: "timetable", id: "timetable-editor", name: "Jadwal", subtitle: "Jadwal pertandingan", icon: ICONS.calendar };

  function selectNav(item: NavItem) {
    onSelectChannel({ type: item.type, id: item.id, name: item.name, subtitle: item.subtitle });
  }

  let liveTatamiCount = $derived(liveSyncVersion >= 0 ? runningTatamis(tatamis).length : 0);

  let collapsed = $state<Record<string, boolean>>({});
  function toggleGroup(key: string) {
    collapsed[key] = !collapsed[key];
  }

  // Event switcher
  let isEventMenuOpen = $state(false);
  function eventInitials(nama: string | null | undefined): string {
    const words = (nama || "").trim().split(/\s+/).filter(Boolean);
    if (words.length === 0) return "EV";
    if (words.length === 1) return words[0].slice(0, 2).toUpperCase();
    return (words[0][0] + words[1][0]).toUpperCase();
  }

  let collapseBagan = $state(false);
  let searchBagan = $state("");
  let isRoleDropdownOpen = $state(false);

  // Scoreboard monitor, click-triggered popover & running scoreboards
  let monitors = $state<MonitorOption[]>([]);
  let runningScoreboards = $state<number[]>([]);
  let isScoreboardMenuOpen = $state(false);
  let selectedScoreboardTatami = $state<number>(1);
  let scoreboardBtnEl = $state<HTMLElement | null>(null);
  let scoreboardFlyoutPos = $state<{ top: number; left: number }>({ top: 0, left: 268 });

  let scoreboardTatamiList = $derived(
    tatamis.length > 0
      ? tatamis.map((t) => t.tatami_number || 1)
      : [1]
  );

  let effectiveScoreboardTatami = $derived.by(() => {
    if (activeRole.startsWith("admin_tatami_")) {
      return parseInt(activeRole.replace("admin_tatami_", "")) || 1;
    }
    return scoreboardTatamiList.includes(selectedScoreboardTatami)
      ? selectedScoreboardTatami
      : scoreboardTatamiList[0];
  });

  function portal(node: HTMLElement) {
    if (typeof document !== "undefined") {
      document.body.appendChild(node);
    }
    return {
      destroy() {
        if (node.parentNode) {
          node.parentNode.removeChild(node);
        }
      },
    };
  }

  function openScoreboardMenu(el: HTMLElement) {
    const rect = el.getBoundingClientRect();
    const maxTop = typeof window !== "undefined" ? Math.max(12, window.innerHeight - 380) : rect.top;
    scoreboardFlyoutPos = {
      top: Math.min(Math.max(12, rect.top), maxTop),
      left: rect.right + 8,
    };
    if (activeRole.startsWith("admin_tatami_")) {
      selectedScoreboardTatami = parseInt(activeRole.replace("admin_tatami_", "")) || 1;
    } else if (!scoreboardTatamiList.includes(selectedScoreboardTatami)) {
      selectedScoreboardTatami = scoreboardTatamiList[0];
    }
    loadMonitors();
    refreshRunningScoreboards();
    isScoreboardMenuOpen = true;
  }

  async function refreshRunningScoreboards() {
    try {
      runningScoreboards = await invoke<number[]>("get_running_scoreboards");
    } catch (_) {}
  }

  async function handleStopScoreboard(tatamiNum: number) {
    try {
      await invoke("close_scoreboard", { tatamiNumber: tatamiNum });
      await refreshRunningScoreboards();
    } catch (err) {
      console.warn("Failed to close scoreboard:", err);
    }
  }

  async function loadMonitors() {
    try {
      monitors = await invoke("get_available_monitors");
    } catch (e) {
      console.warn("Failed to get monitors:", e);
      monitors = [{ id: 0, name: "Display 1", width: 1920, height: 1080, is_primary: true, label: "Monitor 1 (Utama)" }];
    }
  }

  async function handleLaunchScoreboard(tatamiNum: number, monitorId: number) {
    try {
      await invoke("project_scoreboard", { monitorId, tatamiNumber: tatamiNum });
      await refreshRunningScoreboards();
    } catch (err) {
      console.warn("Tauri project_scoreboard failed, fallback to window.open:", err);
      window.open(withHostParam(`/scoreboard?tatami=${tatamiNum}`), `scoreboard_tatami_${tatamiNum}`);
    } finally {
      isScoreboardMenuOpen = false;
    }
  }

  onMount(() => {
    refreshRunningScoreboards();
    let unlisten: any;
    listen("scoreboard_status_changed", () => {
      refreshRunningScoreboards();
    }).then((u) => (unlisten = u));

    initLiveSync(hostAddress);
    const unsubLive = subscribeLiveSync(() => {
      liveSyncVersion++;
    });
    const unsubBracket = subscribeBracketUpdates(() => {
      if (bracketGroupsProp === undefined && activeEvent?.id) {
        void loadBracketGroups(activeEvent.id, false);
      }
    });
    const onTimetableUpdated = () => {
      if (bracketGroupsProp === undefined && activeEvent?.id) {
        void loadBracketGroups(activeEvent.id, false);
      }
    };
    window.addEventListener("ambrilindo:timetable_updated", onTimetableUpdated);

    return () => {
      if (unlisten) unlisten();
      unsubLive();
      unsubBracket();
      window.removeEventListener("ambrilindo:timetable_updated", onTimetableUpdated);
    };
  });

  // Horizontal resizer state (resizable channel bar)
  let sidebarWidth = $state(260);
  let isResizing = $state(false);

  onMount(() => {
    try {
      const saved = localStorage.getItem("ambrilindo_sidebar_width");
      if (saved) {
        const parsed = parseInt(saved, 10);
        if (!isNaN(parsed) && parsed >= 200 && parsed <= 550) {
          sidebarWidth = parsed;
        }
      }
    } catch (_) {}
  });

  function startResizing(e: MouseEvent) {
    e.preventDefault();
    isResizing = true;
    document.body.style.userSelect = "none";
    document.body.style.cursor = "col-resize";

    const onMouseMove = (moveEvent: MouseEvent) => {
      // The sidebar starts at the window's left edge (no event rail any more).
      const newWidth = moveEvent.clientX;
      if (newWidth >= 200 && newWidth <= 550) {
        sidebarWidth = newWidth;
      }
    };

    const onMouseUp = () => {
      isResizing = false;
      document.body.style.userSelect = "";
      document.body.style.cursor = "";
      window.removeEventListener("mousemove", onMouseMove);
      window.removeEventListener("mouseup", onMouseUp);
      try {
        localStorage.setItem("ambrilindo_sidebar_width", sidebarWidth.toString());
      } catch (_) {}
    };

    window.addEventListener("mousemove", onMouseMove);
    window.addEventListener("mouseup", onMouseUp);
  }

  // --- Schedule-based Day & Tatami filter for bagans ---
  let loadedBracketGroups = $state<BracketGroup[]>([]);
  let effectiveBracketGroups = $derived(bracketGroupsProp ?? loadedBracketGroups);

  let selectedDayId = $state<DayFilterValue>("all");
  let selectedTatami = $state<TatamiFilterValue>("all");

  let dayOptions = $derived(extractDayOptions(effectiveBracketGroups));
  let tatamiOptions = $derived(extractTatamiOptions(effectiveBracketGroups));
  let hasScheduleFilter = $derived(dayOptions.length > 0 || tatamiOptions.length > 0);
  let isScheduleFilterActive = $derived(selectedDayId !== "all" || selectedTatami !== "all");

  let activeFilterSummary = $derived.by(() => {
    const parts: string[] = [];
    if (selectedDayId !== "all") {
      const d = dayOptions.find((x) => x.dayId === selectedDayId);
      parts.push(d ? d.label : "Hari terpilih");
    }
    if (selectedTatami !== "all") {
      parts.push(`Tatami ${selectedTatami}`);
    }
    return parts.join(" · ");
  });

  function resetScheduleFilter() {
    selectedDayId = "all";
    selectedTatami = "all";
  }

  let scheduleLoadSeq = 0;
  let defaultsAppliedForEventId: number | null = null;
  let defaultsHadGroups = false;
  let lastSeenRole: string | null = null;

  function applySmartDefaults(groups: BracketGroup[], role: string) {
    const defaults = resolveDefaultBaganFilter(groups, { activeRole: role });
    selectedDayId = defaults.dayId;
    selectedTatami = defaults.tatami;
  }

  async function loadBracketGroups(eventId: number, resetDefaults: boolean) {
    const seq = ++scheduleLoadSeq;
    try {
      const groups = await invoke<BracketGroup[]>("get_bracket_groups", { eventId });
      if (seq !== scheduleLoadSeq || activeEvent?.id !== eventId) return;
      const nextGroups = groups || [];
      const hadNone = loadedBracketGroups.length === 0;
      loadedBracketGroups = nextGroups;
      if (resetDefaults || (hadNone && nextGroups.length > 0)) {
        applySmartDefaults(nextGroups, activeRole);
        defaultsAppliedForEventId = eventId;
        defaultsHadGroups = nextGroups.length > 0;
        lastSeenRole = activeRole;
      } else {
        const validDays = extractDayOptions(nextGroups);
        const validTatamis = extractTatamiOptions(nextGroups);
        if (selectedDayId !== "all" && !validDays.some((d) => d.dayId === selectedDayId)) {
          selectedDayId = "all";
        }
        if (selectedTatami !== "all" && !validTatamis.some((t) => t.tatamiNumber === selectedTatami)) {
          selectedTatami = "all";
        }
      }
    } catch (err) {
      console.warn("Gagal memuat jadwal bagan:", err);
      if (seq === scheduleLoadSeq && activeEvent?.id === eventId) {
        loadedBracketGroups = [];
        if (resetDefaults) {
          selectedDayId = "all";
          selectedTatami = "all";
        }
      }
    }
  }

  // Load schedule groups when event changes (or sync defaults when external bracketGroups prop arrives)
  $effect(() => {
    const evId = activeEvent?.id ?? null;
    const propGroups = bracketGroupsProp;
    untrack(() => {
      if (propGroups !== undefined) {
        const isNewEvent = defaultsAppliedForEventId !== evId;
        const firstPopulated = !defaultsHadGroups && propGroups.length > 0;
        if (isNewEvent || firstPopulated) {
          applySmartDefaults(propGroups, activeRole);
          defaultsAppliedForEventId = evId;
          defaultsHadGroups = propGroups.length > 0;
          lastSeenRole = activeRole;
        }
        return;
      }
      if (!evId) {
        loadedBracketGroups = [];
        selectedDayId = "all";
        selectedTatami = "all";
        defaultsAppliedForEventId = null;
        defaultsHadGroups = false;
        return;
      }
      const isNewEvent = defaultsAppliedForEventId !== evId;
      void loadBracketGroups(evId, isNewEvent);
    });
  });

  // Refresh schedule silently when brackets are drawn/removed on the active event
  $effect(() => {
    const evId = activeEvent?.id ?? null;
    const count = bagans.length;
    if (bracketGroupsProp !== undefined || !evId || count === 0) return;
    untrack(() => {
      if (defaultsAppliedForEventId === evId) {
        void loadBracketGroups(evId, false);
      }
    });
  });

  // Adapt Tatami filter automatically when operator switches role (Admin Utama <-> Admin Tatami N)
  $effect(() => {
    const role = activeRole;
    untrack(() => {
      if (lastSeenRole === null) {
        lastSeenRole = role;
        return;
      }
      if (role !== lastSeenRole) {
        lastSeenRole = role;
        const defaults = resolveDefaultBaganFilter(effectiveBracketGroups, { activeRole: role });
        selectedTatami = defaults.tatami;
      }
    });
  });

  // Separate Open / Prestasi bagans and Festival bagans
  let openBagans = $derived(
    bagans.filter(
      (b) => b.id !== 0 && b.kode !== "000" && !(b.nama_bagan || "").toUpperCase().includes("FESTIVAL")
    )
  );

  let festivalBagans = $derived(
    bagans.filter(
      (b) => b.id !== 0 && b.kode !== "000" && (b.nama_bagan || "").toUpperCase().includes("FESTIVAL")
    )
  );

  let scheduleOpenBagans = $derived(
    filterBagansBySchedule(openBagans, effectiveBracketGroups, selectedDayId, selectedTatami)
  );

  let filteredOpenBagans = $derived(
    scheduleOpenBagans.filter(
      (b) =>
        (b.nama_bagan || "").toLowerCase().includes(searchBagan.toLowerCase()) ||
        (b.kode || "").toLowerCase().includes(searchBagan.toLowerCase())
    )
  );

  let collapseFestival = $state(false);
  let searchFestival = $state("");

  let scheduleFestivalBagans = $derived(
    filterBagansBySchedule(festivalBagans, effectiveBracketGroups, selectedDayId, selectedTatami)
  );

  let filteredFestivalBagans = $derived(
    scheduleFestivalBagans.filter(
      (b) =>
        (b.nama_bagan || "").toLowerCase().includes(searchFestival.toLowerCase()) ||
        (b.kode || "").toLowerCase().includes(searchFestival.toLowerCase())
    )
  );

  let activeRoleLabel = $derived.by(() => {
    if (activeRole.startsWith("admin_tatami_")) {
      const num = activeRole.replace("admin_tatami_", "");
      return `Admin Tatami ${num}`;
    }
    return "Admin Utama";
  });

  type BaganProgressStatus = "idle" | "running" | "done";

  function baganProgressStatus(
    finished: number,
    total: number,
    hasPodium: boolean,
    hasRunningTatami: boolean
  ): BaganProgressStatus {
    if ((total > 0 && finished >= total) || (total === 0 && hasPodium)) {
      return "done";
    }
    if (finished > 0 || hasRunningTatami) {
      return "running";
    }
    return "idle";
  }

  function baganRowClasses(status: BaganProgressStatus, isActive: boolean): string {
    if (status === "done") {
      return isActive
        ? "bg-emerald-500/[0.22] border-emerald-400/60 shadow-sm ring-1 ring-emerald-400/25"
        : "bg-emerald-500/[0.10] border-emerald-500/[0.18] hover:bg-emerald-500/[0.16] hover:border-emerald-500/[0.30]";
    }
    if (status === "running") {
      return isActive
        ? "bg-amber-500/[0.24] border-amber-400/60 shadow-sm ring-1 ring-amber-400/25"
        : "bg-amber-500/[0.11] border-amber-500/[0.20] hover:bg-amber-500/[0.18] hover:border-amber-500/[0.32]";
    }
    return isActive
      ? "bg-red-500/[0.22] border-red-400/60 shadow-sm ring-1 ring-red-400/25"
      : "bg-red-500/[0.10] border-red-500/[0.18] hover:bg-red-500/[0.16] hover:border-red-500/[0.30]";
  }
</script>

<!-- The role menu says "ESC untuk tutup"; make it true (also closes the scoreboard flyout). -->
<svelte:window
  onkeydown={(e) => {
    if (e.key !== "Escape") return;
    if (isRoleDropdownOpen) isRoleDropdownOpen = false;
    if (isEventMenuOpen) isEventMenuOpen = false;
    if (isScoreboardMenuOpen) {
      isScoreboardMenuOpen = false;
    }
  }}
/>

<aside
  style="width: {sidebarWidth}px;"
  class="no-print bg-[#111216] flex flex-col justify-between shrink-0 select-none z-30 border-r border-white/[0.08] font-sans relative"
>
  <!-- Event switcher -->
  <div class="relative h-14 border-b border-white/[0.08] px-2 flex items-center">
    <button
      type="button"
      onclick={() => (isEventMenuOpen = !isEventMenuOpen)}
      aria-haspopup="menu"
      aria-expanded={isEventMenuOpen}
      class="w-full flex items-center gap-2.5 px-2 py-1.5 rounded-lg hover:bg-white/[0.05] transition text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/40"
    >
      <span class="w-8 h-8 rounded-lg bg-red-600/15 border border-red-500/30 text-red-300 text-[11px] font-mono font-bold flex items-center justify-center shrink-0">
        {eventInitials(activeEvent?.nama_event)}
      </span>
      <span class="flex-1 min-w-0">
        <span class="block text-[13px] font-bold text-white truncate" title={activeEvent?.nama_event || ""}>{activeEvent?.nama_event || "Pilih event"}</span>
        <span class="block text-[11px] text-zinc-500 truncate">{activeEvent?.kode_event || "Lokal"} · {tatamis.length} tatami</span>
      </span>
      <svg class="w-4 h-4 text-zinc-500 shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M8 9l4-4 4 4M16 15l-4 4-4-4" /></svg>
    </button>

    {#if isEventMenuOpen}
      <button type="button" class="fixed inset-0 z-40 cursor-default" onclick={() => (isEventMenuOpen = false)} tabindex="-1" aria-label="Tutup menu event"></button>
      <div role="menu" class="absolute top-[52px] left-2 right-2 z-50 bg-[#181a20] border border-white/[0.14] rounded-xl shadow-2xl p-1.5 max-h-[70vh] overflow-y-auto">
        <p class="px-2.5 pt-1 pb-1.5 text-[11px] font-semibold text-zinc-500">Event</p>
        {#each events as ev (ev.id)}
          {@const current = ev.id === activeEvent?.id}
          <button
            type="button"
            role="menuitemradio"
            aria-checked={current}
            onclick={() => {
              isEventMenuOpen = false;
              if (!current) onSelectEvent?.(ev.id);
            }}
            class="w-full flex items-center gap-2.5 px-2.5 py-2 rounded-lg text-left text-[13px] transition {current ? 'bg-white/[0.08] text-white font-semibold' : 'text-zinc-300 hover:bg-white/[0.05] hover:text-white'}"
          >
            <span class="w-6 h-6 rounded-md bg-white/[0.06] border border-white/[0.08] text-[10px] font-mono font-bold text-zinc-300 flex items-center justify-center shrink-0">{eventInitials(ev.nama_event)}</span>
            <span class="flex-1 min-w-0 truncate" title={ev.nama_event || ""}>{ev.nama_event || `Event ${ev.id}`}</span>
            {#if current}
              <svg class="w-4 h-4 text-emerald-400 shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M5 13l4 4L19 7" /></svg>
            {/if}
          </button>
        {:else}
          <p class="px-2.5 py-2 text-[13px] text-zinc-500">Belum ada event</p>
        {/each}
        <div class="border-t border-white/[0.08] mt-1.5 pt-1.5 space-y-0.5">
          {#if onAddEvent}
            <button
              type="button"
              role="menuitem"
              onclick={() => {
                isEventMenuOpen = false;
                onAddEvent?.();
              }}
              class="w-full flex items-center gap-2.5 px-2.5 py-2 rounded-lg text-left text-[13px] text-zinc-300 hover:bg-white/[0.05] hover:text-white transition"
            >
              <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M12 5v14M5 12h14" /></svg>
              Tambah event
            </button>
          {/if}
          <button
            type="button"
            role="menuitem"
            onclick={() => {
              isEventMenuOpen = false;
              onReturnToLanding();
            }}
            class="w-full flex items-center gap-2.5 px-2.5 py-2 rounded-lg text-left text-[13px] text-zinc-300 hover:bg-white/[0.05] hover:text-white transition"
          >
            <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M10.5 19.5L3 12m0 0l7.5-7.5M3 12h18" /></svg>
            Kembali ke layar awal
          </button>
        </div>
      </div>
    {/if}
  </div>

  {#snippet navIcon(d: string)}
    <svg class="w-4 h-4 shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d={d} /></svg>
  {/snippet}

  {#snippet navButton(item: NavItem, badge: string = "")}
    {@const active = activeChannel.type === item.type}
    <button
      type="button"
      onclick={() => selectNav(item)}
      aria-current={active ? "page" : undefined}
      class="w-full h-8 flex items-center gap-2.5 px-2.5 rounded-lg text-[13px] transition focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/40 {active ? 'bg-white/[0.08] text-white font-semibold' : 'text-zinc-400 hover:bg-white/[0.04] hover:text-zinc-100'}"
    >
      {@render navIcon(item.icon)}
      <span class="flex-1 min-w-0 truncate text-left">{item.name}</span>
      {#if badge}<span class="text-[11px] text-zinc-500 shrink-0">{badge}</span>{/if}
    </button>
  {/snippet}

  {#snippet groupHeader(key: string, label: string)}
    <button
      type="button"
      onclick={() => toggleGroup(key)}
      aria-expanded={!collapsed[key]}
      class="w-full flex items-center justify-between px-2.5 py-1 text-[11px] font-semibold text-zinc-500 hover:text-zinc-300 transition rounded-md focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/40"
    >
      <span>{label}</span>
      <svg class="w-3.5 h-3.5 transition-transform {collapsed[key] ? '-rotate-90' : ''}" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M19 9l-7 7-7-7" /></svg>
    </button>
  {/snippet}

  <!-- Channel Navigation (Scrollable) -->
  <div class="flex-1 overflow-y-auto overflow-x-hidden px-2 py-3 space-y-4 scrollbar-thin">
    <!-- Pertandingan -->
    <div>
      {@render groupHeader("pertandingan", "Pertandingan")}
      {#if !collapsed["pertandingan"]}
        <div class="mt-1 space-y-0.5">
          {@render navButton(TATAMI_ITEM, liveTatamiCount > 0 ? `${liveTatamiCount} live` : `${tatamis.length}`)}
          {@render navButton(JADWAL_ITEM)}

          <!-- Scoreboard (click-triggered popover: pick tatami & monitor in one stable panel) -->
          <div bind:this={scoreboardBtnEl} class="relative">
            <button
              type="button"
              onclick={() => {
                if (!scoreboardBtnEl) return;
                if (isScoreboardMenuOpen) {
                  isScoreboardMenuOpen = false;
                } else {
                  openScoreboardMenu(scoreboardBtnEl);
                }
              }}
              aria-haspopup="dialog"
              aria-expanded={isScoreboardMenuOpen}
              class="w-full h-8 flex items-center gap-2.5 px-2.5 rounded-lg text-[13px] transition cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/40 {isScoreboardMenuOpen
                ? 'bg-white/[0.08] text-white font-semibold'
                : 'text-zinc-400 hover:bg-white/[0.04] hover:text-zinc-100'}"
            >
              {@render navIcon(ICONS.tv)}
              <span class="flex-1 min-w-0 truncate text-left">Scoreboard</span>
              {#if runningScoreboards.length > 0}
                <span class="flex items-center gap-1 text-[11px] text-red-300 shrink-0">
                  <span class="w-1.5 h-1.5 rounded-full bg-red-500" aria-hidden="true"></span>
                  {runningScoreboards.length} tampil
                </span>
              {:else}
                <svg class="w-3.5 h-3.5 text-zinc-600 shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M9 5l7 7-7 7" /></svg>
              {/if}
            </button>

            {#if isScoreboardMenuOpen}
              {@const targetTatami = effectiveScoreboardTatami}
              {@const isTargetRunning = runningScoreboards.includes(targetTatami)}
              <button
                use:portal
                type="button"
                class="fixed inset-0 z-[9998] cursor-default"
                onclick={() => (isScoreboardMenuOpen = false)}
                tabindex="-1"
                aria-label="Tutup menu scoreboard"
              ></button>
              <div
                use:portal
                role="dialog"
                aria-label="Proyeksi Scoreboard"
                style="top: {scoreboardFlyoutPos.top}px; left: {scoreboardFlyoutPos.left}px;"
                class="fixed z-[9999] bg-[#181a20] border border-white/[0.14] rounded-xl shadow-2xl p-3 w-72 text-xs font-sans space-y-3 animate-in fade-in zoom-in-95 duration-100"
              >
                <div class="flex items-center justify-between border-b border-white/[0.08] pb-2">
                  <div class="flex items-center gap-2">
                    <span class="text-[11px] font-bold uppercase tracking-wider text-white">Proyeksi Scoreboard</span>
                    {#if runningScoreboards.length > 0}
                      <span class="px-1.5 py-0.5 rounded bg-red-500/15 border border-red-500/30 text-[10px] font-mono font-bold text-red-300">
                        {runningScoreboards.length} aktif
                      </span>
                    {/if}
                  </div>
                  <button
                    type="button"
                    onclick={() => (isScoreboardMenuOpen = false)}
                    class="w-6 h-6 rounded-md text-zinc-400 hover:text-white hover:bg-white/[0.08] flex items-center justify-center transition cursor-pointer"
                    aria-label="Tutup"
                  >
                    <svg class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true">
                      <path stroke-linecap="round" stroke-linejoin="round" d="M6 18L18 6M6 6l12 12" />
                    </svg>
                  </button>
                </div>

                {#if activeRole === "admin_utama"}
                  <div class="space-y-1.5">
                    <span class="text-[10px] font-mono font-bold uppercase tracking-wider text-zinc-500 block">1. Pilih Tatami</span>
                    <div class="flex flex-wrap gap-1.5 max-h-24 overflow-y-auto pr-0.5">
                      {#each scoreboardTatamiList as tNum (tNum)}
                        {@const selected = targetTatami === tNum}
                        {@const isRunning = runningScoreboards.includes(tNum)}
                        <button
                          type="button"
                          onclick={() => (selectedScoreboardTatami = tNum)}
                          class="h-7 px-2.5 rounded-lg text-[11px] font-semibold transition inline-flex items-center gap-1.5 cursor-pointer {selected
                            ? 'bg-white text-black font-bold shadow-sm'
                            : 'bg-[#111216] text-zinc-300 border border-white/[0.08] hover:border-white/25 hover:text-white'}"
                        >
                          {#if isRunning}
                            <span class="w-1.5 h-1.5 rounded-full {selected ? 'bg-red-600' : 'bg-red-500'}" aria-label="Aktif"></span>
                          {/if}
                          <span>Tatami {tNum}</span>
                        </button>
                      {/each}
                    </div>
                  </div>
                {/if}

                <div class="space-y-1.5">
                  <div class="flex items-center justify-between gap-2">
                    <span class="text-[10px] font-mono font-bold uppercase tracking-wider text-zinc-400">
                      {activeRole === "admin_utama" ? `2. Monitor · Tatami ${targetTatami}` : `Monitor · Tatami ${targetTatami}`}
                    </span>
                    {#if isTargetRunning}
                      <button
                        type="button"
                        onclick={() => handleStopScoreboard(targetTatami)}
                        class="px-2 py-0.5 rounded-md bg-rose-600 hover:bg-rose-500 text-white font-mono text-[10px] font-bold tracking-wider inline-flex items-center gap-1 shadow transition active:scale-95 cursor-pointer"
                        title="Hentikan & Tutup Scoreboard Tatami {targetTatami}"
                      >
                        <span class="w-1.5 h-1.5 bg-white rounded-xs" aria-hidden="true"></span>
                        <span>STOP</span>
                      </button>
                    {/if}
                  </div>

                  {#if monitors.length === 0}
                    <div class="px-2.5 py-2 text-zinc-500 text-[11px] bg-[#111216] rounded-lg border border-white/[0.06]">
                      Memuat daftar monitor…
                    </div>
                  {:else}
                    <div class="space-y-1 max-h-44 overflow-y-auto pr-0.5">
                      {#each monitors as mon (mon.id)}
                        <button
                          type="button"
                          onclick={() => handleLaunchScoreboard(targetTatami, mon.id)}
                          class="w-full text-left px-2.5 py-2 rounded-lg bg-[#111216] hover:bg-white/[0.09] border border-white/[0.08] hover:border-white/25 text-zinc-200 hover:text-white transition flex items-center justify-between gap-2 cursor-pointer"
                        >
                          <span class="min-w-0">
                            <span class="block font-semibold text-white truncate">
                              {mon.name} {mon.is_primary ? "(Utama)" : "(Eksternal)"}
                            </span>
                            <span class="block text-[10px] font-mono text-zinc-500">{mon.width}×{mon.height}</span>
                          </span>
                          <span class="text-[10px] font-semibold text-zinc-400 shrink-0">Tampilkan →</span>
                        </button>
                      {/each}
                    </div>
                  {/if}
                </div>
              </div>
            {/if}
          </div>
        </div>
      {/if}
    </div>

    <!-- Persiapan -->
    <div>
      {@render groupHeader("persiapan", "Persiapan")}
      {#if !collapsed["persiapan"]}
        <div class="mt-1 space-y-0.5">
          {#each PERSIAPAN as item (item.id)}
            {@render navButton(item)}
          {/each}
        </div>
      {/if}
    </div>

    <!-- Hasil -->
    <div>
      {@render groupHeader("hasil", "Hasil")}
      {#if !collapsed["hasil"]}
        <div class="mt-1 space-y-0.5">
          {#each HASIL as item (item.id)}
            {@render navButton(item)}
          {/each}
        </div>
      {/if}
    </div>

    <!-- Pengaturan -->
    <div>
      {@render groupHeader("pengaturan", "Pengaturan")}
      {#if !collapsed["pengaturan"]}
        <div class="mt-1 space-y-0.5">
          {#each PENGATURAN as item (item.id)}
            {@render navButton(item)}
          {/each}
        </div>
      {/if}
    </div>

    <!-- Shared Schedule Filter (applies to both Prestasi Bagan & Festival Bagan) -->
    {#if hasScheduleFilter && (openBagans.length > 0 || festivalBagans.length > 0)}
      <div class="pt-2 border-t border-white/[0.06]">
        <div class="flex items-center justify-between px-2.5 pb-1">
          <span class="text-[10px] font-semibold uppercase tracking-wider text-zinc-500">Filter Jadwal Bagan</span>
          {#if isScheduleFilterActive}
            <button
              type="button"
              onclick={resetScheduleFilter}
              class="text-[10px] font-semibold text-zinc-400 hover:text-white transition cursor-pointer"
            >
              Reset
            </button>
          {/if}
        </div>
        <div class="p-2 rounded-lg bg-black/30 border border-white/[0.08] space-y-1.5">
          {#if dayOptions.length > 0}
            <div class="flex items-start gap-1.5">
              <span class="text-[10px] font-medium text-zinc-500 w-[34px] shrink-0 pt-[3px]">Hari</span>
              <div class="flex items-center flex-wrap gap-1 flex-1 min-w-0">
                <button
                  type="button"
                  onclick={() => (selectedDayId = "all")}
                  class="px-1.5 py-0.5 rounded-md text-[10px] leading-tight transition cursor-pointer {selectedDayId === 'all'
                    ? 'bg-white text-black font-bold border border-transparent'
                    : 'bg-white/[0.04] text-zinc-400 hover:text-white hover:bg-white/[0.09] border border-white/[0.06]'}"
                >
                  All
                </button>
                {#each dayOptions as d (d.dayId)}
                  <button
                    type="button"
                    onclick={() => (selectedDayId = d.dayId)}
                    title={d.date ? `${d.label} (${d.date}${d.isToday ? ' · Hari ini' : ''})` : d.label}
                    class="px-1.5 py-0.5 rounded-md text-[10px] leading-tight transition cursor-pointer inline-flex items-center gap-1 {selectedDayId === d.dayId
                      ? 'bg-white text-black font-bold border border-transparent'
                      : 'bg-white/[0.04] text-zinc-400 hover:text-white hover:bg-white/[0.09] border border-white/[0.06]'}"
                  >
                    <span>{d.label}</span>
                    {#if d.isToday}
                      <span
                        class="w-1.5 h-1.5 rounded-full {selectedDayId === d.dayId ? 'bg-emerald-600' : 'bg-emerald-400'}"
                        aria-label="Hari ini"
                      ></span>
                    {/if}
                  </button>
                {/each}
              </div>
            </div>
          {/if}

          {#if tatamiOptions.length > 0}
            <div class="flex items-start gap-1.5">
              <span class="text-[10px] font-medium text-zinc-500 w-[34px] shrink-0 pt-[3px]">Tatami</span>
              <div class="flex items-center flex-wrap gap-1 flex-1 min-w-0">
                <button
                  type="button"
                  onclick={() => (selectedTatami = "all")}
                  class="px-1.5 py-0.5 rounded-md text-[10px] leading-tight transition cursor-pointer {selectedTatami === 'all'
                    ? 'bg-white text-black font-bold border border-transparent'
                    : 'bg-white/[0.04] text-zinc-400 hover:text-white hover:bg-white/[0.09] border border-white/[0.06]'}"
                >
                  All
                </button>
                {#each tatamiOptions as t (t.tatamiNumber)}
                  <button
                    type="button"
                    onclick={() => (selectedTatami = t.tatamiNumber)}
                    title={t.label}
                    class="px-1.5 py-0.5 rounded-md text-[10px] leading-tight font-mono transition cursor-pointer {selectedTatami === t.tatamiNumber
                      ? 'bg-white text-black font-bold border border-transparent'
                      : 'bg-white/[0.04] text-zinc-400 hover:text-white hover:bg-white/[0.09] border border-white/[0.06]'}"
                  >
                    {t.shortLabel}
                  </button>
                {/each}
              </div>
            </div>
          {/if}
        </div>
      </div>
    {/if}

    <!-- Group 4: Bagan Kategori ({openBagans.length}) -->
    <div class="{hasScheduleFilter && (openBagans.length > 0 || festivalBagans.length > 0) ? '' : 'pt-2 border-t border-white/[0.06]'}">
      <button
        type="button"
        onclick={() => (collapseBagan = !collapseBagan)}
        aria-expanded={!collapseBagan}
        class="w-full flex items-center justify-between px-2.5 py-1 text-[11px] font-semibold text-zinc-500 hover:text-zinc-300 transition rounded-md focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/40"
      >
        <span class="whitespace-nowrap">
          Bagan ({isScheduleFilterActive ? `${filteredOpenBagans.length}/${openBagans.length}` : openBagans.length})
        </span>
        <svg class="w-3.5 h-3.5 shrink-0 transition-transform {collapseBagan ? '-rotate-90' : ''}" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M19 9l-7 7-7-7" /></svg>
      </button>

      {#if !collapseBagan}
        <div class="mt-1.5 grid {onOpenBobModal ? 'grid-cols-3' : 'grid-cols-2'} gap-1">
          <button
            type="button"
            onclick={() => onOpenManualDrawing?.()}
            title="Buat bagan prestasi dengan menempatkan atlet sendiri"
            class="h-7 px-1.5 rounded-lg text-[10.5px] font-semibold text-zinc-200 hover:text-white hover:bg-white/[0.06] border border-white/[0.12] transition flex items-center justify-center gap-1 cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/40"
          >
            <svg class="w-3 h-3 shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M4 6h6v4H4zM4 14h6v4H4zM10 8h4v8h-4M14 12h6" /></svg>
            <span class="truncate">Manual</span>
          </button>
          <button
            type="button"
            onclick={() => onOpenDrawingModal?.()}
            title="Drawing bagan prestasi otomatis"
            class="h-7 px-1.5 rounded-lg text-[10.5px] font-semibold text-amber-300 hover:text-amber-200 hover:bg-amber-400/10 border border-amber-500/25 transition flex items-center justify-center gap-1 cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-amber-300/50"
          >
            {#if !hasModule("drawing")}
              <svg class="w-3 h-3 shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-label="Terkunci"><rect x="5" y="11" width="14" height="10" rx="2" /><path d="M8 11V7a4 4 0 018 0v4" /></svg>
            {:else}
              <svg class="w-3 h-3 shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M12 5v14M5 12h14" /></svg>
            {/if}
            <span class="truncate">Drawing</span>
          </button>
          {#if onOpenBobModal}
            <button
              type="button"
              onclick={() => onOpenBobModal?.()}
              title="Himpun para juara 1 (emas) ke dalam bagan Best of the Best (BOB)"
              class="h-7 px-1.5 rounded-lg text-[10.5px] font-semibold text-amber-200 hover:text-amber-100 hover:bg-amber-500/15 border border-amber-500/30 transition flex items-center justify-center gap-1 cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-amber-300/50"
            >
              <svg class="w-3 h-3 shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M8 21h8M12 17v4M7 4h10v5a5 5 0 01-10 0V4zM17 5h3v2a3 3 0 01-3 3M7 5H4v2a3 3 0 003 3" /></svg>
              <span class="truncate">BOB</span>
            </button>
          {/if}
        </div>

        {#if openBagans.length > 5}
          <div class="mt-1.5">
            <input
              type="text"
              bind:value={searchBagan}
              placeholder="Cari bagan atau kode"
              aria-label="Cari bagan"
              class="w-full bg-black/40 text-zinc-200 text-[12.5px] px-2.5 py-1.5 rounded-lg border border-white/[0.08] focus:border-white/[0.3] outline-none select-text"
            />
          </div>
        {/if}

        <div class="mt-1.5 space-y-1">
          {#if filteredOpenBagans.length > 0}
            {#each filteredOpenBagans as bagan}
              {@const isKata = String(bagan.tipe_tanding) === '1'}
              {@const isActive = activeChannel.type === 'bagan' && activeChannel.id === bagan.id}
              {@const baganCode = bagan.kode || String(bagan.id).padStart(3, '0')}
              {@const runningTatamis = liveSyncVersion >= 0 ? getLiveTatamisForBagan(bagan.id, tatamis) : []}
              {@const totalMatches = bagan.total_matches ?? 0}
              {@const finishedMatches = bagan.finished_matches ?? 0}
              {@const hasPodium = !!(bagan.juara_1_id || bagan.juara_3a_id || bagan.juara_3b_id)}
              {@const progressStatus = baganProgressStatus(finishedMatches, totalMatches, hasPodium, runningTatamis.length > 0)}
              {@const progressHint = totalMatches > 0 ? ` — ${finishedMatches}/${totalMatches} partai selesai` : (hasPodium ? ' — Selesai' : '')}
              <button
                onclick={() =>
                  onSelectChannel({
                    type: "bagan",
                    id: bagan.id,
                    name: bagan.nama_bagan || `bagan-${bagan.id}`,
                    subtitle: `Bagan [${baganCode}]`,
                  })}
                title={`[${baganCode}] ${bagan.nama_bagan || `bagan-${bagan.id}`}${progressHint}`}
                class="w-full flex items-start gap-2.5 px-2.5 py-2 rounded-lg border text-[13px] font-medium text-white transition text-left group {baganRowClasses(progressStatus, isActive)}"
              >
                <!-- Left Column: Bagan Code Badge + Circular Completion Meter -->
                <div class="flex flex-col items-center gap-1.5 shrink-0 pt-[2px] min-w-[36px]">
                  <span class="w-full text-center font-mono text-[10px] font-bold px-1.5 py-[3px] leading-none rounded tracking-wider bg-black/35 text-white border border-white/[0.16]">
                    {baganCode}
                  </span>
                  <BaganCompletionRing
                    finished={finishedMatches}
                    total={totalMatches}
                    completedFallback={hasPodium}
                    isLive={runningTatamis.length > 0}
                    size={16}
                  />
                </div>

                <div class="flex-1 min-w-0">
                  <span class="line-clamp-2 leading-snug break-words block text-white {isActive ? 'font-bold' : 'font-medium'}">
                    {bagan.nama_bagan || `bagan-${bagan.id}`}
                  </span>
                  <div class="mt-1 flex items-center gap-1.5 flex-wrap text-[11px] leading-tight">
                    <span class="text-white/75">{isKata ? "Kata" : "Kumite"}</span>
                    {#each runningTatamis as tNum}
                      <span class="inline-flex items-center gap-1 text-amber-200 font-semibold">
                        <span class="w-1.5 h-1.5 rounded-full bg-amber-400" aria-hidden="true"></span>
                        Tatami {tNum}
                      </span>
                    {/each}
                  </div>
                </div>
              </button>
            {/each}
          {:else}
            <div class="px-3 py-2 text-[12px] text-zinc-500 space-y-1.5">
              <div>
                {#if openBagans.length === 0}
                  Belum ada bagan. Klik Drawing untuk membuat.
                {:else if isScheduleFilterActive && !searchBagan.trim()}
                  Tidak ada bagan di {activeFilterSummary}.
                {:else}
                  Bagan tidak ditemukan
                {/if}
              </div>
              {#if isScheduleFilterActive && openBagans.length > 0}
                <button
                  type="button"
                  onclick={resetScheduleFilter}
                  class="px-2 py-1 rounded-md text-[11px] font-semibold text-zinc-200 bg-white/[0.06] hover:bg-white/[0.12] border border-white/[0.1] transition cursor-pointer"
                >
                  Tampilkan semua
                </button>
              {/if}
            </div>
          {/if}
        </div>
      {/if}
    </div>

    <!-- Group 5: Festival (one format per event: Roster or Bagan Grup) -->
    <div class="pt-2 border-t border-white/[0.06]">
      <div class="flex items-center justify-between gap-2 px-2.5 py-1">
        <button
          type="button"
          onclick={() => (collapseFestival = !collapseFestival)}
          aria-expanded={!collapseFestival}
          class="flex items-center gap-1.5 text-[11px] font-semibold text-emerald-400/90 hover:text-emerald-300 transition rounded-md focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-emerald-300/50"
        >
          <span class="whitespace-nowrap">
            Festival{isBaganFormat ? ` (${isScheduleFilterActive ? `${filteredFestivalBagans.length}/${festivalBagans.length}` : festivalBagans.length})` : ""}
          </span>
          <svg class="w-3.5 h-3.5 transition-transform {collapseFestival ? '-rotate-90' : ''}" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M19 9l-7 7-7-7" /></svg>
        </button>

        {#if festivalFormat}
          <div
            class="flex items-center rounded-md border border-emerald-500/30 overflow-hidden shrink-0"
            role="radiogroup"
            aria-label="Format festival"
            title={activeRole === "admin_utama" ? "Format festival event ini" : "Format festival hanya bisa diganti Admin Utama"}
          >
            {#each [["roster", "Roster"], ["bagan", "Bagan Grup"]] as [value, label]}
              {@const selected = festivalFormat.format === value}
              <button
                type="button"
                role="radio"
                aria-checked={selected}
                disabled={activeRole !== "admin_utama" || isSwitchingFestival}
                onclick={() => requestFestivalFormat(value as FestivalFormat)}
                class="px-1.5 py-0.5 text-[9px] font-mono font-bold transition disabled:cursor-default {selected ? 'bg-emerald-500/20 text-emerald-200' : 'text-zinc-500 hover:text-emerald-300 disabled:hover:text-zinc-500'}"
              >
                {label}
              </button>
            {/each}
          </div>
        {/if}
      </div>

      {#if !collapseFestival && !isBaganFormat}
        <div class="mt-1 space-y-0.5">
          <button
            onclick={() =>
              onSelectChannel({
                type: "festival",
                id: "festival-roster",
                name: "Roster festival",
                subtitle: "Roster dan auto-pairing festival",
              })}
            class="w-full h-8 flex items-center gap-2.5 px-2.5 rounded-lg text-[13px] transition {activeChannel.type === 'festival' ? 'bg-emerald-500/15 text-emerald-200 font-semibold' : 'text-zinc-400 hover:bg-emerald-500/[0.06] hover:text-zinc-100'}"
          >
            {@render navIcon(ICONS.users)}
            <span>Roster festival</span>
          </button>
        </div>
      {/if}

      {#if !collapseFestival && isBaganFormat}
        <div class="mt-1.5">
          <button
            type="button"
            onclick={() => onOpenDrawingFestivalModal?.()}
            title="Drawing bagan festival otomatis (4 atlet per grup)"
            class="w-full px-2 py-1 rounded-lg text-[10px] font-mono font-bold text-emerald-400 hover:text-emerald-300 hover:bg-emerald-400/10 border border-emerald-500/30 transition inline-flex items-center justify-center gap-1"
          >
            {#if !hasModule("drawing")}
              <svg class="w-3 h-3" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-label="Terkunci"><rect x="5" y="11" width="14" height="10" rx="2" /><path d="M8 11V7a4 4 0 018 0v4" /></svg>
            {/if}
            + DRAWING
          </button>
        </div>
        {#if festivalBagans.length > 5}
          <div class="mt-1.5">
            <input
              type="text"
              bind:value={searchFestival}
              placeholder="Cari kategori festival..."
              class="w-full bg-black/40 text-zinc-200 text-[12px] px-2.5 py-1.5 rounded-lg border border-white/[0.08] focus:border-emerald-500/40 outline-none"
            />
          </div>
        {/if}

        <div class="mt-1.5 space-y-1">
          {#if filteredFestivalBagans.length > 0}
            {#each filteredFestivalBagans as bagan}
              {@const isKata = String(bagan.tipe_tanding) === '1'}
              {@const isActive = activeChannel.type === 'bagan' && activeChannel.id === bagan.id}
              {@const baganCode = bagan.kode || String(bagan.id).padStart(3, '0')}
              {@const poolCount = bagan.pool || 1}
              {@const runningTatamis = liveSyncVersion >= 0 ? getLiveTatamisForBagan(bagan.id, tatamis) : []}
              {@const totalMatches = bagan.total_matches ?? 0}
              {@const finishedMatches = bagan.finished_matches ?? 0}
              {@const hasPodium = !!bagan.juara_1_id}
              {@const progressStatus = baganProgressStatus(finishedMatches, totalMatches, hasPodium, runningTatamis.length > 0)}
              {@const progressHint = totalMatches > 0 ? ` — ${finishedMatches}/${totalMatches} partai selesai` : (hasPodium ? ' — Selesai' : '')}
              <button
                onclick={() =>
                  onSelectChannel({
                    type: "bagan",
                    id: bagan.id,
                    name: bagan.nama_bagan || `festival-${bagan.id}`,
                    subtitle: `Bagan Festival [${baganCode}] · ${poolCount} Grup`,
                  })}
                title={`[${baganCode}] ${bagan.nama_bagan || `festival-${bagan.id}`} (${poolCount} Grup)${progressHint}`}
                class="w-full flex items-start gap-2.5 px-2.5 py-2 rounded-lg border text-[13px] font-medium text-white transition text-left group {baganRowClasses(progressStatus, isActive)}"
              >
                <!-- Left Column: Bagan Code Badge + Circular Completion Meter -->
                <div class="flex flex-col items-center gap-1.5 shrink-0 pt-[2px] min-w-[36px]">
                  <span class="w-full text-center font-mono text-[10px] font-bold px-1.5 py-[3px] leading-none rounded tracking-wider bg-black/35 text-white border border-white/[0.16]">
                    {baganCode}
                  </span>
                  <BaganCompletionRing
                    finished={finishedMatches}
                    total={totalMatches}
                    completedFallback={hasPodium}
                    isLive={runningTatamis.length > 0}
                    size={16}
                  />
                </div>

                <!-- Title & Group Tag -->
                <div class="flex-1 min-w-0">
                  <span class="line-clamp-2 leading-snug break-words block text-white {isActive ? 'font-bold' : 'font-medium'}">
                    {bagan.nama_bagan || `festival-${bagan.id}`}
                  </span>
                  <div class="mt-1 flex items-center gap-1.5 flex-wrap text-[11px] leading-tight">
                    <span class="text-[9px] font-mono px-1.5 py-0.5 leading-none rounded bg-black/30 text-white/90 border border-white/[0.14]">
                      {poolCount} Grup
                    </span>
                    <span class="text-white/75">
                      {isKata ? 'Kata' : 'Kumite'}
                    </span>
                    {#each runningTatamis as tNum}
                      <span class="inline-flex items-center gap-1 text-amber-200 font-semibold">
                        <span class="w-1.5 h-1.5 rounded-full bg-amber-400" aria-hidden="true"></span>
                        Tatami {tNum}
                      </span>
                    {/each}
                  </div>
                </div>
              </button>
            {/each}
          {:else}
            <div class="px-3 py-2 text-[11px] text-zinc-500 space-y-1.5">
              <div>
                {#if festivalBagans.length === 0}
                  Belum ada bagan festival
                {:else if isScheduleFilterActive && !searchFestival.trim()}
                  Tidak ada festival di {activeFilterSummary}
                {:else}
                  Bagan festival tidak ditemukan
                {/if}
              </div>
              {#if isScheduleFilterActive && festivalBagans.length > 0}
                <button
                  type="button"
                  onclick={resetScheduleFilter}
                  class="px-2 py-1 rounded-md text-[10px] font-semibold text-zinc-200 bg-white/[0.06] hover:bg-white/[0.12] border border-white/[0.1] transition cursor-pointer"
                >
                  Tampilkan semua
                </button>
              {/if}
            </div>
          {/if}
        </div>
      {/if}
    </div>
  </div>

  <!-- Bottom User Profile & Role Selector (Discord Bottom-Left 56px) -->
  <div class="h-14 bg-[#0d0e12] px-3 flex items-center justify-between border-t border-white/[0.08] relative">
    <!-- Role Selector Dropdown Trigger -->
    <div class="relative flex-1 min-w-0 mr-1">
      <button
        onclick={() => (isRoleDropdownOpen = !isRoleDropdownOpen)}
        aria-haspopup="menu"
        aria-expanded={isRoleDropdownOpen}
        class="w-full flex items-center space-x-2 text-left p-1 rounded-lg hover:bg-white/[0.04] transition group"
      >
        <div class="relative shrink-0">
          <div class="w-7 h-7 rounded-lg bg-white/[0.08] border border-white/[0.1] flex items-center justify-center font-mono font-bold text-[10px] text-zinc-300">
            {activeRole.startsWith('admin_tatami_') ? `T${activeRole.replace('admin_tatami_', '')}` : 'AU'}
          </div>
          <div class="absolute -bottom-0.5 -right-0.5 w-2 h-2 rounded-full bg-emerald-500 border border-[#0d0e12]"></div>
        </div>
        <div class="truncate flex-1 min-w-0">
          <p class="text-xs font-bold text-white truncate leading-tight group-hover:text-zinc-200">
            {activeRoleLabel}
          </p>
          <p class="text-[11px] text-zinc-500 truncate leading-tight flex items-center gap-1">
            <span>Ganti peran</span>
            <svg class="w-3 h-3" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M5 15l7-7 7 7" /></svg>
          </p>
        </div>
      </button>

      <!-- Role Dropdown Menu -->
      {#if isRoleDropdownOpen}
        <!-- Backdrop to close on click outside -->
        <button
          type="button"
          class="fixed inset-0 z-40 bg-black/30 backdrop-blur-[0.5px] cursor-default"
          onclick={() => (isRoleDropdownOpen = false)}
          tabindex="-1"
          aria-label="Tutup menu role"
        ></button>

        <div
          class="absolute bottom-16 left-0 w-64 max-h-[60vh] overflow-y-auto bg-[#181a20] border border-white/[0.14] rounded-xl shadow-2xl p-1.5 space-y-1 z-50 animate-in fade-in zoom-in-95 duration-100"
        >
          <div class="px-2.5 py-1.5 text-[10px] font-mono font-bold text-zinc-400 uppercase border-b border-white/[0.08] mb-1 flex items-center justify-between">
            <span>PILIH ROLE</span>
            <span class="text-[9px] text-zinc-500 font-normal">ESC untuk tutup</span>
          </div>

          <!-- Option: Admin Utama -->
          <button
            onclick={() => {
              onSelectRole("admin_utama");
              isRoleDropdownOpen = false;
            }}
            class="w-full text-left px-2.5 py-2 rounded-lg text-xs font-medium transition flex items-center justify-between {activeRole === 'admin_utama' ? 'bg-white text-black font-bold shadow' : 'text-zinc-300 hover:bg-white/[0.06] hover:text-white'}"
          >
            <div class="flex items-center space-x-2">
              <span class="w-2 h-2 rounded-full {activeRole === 'admin_utama' ? 'bg-black' : 'bg-emerald-400'}"></span>
              <span>Admin Utama (Semua Tatami)</span>
            </div>
            {#if activeRole === 'admin_utama'}
              <span class="text-[10px] font-mono font-bold uppercase">Aktif</span>
            {/if}
          </button>

          <!-- Option per Tatami -->
          {#if tatamis.length > 0}
            <div class="pt-1 border-t border-white/[0.06] mt-1 space-y-0.5">
              <span class="px-2.5 py-1 text-[9px] font-mono uppercase text-zinc-500 block">
                ADMIN TATAMI SPESIFIK
              </span>
              {#each tatamis as tatami}
                {@const roleKey = `admin_tatami_${tatami.tatami_number || 1}`}
                <button
                  onclick={() => {
                    onSelectRole(roleKey);
                    isRoleDropdownOpen = false;
                  }}
                  class="w-full text-left px-2.5 py-2 rounded-lg text-xs font-medium transition flex items-center justify-between {activeRole === roleKey ? 'bg-white text-black font-bold shadow' : 'text-zinc-300 hover:bg-white/[0.06] hover:text-white'}"
                >
                  <div class="flex items-center space-x-2">
                    <span class="w-2 h-2 rounded-full {activeRole === roleKey ? 'bg-black' : 'bg-sky-400'}"></span>
                    <span>Admin Tatami {tatami.tatami_number}</span>
                  </div>
                  {#if activeRole === roleKey}
                    <span class="text-[10px] font-mono font-bold uppercase">Aktif</span>
                  {/if}
                </button>
              {/each}
            </div>
          {:else}
            <div class="px-2.5 py-2 text-[11px] text-zinc-500 italic">
              Belum ada tatami terdaftar di event ini
            </div>
          {/if}
        </div>
      {/if}
    </div>

    <!-- Quick Tool Button (Kembali ke layar awal lives in the Event Switcher menu above) -->
    <div class="flex items-center space-x-1 shrink-0">
      <button
        type="button"
        onclick={onOpenQrModal}
        class="p-2 rounded-lg text-zinc-400 hover:text-white hover:bg-white/[0.06] transition cursor-pointer"
        title="QR untuk tablet"
        aria-label="QR untuk tablet"
      >
        <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2">
          <rect x="3" y="3" width="7" height="7"/>
          <rect x="14" y="3" width="7" height="7"/>
          <rect x="3" y="14" width="7" height="7"/>
          <rect x="14" y="14" width="7" height="7"/>
        </svg>
      </button>
    </div>
  </div>

  <!-- Draggable Horizontal Resize Handle -->
  <button
    type="button"
    onmousedown={startResizing}
    class="absolute top-0 -right-1 w-2.5 h-full cursor-col-resize hover:bg-sky-500/40 active:bg-sky-500 transition-colors z-30 group p-0 border-0 bg-transparent focus:outline-none"
    aria-label="Resize channel sidebar"
  >
    <div class="w-[2px] h-full mx-auto {isResizing ? 'bg-sky-400' : 'group-hover:bg-sky-400/80'} transition-colors"></div>
  </button>
</aside>

{#if festivalSwitchConfirm && festivalFormat}
  <div use:portal class="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/70 backdrop-blur-xs" role="dialog" aria-modal="true" aria-labelledby="festival-switch-title">
    <div class="bg-[#181a20] border border-white/10 rounded-2xl p-6 shadow-2xl max-w-md w-full">
      <h3 id="festival-switch-title" class="text-base font-black text-white uppercase tracking-tight">Pakai Format Roster</h3>
      <p class="text-xs text-zinc-300 mt-3 leading-relaxed">
        Event ini masih punya <strong class="text-white">{festivalFormat.festival_bagan_count} bagan festival</strong>{#if festivalFormat.finished_match_count > 0}
          dengan <strong class="text-rose-300">{festivalFormat.finished_match_count} partai yang sudah selesai</strong>{/if}.
        Format Roster tidak memakai bagan, jadi semua bagan festival beserta hasilnya akan dihapus.
      </p>
      <div class="flex items-center justify-end gap-2 mt-6">
        <button
          type="button"
          onclick={() => (festivalSwitchConfirm = false)}
          disabled={isSwitchingFestival}
          class="h-9 px-3.5 bg-white/[0.04] text-zinc-200 border border-white/[0.1] font-semibold text-xs rounded-xl"
        >
          Batal
        </button>
        <button
          type="button"
          onclick={() => applyFestivalFormat("roster", true)}
          disabled={isSwitchingFestival}
          class="h-9 px-4 bg-rose-500 hover:bg-rose-400 text-white font-bold text-xs rounded-xl shadow-md disabled:opacity-50"
        >
          {isSwitchingFestival ? "Menghapus..." : "Hapus Bagan & Pakai Roster"}
        </button>
      </div>
    </div>
  </div>
{/if}
