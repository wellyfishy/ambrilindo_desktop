<script lang="ts">
  import { onMount, tick } from "svelte";
  import { invoke, isHostReachable, setConnectionConfig, venueFetch, withHostParam } from "$lib/api_client";
  import { venueFromAlamat } from "$lib/venue";
  import { formatTanggalIndonesia, loadCoverSettings } from "$lib/cover_settings";
  import { initLiveSync, subscribeBracketUpdates, subscribeLiveSync } from "$lib/liveSync";

  import type {
    ActiveChannel,
    AppMode,
    BaganItem,
    CreateDemoEventResult,
    DemoEventPreset,
    DrawingCategoryInfo,
    DrawingSummary,
    DatabaseSummary,
    EventItem,
    MonitorOption,
    NetworkInfo,
    IpAvailabilityInfo,
    TatamiItem,
  } from "$lib/types";

  import LandingGateway from "$lib/components/LandingGateway.svelte";
  import ChannelSidebar from "$lib/components/ChannelSidebar.svelte";
  import TopNavbar from "$lib/components/TopNavbar.svelte";
  import TatamiManagerView from "$lib/components/TatamiManagerView.svelte";
  import BaganView from "$lib/components/BaganView.svelte";
  import RosterView from "$lib/components/RosterView.svelte";
  import SyncMonitorView from "$lib/components/SyncMonitorView.svelte";
  import DataMasterView from "$lib/components/DataMasterView.svelte";
  import SummaryJuaraView from "$lib/components/SummaryJuaraView.svelte";
  import SummaryBaganView from "$lib/components/SummaryBaganView.svelte";
  import NomorTandingView from "$lib/components/NomorTandingView.svelte";
  import TimetableEditorView from "$lib/components/TimetableEditorView.svelte";
  import FestivalRosterView from "$lib/components/FestivalRosterView.svelte";
  import WasitManagerView from "$lib/components/WasitManagerView.svelte";
  import ContingentManagerView from "$lib/components/ContingentManagerView.svelte";
  import PerguruanManagerView from "$lib/components/PerguruanManagerView.svelte";
  import PrintCenterView from "$lib/components/PrintCenterView.svelte";
  import MonitorPickerModal from "$lib/components/MonitorPickerModal.svelte";
  import PortConflictModal from "$lib/components/PortConflictModal.svelte";
  import QrCodeModal from "$lib/components/QrCodeModal.svelte";
  import AddEventModal from "$lib/components/AddEventModal.svelte";
  import DrawingBaganModal from "$lib/components/DrawingBaganModal.svelte";
  import ManualDrawingModal from "$lib/components/ManualDrawingModal.svelte";
  import DrawingFestivalModal from "$lib/components/DrawingFestivalModal.svelte";
  import BobDrawingModal from "$lib/components/BobDrawingModal.svelte";
  import VenueWebPortal from "$lib/components/VenueWebPortal.svelte";
  import LicensePanel from "$lib/components/LicensePanel.svelte";
  import { morphPage, switchPages } from "$lib/motion";
  import { startPunch } from "$lib/punch";
  import { lastHostEvent, readHostIp, readLastSession, saveLastSession } from "$lib/lastSession";
  import { hasModule, loadLicense, watchLicense, lockedMessage, openLicensePanel } from "$lib/license.svelte";
  import { guardedNavigate, leaveRequest, cancelLeave, saveAndLeave, discardAndLeave } from "$lib/unsavedGuard.svelte";

  // Application Flow State
  let appMode = $state<AppMode>("landing");
  let hostUrl = $state<string>("http://127.0.0.1:8000");
  let isBrowserClient = $state(false);

  // Discord Shell Active State
  let activeRole = $state<string>("admin_utama");

  // The role is remembered per event (server): coming back to an event restores the
  // role last used there, and a role whose tatami does not exist in the event is
  // dropped back to Admin Utama.
  const ROLES_STORAGE_KEY = "ambrilindo_roles_by_event";
  let rolesByEvent: Record<number, string> = {};

  function persistRolesByEvent() {
    try {
      sessionStorage.setItem(ROLES_STORAGE_KEY, JSON.stringify(rolesByEvent));
    } catch (_) {}
  }

  function roleLabel(role: string): string {
    return role.startsWith("admin_tatami_")
      ? `Admin Tatami ${role.replace("admin_tatami_", "")}`
      : "Admin Utama";
  }

  function isRoleValidForTatamis(role: string, list: TatamiItem[]): boolean {
    if (!role.startsWith("admin_tatami_")) return true;
    const num = parseInt(role.replace("admin_tatami_", ""), 10);
    return list.some((t) => (t.tatami_number || 1) === num);
  }

  function setRole(role: string) {
    activeRole = role;
    if (selectedEventId) {
      rolesByEvent[selectedEventId] = role;
      persistRolesByEvent();
    }
  }

  /** Applies the remembered role for `eventId`, validated against its tatamis. */
  function applyRoleForEvent(eventId: number, eventChanged: boolean) {
    const remembered = rolesByEvent[eventId] ?? (eventChanged ? "admin_utama" : activeRole);
    const previous = activeRole;
    let next = remembered;
    if (!isRoleValidForTatamis(remembered, tatamis)) {
      next = "admin_utama";
      showToast(`${roleLabel(remembered)} tidak ada di event ini. Role kembali ke Admin Utama.`);
    } else if (eventChanged && next !== previous) {
      showToast(`Role di event ini: ${roleLabel(next)}`);
    }
    activeRole = next;
    rolesByEvent[eventId] = next;
    persistRolesByEvent();
  }

  const DEFAULT_CHANNEL: ActiveChannel = {
    type: "tatami",
    id: "tatami-manager",
    name: "Tatami",
  };

  /** A bracket channel from another event must not stay open after switching. */
  function validateActiveChannel() {
    if (activeChannel.type !== "bagan") return;
    const id = activeChannel.id;
    if (typeof id === "number" && id !== 0 && !bagans.some((b) => b.id === id)) {
      activeChannel = { ...DEFAULT_CHANNEL };
    }
  }
  let activeChannel = $state<ActiveChannel>({
    type: "tatami",
    id: "tatami-manager",
    name: "Tatami",
  });

  // Tournament Data State
  let databaseSummary = $state<DatabaseSummary | null>(null);
  let selectedEventId = $state<number | null>(null);
  let tatamis = $state<TatamiItem[]>([]);
  let bagans = $state<BaganItem[]>([]);

  // Server & LAN State
  let networkInfo = $state<NetworkInfo | null>(null);
  let isServerRunning = $state(false);
  let isStartingServer = $state(false);

  // Modals State
  let portErrorModal = $state(false);
  let portErrorMessage = $state("");
  let portUsedByAmbrilindo = $state(false);
  let monitorPickerModal = $state(false);
  let qrModal = $state(false);
  let availableMonitors = $state<MonitorOption[]>([]);
  let selectedMonitorId = $state<number>(0);
  let selectedTatamiForProjection = $state<number>(1);
  let isProjecting = $state(false);
  let addEventModal = $state(false);
  let isCreatingEvent = $state(false);
  let drawingModal = $state(false);
  let manualDrawingModal = $state(false);
  let drawingFestivalModal = $state(false);
  let bobDrawingModal = $state(false);

  function openBaganById(targetId: number, fallbackName?: string) {
    const found = bagans.find((b) => b.id === targetId);
    const code = found?.kode || String(targetId).padStart(3, "0");
    handleSelectChannel({
      type: "bagan",
      id: targetId,
      name: found?.nama_bagan || fallbackName || `bagan-${targetId}`,
      subtitle: `Bagan [${code}]`,
    });
  }

  function focusDrawnBagan(opts?: { focusCategoryId?: number; focusBaganId?: number }) {
    if (opts?.focusBaganId) {
      openBaganById(opts.focusBaganId);
      return;
    }
    if (opts?.focusCategoryId) {
      const ofCategory = bagans.filter((b) => b.nomor_tanding_id === opts.focusCategoryId);
      const target = ofCategory.find((b) => b.pool === 0) ?? ofCategory[0];
      if (target) openBaganById(target.id, target.nama_bagan || undefined);
    }
  }

  function openCategoryBagan(categoryId: number, categoryName: string) {
    const ofCategory = bagans.filter((b) => b.nomor_tanding_id === categoryId);
    if (ofCategory.length === 0) {
      showToast(`Nomor tanding "${categoryName}" belum memiliki bagan (belum di-drawing).`);
      return;
    }
    const nonRepechage = ofCategory.filter((b) => !/REFERCHANGE|REPECHAGE/i.test(b.nama_bagan || ""));
    const pool = nonRepechage.length > 0 ? nonRepechage : ofCategory;
    const target = pool.find((b) => b.pool === 0) ?? pool[0];
    guardedNavigate(() => openBaganById(target.id, target.nama_bagan || categoryName));
  }

  async function handleDrawingFestivalComplete(opts?: { focusCategoryId?: number }) {
    drawingFestivalModal = false;
    if (selectedEventId) {
      await selectEvent(selectedEventId);
    }
    focusDrawnBagan(opts);
    showToast("Drawing bagan festival berhasil disimpan!");
  }

  function handleServerStopped() {
    isServerRunning = false;
    appMode = "solo";
    setConnectionConfig("solo");
    showToast("Server Host LAN dinonaktifkan. Beralih ke Mode Offline.");
  }

  // Toast State
  let toastMessage = $state<string | null>(null);

  function showToast(msg: string) {
    toastMessage = msg;
    setTimeout(() => {
      if (toastMessage === msg) toastMessage = null;
    }, 3000);
  }

  /** Drawing is a licensed module: open the license panel instead when it is locked. */
  async function openDrawing(kind: "bagan" | "festival" | "bob") {
    if (!hasModule("drawing")) await loadLicense();
    if (!hasModule("drawing")) {
      showToast(lockedMessage("drawing"));
      openLicensePanel();
      return;
    }
    if (kind === "bagan") drawingModal = true;
    else if (kind === "festival") drawingFestivalModal = true;
    else bobDrawingModal = true;
  }

  /** Manual drawing saved: reload the event and open the new bagan. */
  async function handleManualDrawingSaved(summary: DrawingSummary, category: DrawingCategoryInfo) {
    manualDrawingModal = false;
    if (selectedEventId) await selectEvent(selectedEventId);
    focusDrawnBagan({ focusCategoryId: category.id });
    showToast(`Bagan ${category.nama_nomor_tanding} disimpan (${summary.total_matches} partai).`);
  }

  async function handleDrawingComplete(opts?: { focusCategoryId?: number; focusBaganId?: number; silentToast?: boolean }) {
    if (selectedEventId) {
      await selectEvent(selectedEventId);
    }
    focusDrawnBagan(opts);
    if (!opts?.silentToast) {
      showToast("Drawing bagan turnamen berhasil disimpan!");
    }
  }

  // --- Data Loading & Mode Handlers ---

  const LOCAL_HOST_URL = "http://127.0.0.1:8000";

  /** Landing: open an event on this laptop, with the server on so other devices can join. */
  async function openHere(eventId?: number) {
    if (isStartingServer) return;
    if (eventId && eventId !== selectedEventId) await selectEvent(eventId);
    if (await startHostServer()) await enterWorkspace("host");
  }

  /** The server could not start: work on this laptop only. */
  async function openAlone() {
    portErrorModal = false;
    hostUrl = LOCAL_HOST_URL;
    setConnectionConfig("solo", LOCAL_HOST_URL);
    await enterWorkspace("solo");
  }

  /** Named only while it moves: a named element changes how everything inside it is layered. */
  let shellMoving = $state(false);
  /** Landing <-> workspace: the pressed card grows into the workspace, and back. */
  async function switchScreen(change: () => void) {
    shellMoving = true;
    document.documentElement.dataset.screen = appMode === "landing" ? "opening" : "closing";
    await tick();
    await morphPage(change, () => {
      shellMoving = false;
      delete document.documentElement.dataset.screen;
    });
  }

  async function enterWorkspace(mode: AppMode) {
    await switchScreen(() => (appMode = mode));
    // Client mode reads the host's license; solo/host read this computer's.
    await loadLicense();
  }

  async function startHostServer(): Promise<boolean> {
    isStartingServer = true;
    try {
      // The address chosen in Pengaturan, unless that network is gone today.
      const chosen = readHostIp();
      const addresses = chosen ? await invoke<{ ip: string }[]>("get_available_ips") : [];
      const selectedIp = addresses.some((a) => a.ip === chosen) ? chosen : null;
      const info = await invoke<NetworkInfo>("start_arena_server", { selectedIp });
      networkInfo = info;
      isServerRunning = true;
      portErrorModal = false;
      hostUrl = info.server_url;
      setConnectionConfig("host", info.server_url);
      return true;
    } catch (err: any) {
      portErrorMessage = typeof err === "string" ? err : err?.message || JSON.stringify(err);
      try {
        const list = await invoke<IpAvailabilityInfo[]>("check_ip_availability");
        portUsedByAmbrilindo = list.some((i) => i.status === "active_event");
      } catch (_) {
        portUsedByAmbrilindo = false;
      }
      portErrorModal = true;
      isServerRunning = false;
      return false;
    } finally {
      isStartingServer = false;
    }
  }

  async function stopServerFromLanding() {
    try {
      await invoke("stop_arena_server");
      isServerRunning = false;
      setConnectionConfig("solo");
    } catch (err) {
      console.error("Gagal menghentikan server:", err);
      showToast("Perangkat belum bisa diputuskan. Coba lagi.");
    }
  }

  /**
   * Landing: join the main laptop at `url`. `last` is the event this laptop had open there
   * before; without it the event open on the main laptop is used. Returns a message for the
   * operator when it did not work.
   */
  async function joinHost(url: string, last?: { eventId?: number; eventName?: string }): Promise<string | null> {
    const unreachable = "Laptop utama tidak menjawab. Pastikan turnamennya sudah dibuka dan Wi-Fi kedua laptop sama.";
    let health: { status?: string; event_id?: number | null; pin_required?: boolean };
    try {
      const res = await fetch(`${url}/api/health`, { signal: AbortSignal.timeout(4000), cache: "no-store" });
      health = await res.json();
      if (!res.ok || health?.status !== "ok") return unreachable;
    } catch (_) {
      return unreachable;
    }
    if (health.pin_required) {
      return "Laptop utama memakai PIN. Matikan dulu PIN Venue di laptop utama, lalu coba lagi.";
    }

    let events: EventItem[];
    setConnectionConfig("client", url);
    try {
      events = (await invoke<EventItem[]>("get_events")) || [];
    } catch (err) {
      console.error("Gagal memuat data dari laptop utama:", err);
      setConnectionConfig("solo", LOCAL_HOST_URL);
      return "Data turnamen dari laptop utama belum bisa dibuka. Coba lagi.";
    }

    hostUrl = url;
    initLiveSync(url);
    databaseSummary = { db_path: `Remote Host (${url})`, media_path: `${url}/media`, events };
    selectedEventId = null;
    tatamis = [];
    bagans = [];
    const target =
      events.find((e) => e.id === last?.eventId && e.nama_event === last?.eventName) ??
      events.find((e) => e.id === health.event_id) ??
      events[0];
    if (target) await selectEvent(target.id);
    await enterWorkspace("client");
    return null;
  }

  /** Back to the landing page. After a joined laptop, this laptop's own data is opened again. */
  async function returnToLanding() {
    const wasClient = appMode === "client";
    await switchScreen(() => {
      appMode = "landing";
      setConnectionConfig("solo", wasClient ? LOCAL_HOST_URL : undefined);
      if (!wasClient) return;
      isDbLoading = true;
      hostUrl = LOCAL_HOST_URL;
      databaseSummary = null;
      selectedEventId = null;
      tatamis = [];
      bagans = [];
    });
    if (!wasClient) return;
    // The license shown was the main laptop's.
    await Promise.all([autoMountDefaultDb(), loadLicense()]);
  }

  async function loadEventDetailsRemote(remoteUrl: string, eventId: number) {
    try {
      const [tRes, bRes] = await Promise.all([
        venueFetch(`${remoteUrl}/api/tatamis/${eventId}`),
        venueFetch(`${remoteUrl}/api/bagans/${eventId}`),
      ]);
      if (tRes.ok) {
        const tJson = await tRes.json();
        tatamis = tJson.data || [];
      }
      if (bRes.ok) {
        const bJson = await bRes.json();
        bagans = bJson.data || [];
      }
    } catch (err) {
      console.error("Gagal sinkron data remote:", err);
    }
  }

  let isDbLoading = $state(false);

  /** Opens the event last used on this laptop, or the newest one. */
  async function selectInitialEvent(summary: DatabaseSummary) {
    const event = lastHostEvent(readLastSession(), summary) ?? summary.events?.[0];
    if (event) {
      await selectEvent(event.id);
    } else {
      selectedEventId = null;
      tatamis = [];
      bagans = [];
    }
  }

  async function autoMountDefaultDb() {
    isDbLoading = true;
    try {
      const summary = await invoke<DatabaseSummary | null>("auto_mount_default_database");
      if (summary) {
        databaseSummary = summary;
        await selectInitialEvent(summary);
      }
    } catch (e) {
      console.warn("No default database mounted:", e);
    } finally {
      isDbLoading = false;
    }
  }

  async function pickAndMountDatabase() {
    try {
      const summary = await invoke<DatabaseSummary | null>("pick_and_mount_database");
      if (summary) {
        databaseSummary = summary;
        await selectInitialEvent(summary);
        showToast("File data turnamen dibuka");
      }
    } catch (err: any) {
      console.error("Gagal memuat database:", err);
      showToast("File itu tidak bisa dibuka. Pilih file data turnamen Ambrilindo.");
    }
  }

  function withFestivalBagan(list: BaganItem[], eventId: number = 1): BaganItem[] {
    const festivalBagan: BaganItem = {
      id: 0,
      event_id: eventId,
      nama_bagan: "Festival",
      nomor_tanding_id: null,
      tipe_tanding: "2",
      juara_1_id: null,
      juara_2_id: null,
      juara_3a_id: null,
      juara_3b_id: null,
      peringkat_5_id: null,
      peringkat_6_id: null,
      peringkat_7_id: null,
      peringkat_8_id: null,
      round_robin: false,
      pool: 1,
      kode: "000",
      is_bob: false,
      has_vr: false,
    };
    const result = [festivalBagan, ...list.filter((b) => b.id !== 0 && b.kode !== "000")];
    return result;
  }

  // Increments on every selectEvent call so a slow response for an event the user
  // already left cannot overwrite the data of the event now on screen.
  let eventLoadSeq = 0;
  /** Another event was chosen and its tatami and brackets are not here yet. */
  let isEventLoading = $state(false);

  async function selectEvent(eventId: number) {
    const seq = ++eventLoadSeq;
    const eventChanged = selectedEventId !== eventId;
    selectedEventId = eventId;
    if (eventChanged) isEventLoading = true;
    try {
      const [tatamiList, baganList] = await Promise.all([
        invoke<TatamiItem[]>("get_tatamis", { eventId }),
        invoke<BaganItem[]>("get_bagans", { eventId }),
      ]);
      if (seq !== eventLoadSeq) return;
      tatamis = tatamiList;
      bagans = withFestivalBagan(baganList, eventId);
    } catch (err) {
      if (seq !== eventLoadSeq) return;
      console.error("Gagal memuat data event:", err);
      // Never keep showing the previous event's tatamis and brackets under this one.
      tatamis = [];
      bagans = withFestivalBagan([], eventId);
      showToast("Gagal memuat data event. Coba pilih event lagi.");
    }
    isEventLoading = false;
    applyRoleForEvent(eventId, eventChanged);
    validateActiveChannel();
  }

  /** After an event was deleted in Data Master: drop it from the rail and move on. */
  async function handleEventDeleted(deletedId: number) {
    if (databaseSummary) {
      databaseSummary = {
        ...databaseSummary,
        events: (databaseSummary.events || []).filter((e) => e.id !== deletedId),
      };
    }
    delete rolesByEvent[deletedId];
    persistRolesByEvent();
    activeChannel = { ...DEFAULT_CHANNEL };
    const next = databaseSummary?.events?.[0];
    if (next) {
      await selectEvent(next.id);
    } else {
      eventLoadSeq++;
      isEventLoading = false;
      selectedEventId = null;
      tatamis = [];
      bagans = [];
      activeRole = "admin_utama";
      try {
        sessionStorage.removeItem("ambrilindo_event_id");
      } catch (_) {}
    }
  }

  /**
   * Re-reads the event list. Events can change outside this window (another laptop on the
   * host, a seed script, a restored backup), and the list is otherwise loaded only once.
   */
  async function refreshEventList(): Promise<EventItem[] | null> {
    if (!databaseSummary) return null;
    try {
      const list = await invoke<EventItem[]>("get_events");
      if (databaseSummary) databaseSummary = { ...databaseSummary, events: list };
      return list;
    } catch (err) {
      console.warn("Gagal memperbarui daftar event:", err);
      return null;
    }
  }

  /** Refresh the list; if the open event no longer exists, move to the first remaining one. */
  async function syncEventList() {
    const list = await refreshEventList();
    if (!list || selectedEventId === null) return;
    if (!list.some((e) => e.id === selectedEventId)) {
      await handleEventDeleted(selectedEventId);
      showToast("Event yang dibuka sudah tidak ada di database. Daftar event diperbarui.");
    }
  }

  async function handleCreateEvent(
    nama: string,
    kode?: string,
    options?: { isDemo: boolean; preset: DemoEventPreset; initialTatamis?: number }
  ): Promise<string | void> {
    isCreatingEvent = true;
    try {
      let newEv: EventItem;
      let toastMessage: string;
      const normalizedKode = kode ? kode.trim().toUpperCase() : null;

      if (options?.isDemo) {
        const res = await invoke<CreateDemoEventResult>("create_demo_event", {
          namaEvent: nama,
          nama_event: nama,
          kodeEvent: normalizedKode,
          kode_event: normalizedKode,
          preset: options.preset,
        });
        newEv = res.event;
        const baganPart = res.bagans > 0 ? `, ${res.bagans} bagan` : "";
        toastMessage = `Event demo "${newEv.nama_event}" dibuat: ${res.people ?? res.athletes} atlet, ${res.categories} kategori${baganPart}.`;
      } else {
        newEv = await invoke<EventItem>("create_event", {
          namaEvent: nama,
          kodeEvent: normalizedKode,
        });
        const requestedTatamis = Math.max(0, Math.min(12, Math.floor(options?.initialTatamis ?? 0)));
        let createdTatamis = 0;
        for (let t = 1; t <= requestedTatamis; t++) {
          try {
            await invoke("create_tatami", { eventId: newEv.id, tatamiNumber: t });
            createdTatamis++;
          } catch (tErr) {
            console.warn(`Gagal membuat Tatami ${t} awal:`, tErr);
          }
        }
        const tatamiPart = createdTatamis > 0 ? ` (${createdTatamis} tatami)` : "";
        toastMessage = `Event "${newEv.nama_event}" berhasil dibuat${tatamiPart}!`;
      }

      if (databaseSummary) {
        databaseSummary = {
          ...databaseSummary,
          events: [newEv, ...(databaseSummary.events || [])],
        };
      }
      await selectEvent(newEv.id);
      addEventModal = false;
      showToast(toastMessage);
      if (appMode === "landing") await openHere(newEv.id);
    } catch (err: any) {
      const msg = typeof err === "string" ? err : err?.message || "Gagal menambahkan event.";
      return msg;
    } finally {
      isCreatingEvent = false;
    }
  }

  /** Readable navbar/window titles for the fixed channels (other views still pass old slugs). */
  /** From top to bottom in the sidebar: a page comes in from the side of its channel. */
  const PAGE_ORDER: ActiveChannel["type"][] = [
    "tatami", "timetable", "perguruan", "contingent", "nomor_tanding", "roster", "wasit",
    "summary_bagan", "summary_juara", "cetak", "sync", "master", "bagan", "festival",
  ];

  const CHANNEL_LABELS: Partial<Record<ActiveChannel["type"], string>> = {
    tatami: "Tatami",
    roster: "Atlet",
    contingent: "Kontingen",
    perguruan: "Perguruan",
    nomor_tanding: "Nomor tanding",
    timetable: "Jadwal",
    wasit: "Wasit dan juri",
    summary_bagan: "Juara per bagan",
    summary_juara: "Juara umum",
    cetak: "Cetak",
    sync: "Sinkronisasi web",
    master: "Cadangan & Reset",
    festival: "Roster festival",
  };

  async function handleSelectChannel(channel: ActiveChannel) {
    const label = CHANNEL_LABELS[channel.type];
    if (label) channel = { ...channel, name: label };
    if (channel.type === "bagan" && (channel.id === 0 || channel.name === "Festival")) {
      const assignedTatami = activeRole.startsWith("admin_tatami_")
        ? parseInt(activeRole.replace("admin_tatami_", "")) || 1
        : 1;
      try {
        await invoke("open_control_panel_window", {
          matchId: 0,
          baganId: 0,
          tatami: assignedTatami,
        });
      } catch (err) {
        console.warn("Tauri open_control_panel_window failed, fallback window.open:", err);
        if (typeof window !== "undefined" && window.open) {
          window.open(
            withHostParam(`/control-panel?matchId=0&baganId=0&isFestival=true&tatami=${assignedTatami}`),
            "control_panel_0",
            "width=1366,height=820"
          );
        }
      }
      return;
    }
    activeChannel = channel;
  }

  // --- Projections & Modals ---

  async function openMonitorPicker(tatamiNum?: number) {
    selectedTatamiForProjection = tatamiNum ?? 1;
    try {
      const monitors = await invoke<MonitorOption[]>("get_available_monitors");
      availableMonitors = monitors;
      const secondary = monitors.find((m) => !m.is_primary);
      selectedMonitorId = secondary ? secondary.id : (monitors[0]?.id ?? 0);
      monitorPickerModal = true;
    } catch (err) {
      showToast("Gagal mendeteksi monitor: " + err);
    }
  }

  async function projectScoreboard() {
    isProjecting = true;
    try {
      await invoke("project_scoreboard", {
        monitorId: selectedMonitorId,
        tatamiNumber: selectedTatamiForProjection,
      });
      monitorPickerModal = false;
      showToast(`Scoreboard Tatami ${selectedTatamiForProjection} diproyeksikan!`);
    } catch (err: any) {
      showToast("Gagal membuka proyeksi scoreboard: " + err);
    } finally {
      isProjecting = false;
    }
  }

  let activeEvent = $derived(
    databaseSummary?.events.find((e) => e.id === selectedEventId) ?? null
  );

  let isSessionLoaded = $state(false);

  onMount(startPunch);

  onMount(async () => {
    isBrowserClient = typeof window !== "undefined" && !(window as any).__TAURI_INTERNALS__;
    // Browser devices opening the root URL only use VenueWebPortal; skip desktop host startup,
    // DB auto-mount, and desktop session toast notifications.
    if (isBrowserClient) {
      isSessionLoaded = true;
      return;
    }

    initLiveSync(hostUrl);
    void watchLicense();
    try {
      networkInfo = await invoke<NetworkInfo>("get_network_info");
    } catch (_) {}
    await autoMountDefaultDb();

    // 1. Authoritative check: Is the arena server already running in Rust process?
    let serverRunning = false;
    try {
      serverRunning = await invoke<boolean>("get_server_status");
    } catch (_) {}

    if (serverRunning) {
      appMode = "host";
      isServerRunning = true;
      if (networkInfo?.server_url) {
        hostUrl = networkInfo.server_url;
      }
      setConnectionConfig("host", hostUrl);
    } else {
      // 2. Restore previous session if working in solo or client mode
      try {
        const savedMode = sessionStorage.getItem("ambrilindo_app_mode") as AppMode | null;
        const savedHost = sessionStorage.getItem("ambrilindo_host_url");
        if (savedHost) {
          hostUrl = savedHost;
        }
        if (savedMode && savedMode !== "landing") {
          setConnectionConfig(savedMode, hostUrl);
          appMode = savedMode;
        }
      } catch (_) {}
    }

    try {
      const savedEventId = sessionStorage.getItem("ambrilindo_event_id");
      const savedChannel = sessionStorage.getItem("ambrilindo_active_channel");
      const savedRole = sessionStorage.getItem("ambrilindo_active_role");
      const savedRoles = sessionStorage.getItem(ROLES_STORAGE_KEY);

      if (savedRoles) {
        try {
          rolesByEvent = { ...rolesByEvent, ...JSON.parse(savedRoles) };
        } catch (_) {}
      }
      const eid = savedEventId ? parseInt(savedEventId, 10) : NaN;
      // Sessions saved before roles were remembered per event.
      if (!isNaN(eid) && savedRole && rolesByEvent[eid] === undefined) {
        rolesByEvent[eid] = savedRole;
      }
      if (savedChannel) {
        try {
          let restored: ActiveChannel = JSON.parse(savedChannel);
          // The "Buku hasil" channel was folded into "Cetak".
          if ((restored.type as string) === "buku_hasil") restored = { type: "cetak", id: "cetak", name: "Cetak" };
          const restoredLabel = CHANNEL_LABELS[restored.type];
          activeChannel = restoredLabel ? { ...restored, name: restoredLabel } : restored;
        } catch (_) {}
      }
      // Skip an event that no longer exists (deleted or re-created under a new id meanwhile);
      // the first event selected by autoMountDefaultDb stays open instead.
      const eventStillExists = !databaseSummary || databaseSummary.events.some((e) => e.id === eid);
      if (!isNaN(eid) && eventStillExists) {
        // Also validates the restored role and channel against this event.
        await selectEvent(eid);
      }
    } catch (_) {}

    isSessionLoaded = true;
  });

  // Operator tambahan: when the LAN host goes away, leave it. A laptop running a match
  // (a Control Panel window is open) keeps going until that window closes; if the host
  // comes back before then, nothing happens and the result saves as usual.
  const HOST_CHECK_MS = 4000;
  const HOST_FAILS_BEFORE_KICK = 3;
  let hostFailCount = 0;
  let hostCheckBusy = false;
  let hostOfflineWaiting = $state(false);

  async function openControlPanelCount(): Promise<number> {
    try {
      const { getAllWebviewWindows } = await import("@tauri-apps/api/webviewWindow");
      const wins = await getAllWebviewWindows();
      return wins.filter((w) => w.label.startsWith("control-panel-")).length;
    } catch {
      return 0;
    }
  }

  function leaveOfflineHost() {
    hostFailCount = 0;
    hostOfflineWaiting = false;
    void returnToLanding();
    showToast("Laptop utama terputus. Gabung lagi setelah laptop utama menyala.");
  }

  async function checkHost() {
    if (hostCheckBusy) return;
    hostCheckBusy = true;
    try {
      if (await isHostReachable()) {
        if (hostOfflineWaiting) showToast("Laptop utama tersambung kembali");
        hostFailCount = 0;
        hostOfflineWaiting = false;
        return;
      }
      hostFailCount += 1;
      if (hostFailCount < HOST_FAILS_BEFORE_KICK) return;
      if ((await openControlPanelCount()) > 0) {
        hostOfflineWaiting = true;
        return;
      }
      if (appMode === "client") leaveOfflineHost();
    } finally {
      hostCheckBusy = false;
    }
  }

  $effect(() => {
    if (appMode !== "client" || isBrowserClient) return;
    hostFailCount = 0;
    hostOfflineWaiting = false;
    const timer = setInterval(checkHost, HOST_CHECK_MS);
    return () => clearInterval(timer);
  });

  // A match started, closed or was stopped on some tatami: reload the tatami rows, so the
  // running match the views fall back on matches the database again.
  $effect(() => {
    if (!isSessionLoaded) return;
    let timer: ReturnType<typeof setTimeout> | null = null;
    const unsub = subscribeLiveSync(() => {
      if (timer) clearTimeout(timer);
      timer = setTimeout(async () => {
        timer = null;
        const eventId = selectedEventId;
        if (!eventId) return;
        try {
          const list = await invoke<TatamiItem[]>("get_tatamis", { eventId });
          if (eventId === selectedEventId) tatamis = list;
        } catch (_) {}
      }, 800);
    });
    return () => {
      unsub();
      if (timer) clearTimeout(timer);
    };
  });

  // Venue & date printed on brackets: the Kop Surat "Alamat venue" + Jadwal dates / Cetak cover override.
  // Reloaded whenever a bagan is opened, so an edit in Cetak or Jadwal shows up right away.
  let eventVenue = $state("");
  let eventDate = $state("");
  $effect(() => {
    const eventId = selectedEventId;
    if (!eventId || activeChannel.type !== "bagan") return;
    invoke<{ alamat: string } | null>("get_kop_surat", { eventId })
      .then((kop) => {
        if (eventId === selectedEventId) eventVenue = venueFromAlamat(kop?.alamat);
      })
      .catch(() => {});

    const coverOverride = loadCoverSettings(eventId).tanggal?.trim();
    if (coverOverride) {
      eventDate = coverOverride;
    } else {
      invoke<{ days?: { tanggal?: string | null }[] }>("get_timetable_editor_data", { eventId })
        .then((tt) => {
          if (eventId !== selectedEventId) return;
          const dates = (tt?.days || [])
            .map((d) => (d.tanggal || "").trim())
            .filter(Boolean);
          if (dates.length === 0) {
            eventDate = "";
          } else if (dates.length === 1 || dates[0] === dates[dates.length - 1]) {
            eventDate = formatTanggalIndonesia(dates[0]);
          } else {
            eventDate = formatTanggalIndonesia(`${dates[0]} s.d ${dates[dates.length - 1]}`);
          }
        })
        .catch(() => {});
    }
  });

  // Brackets drawn, deleted or edited on another laptop: refresh this event's bracket list.
  $effect(() => {
    if (!isSessionLoaded) return;
    let timer: ReturnType<typeof setTimeout> | null = null;
    const unsub = subscribeBracketUpdates(() => {
      if (timer) clearTimeout(timer);
      timer = setTimeout(() => {
        timer = null;
        if (selectedEventId) selectEvent(selectedEventId);
      }, 600);
    });
    return () => {
      unsub();
      if (timer) clearTimeout(timer);
    };
  });

  // Pick up events added or removed elsewhere whenever the window comes back to the front.
  $effect(() => {
    if (!isSessionLoaded) return;
    const onWindowFocus = () => {
      if (document.visibilityState === "visible") syncEventList();
    };
    window.addEventListener("focus", onWindowFocus);
    document.addEventListener("visibilitychange", onWindowFocus);
    return () => {
      window.removeEventListener("focus", onWindowFocus);
      document.removeEventListener("visibilitychange", onWindowFocus);
    };
  });

  $effect(() => {
    if (!isSessionLoaded) return;
    try {
      sessionStorage.setItem("ambrilindo_app_mode", appMode);
      if (selectedEventId) {
        sessionStorage.setItem("ambrilindo_event_id", selectedEventId.toString());
      }
      sessionStorage.setItem("ambrilindo_active_channel", JSON.stringify(activeChannel));
      sessionStorage.setItem("ambrilindo_active_role", activeRole);
    } catch (_) {}
  });

  // Remember what this laptop is used for, for "Lanjutkan ..." on the landing page. Not while
  // the landing is open: it would replace the event used last with the one just loaded.
  $effect(() => {
    if (!isSessionLoaded || isBrowserClient || appMode === "landing" || !activeEvent) return;
    const event = { eventId: activeEvent.id, eventName: activeEvent.nama_event || undefined };
    if (appMode === "client") saveLastSession({ mode: "client", hostUrl, ...event });
    else saveLastSession({ mode: "host", dbPath: databaseSummary?.db_path, ...event });
  });

  // Joining laptops open the event that is open here.
  $effect(() => {
    if (!isSessionLoaded || isBrowserClient || appMode === "landing" || appMode === "client") return;
    invoke("set_host_event", {
      eventId: activeEvent?.id ?? null,
      eventName: activeEvent?.nama_event ?? null,
    }).catch(() => {});
  });
</script>

<svelte:head>
  <title>Ambrilindo — {activeChannel.name}</title>
</svelte:head>

<div style:view-transition-name={shellMoving && appMode !== "landing" ? "tournament" : undefined} class="app-shell h-dvh w-screen bg-[#0d0e12] text-zinc-200 flex overflow-hidden font-sans select-none">
  {#if isBrowserClient}
    <!-- Dedicated Web Browser Venue Mobile & Tablet Portal (auth.html inspired) -->
    <VenueWebPortal />
  {:else if appMode === "landing"}
    <!-- Mode Picker / Gateway Landing Screen for Desktop App -->
    <LandingGateway
      currentDb={databaseSummary}
      ready={isSessionLoaded && !isDbLoading}
      {isServerRunning}
      isStarting={isStartingServer}
      currentEvent={activeEvent}
      onOpenHere={openHere}
      onJoin={joinHost}
      onCreateEvent={() => (addEventModal = true)}
      onPickDatabase={pickAndMountDatabase}
      onStopServer={stopServerFromLanding}
      onHostIpChange={() => {
        if (isServerRunning) void startHostServer();
      }}
    />
  {:else}
    <!-- Discord 1:1 Workspace Layout -->

    <!-- Sidebar: event switcher + navigation (the old event rail now lives in the switcher) -->
    <ChannelSidebar
      events={databaseSummary?.events || []}
      onSelectEvent={(id) => guardedNavigate(() => selectEvent(id))}
      onAddEvent={() => (addEventModal = true)}
      {activeChannel}
      mode={appMode}
      {activeEvent}
      {tatamis}
      {bagans}
      hostAddress={appMode === "host" ? (networkInfo?.server_url || "Port 8000") : hostUrl}
      {activeRole}
      onSelectRole={(role) => {
        setRole(role);
        showToast(`Role aktif: ${roleLabel(role)}`);
      }}
      onSelectChannel={(channel) => {
        const same = channel.type === activeChannel.type && channel.id === activeChannel.id;
        if (same) handleSelectChannel(channel);
        else guardedNavigate(() => handleSelectChannel(channel));
      }}
      onOpenQrModal={() => (qrModal = true)}
      onOpenDrawingModal={() => openDrawing("bagan")}
      onOpenManualDrawing={() => (manualDrawingModal = true)}
      onOpenBobModal={() => openDrawing("bob")}
      onOpenDrawingFestivalModal={() => openDrawing("festival")}
      onFestivalFormatChanged={async (format) => {
        if (format === "bagan" && activeChannel.type === "festival") activeChannel = { ...DEFAULT_CHANNEL };
        if (selectedEventId) await selectEvent(selectedEventId);
      }}
      onNotify={showToast}
      onReturnToLanding={() =>
        guardedNavigate(() => {
          void returnToLanding();
        })}
    />

    <!-- 3. Channel Main Workspace -->
    <div class="workspace-column flex-1 flex flex-col min-w-0 bg-[#14161b] overflow-hidden">
      <!-- Top Navbar (Channel Header) -->
      <TopNavbar
        {activeChannel}
        eventName={activeEvent?.nama_event || ""}
        onServerStopped={handleServerStopped}
        onShowToast={showToast}
      />

      <!-- Main Workspace Views -->
      <main use:switchPages={PAGE_ORDER.indexOf(activeChannel.type)} class="main-content flex-1 overflow-hidden relative bg-[#14161b]">
        {#key activeChannel.type}
          <div class="page h-full">
            {#if activeChannel.type === "tatami"}
              <!-- Tatami CRUD Manager View -->
              <TatamiManagerView
                eventId={selectedEventId || 1}
                {tatamis}
                isLoading={isEventLoading}
                hostAddress={appMode === "host" ? (networkInfo?.server_url || "http://127.0.0.1:8000") : hostUrl}
                onRefreshTatamis={() => selectedEventId && selectEvent(selectedEventId)}
                onShowToast={showToast}
              />
            {:else if activeChannel.type === "bagan"}
              <!-- Visual Bracket Tree View -->
              <BaganView
                baganId={typeof activeChannel.id === "number" ? activeChannel.id : (bagans[0]?.id || 1)}
                baganName={activeChannel.name}
                baganInfo={bagans.find((b) => b.id === (typeof activeChannel.id === "number" ? activeChannel.id : (bagans[0]?.id || 1)))}
                allBagans={bagans}
                eventName={activeEvent?.nama_event || ""}
                {eventVenue}
                {eventDate}
                hostUrl={hostUrl}
                {tatamis}
                {activeRole}
                onBaganUpdated={() => selectedEventId && selectEvent(selectedEventId)}
                onSelectBagan={(id, name) => openBaganById(id, name)}
                onShowToast={showToast}
              />
            {:else if activeChannel.type === "sync"}
              <!-- Web Sync Monitor View -->
              <SyncMonitorView
                eventId={selectedEventId || 1}
                {activeEvent}
                onShowToast={showToast}
              />
            {:else if activeChannel.type === "contingent"}
              <!-- Contingents & Utusan Management View -->
              <ContingentManagerView
                eventId={selectedEventId || 1}
                eventName={activeEvent?.nama_event || ""}
                hostAddress={hostUrl}
                onNavigate={(channel) => handleSelectChannel(channel)}
                onShowToast={showToast}
              />
            {:else if activeChannel.type === "perguruan"}
              <!-- Perguruan Karate Management View -->
              <PerguruanManagerView
                eventId={selectedEventId || 1}
                eventName={activeEvent?.nama_event || ""}
                hostAddress={hostUrl}
                onNavigate={(channel) => handleSelectChannel(channel)}
                onShowToast={showToast}
              />
            {:else if activeChannel.type === "roster"}
              <!-- Athletes Roster View -->
              <RosterView
                viewType="roster"
                eventId={selectedEventId || 1}
                hostAddress={hostUrl}
                onShowToast={showToast}
                initialUtusanId={activeChannel.filter?.utusanId}
                initialPerguruanId={activeChannel.filter?.perguruanId}
                initialCategoryId={activeChannel.filter?.categoryId}
              />
            {:else if activeChannel.type === "master"}
              <!-- Tournament Data Master & Reset Control View -->
              <DataMasterView
                eventId={selectedEventId || 1}
                eventName={activeEvent?.nama_event || ""}
                onRefreshEvent={() => selectedEventId && selectEvent(selectedEventId)}
                onEventDeleted={handleEventDeleted}
                onNavigate={(channel) => handleSelectChannel(channel)}
                onShowToast={showToast}
              />
            {:else if activeChannel.type === "summary_juara"}
              <!-- Summary Juara Standings & Medalist View -->
              <SummaryJuaraView
                eventId={selectedEventId || 1}
                eventName={activeEvent?.nama_event || ""}
                hostAddress={hostUrl}
              />
            {:else if activeChannel.type === "summary_bagan"}
              <!-- Summary Bagan (Daftar Juara Seluruh Bagan) -->
              <SummaryBaganView
                eventId={selectedEventId || 1}
                eventName={activeEvent?.nama_event || ""}
                hostAddress={hostUrl}
                onOpenBobModal={() => openDrawing("bob")}
              />
            {:else if activeChannel.type === "nomor_tanding"}
              <!-- Nomor Tanding (Competition Categories & Division Management) -->
              <NomorTandingView
                eventId={selectedEventId || 1}
                eventName={activeEvent?.nama_event || ""}
                hostAddress={hostUrl}
                onNavigate={(channel) => handleSelectChannel(channel)}
                onOpenDrawingModal={() => openDrawing("bagan")}
                onOpenDrawingFestivalModal={() => openDrawing("festival")}
                onShowToast={showToast}
              />
            {:else if activeChannel.type === "timetable"}
              <!-- Timetable Editor View -->
              <TimetableEditorView
                eventId={selectedEventId || 1}
                expectedTatamis={tatamis.length}
                eventName={activeEvent?.nama_event || ""}
                hostAddress={hostUrl}
                onShowToast={showToast}
                onOpenCategoryBagan={openCategoryBagan}
              />
            {:else if activeChannel.type === "festival"}
              <!-- Festival Roster Maker View -->
              <FestivalRosterView
                eventId={selectedEventId || 1}
                onShowToast={showToast}
              />
            {:else if activeChannel.type === "wasit"}
              <!-- Referee database (assignment happens in the Tatami Manager) -->
              <WasitManagerView eventId={selectedEventId || 1} onShowToast={showToast} />
            {:else if activeChannel.type === "cetak"}
              <PrintCenterView
                eventId={selectedEventId || 1}
                eventName={activeEvent?.nama_event || ""}
                hostAddress={hostUrl}
                onShowToast={showToast}
              />
            {/if}
          </div>
        {/key}
      </main>
    </div>
  {/if}

  <!-- Modals -->
  {#if monitorPickerModal}
    <MonitorPickerModal
      tatamiNumber={selectedTatamiForProjection}
      {availableMonitors}
      {selectedMonitorId}
      {isProjecting}
      onSelectMonitor={(id) => (selectedMonitorId = id)}
      onConfirmProject={projectScoreboard}
      onClose={() => (monitorPickerModal = false)}
    />
  {/if}

  {#if portErrorModal}
    <PortConflictModal
      alreadyOpen={portUsedByAmbrilindo}
      errorMessage={portErrorMessage}
      isRetrying={isStartingServer}
      onRetry={() => openHere()}
      onContinueAlone={openAlone}
      onClose={() => (portErrorModal = false)}
    />
  {/if}

  {#if qrModal}
    <QrCodeModal
      {networkInfo}
      onClose={() => (qrModal = false)}
      onShowToast={showToast}
    />
  {/if}

  {#if addEventModal}
    <AddEventModal
      isSubmitting={isCreatingEvent}
      onConfirm={handleCreateEvent}
      onClose={() => (addEventModal = false)}
    />
  {/if}

  {#if manualDrawingModal && selectedEventId}
    <ManualDrawingModal
      eventId={selectedEventId}
      onClose={() => (manualDrawingModal = false)}
      onSuccess={handleManualDrawingSaved}
    />
  {/if}

  {#if drawingModal && selectedEventId}
    <DrawingBaganModal
      eventId={selectedEventId}
      eventName={activeEvent?.nama_event || 'Event'}
      onClose={() => (drawingModal = false)}
      onComplete={handleDrawingComplete}
      onShowToast={showToast}
    />
  {/if}

  {#if drawingFestivalModal && selectedEventId}
    <DrawingFestivalModal
      eventId={selectedEventId}
      eventName={activeEvent?.nama_event || 'Event'}
      onClose={() => (drawingFestivalModal = false)}
      onComplete={handleDrawingFestivalComplete}
      onShowToast={showToast}
    />
  {/if}

  {#if selectedEventId}
    <BobDrawingModal
      eventId={selectedEventId}
      isOpen={bobDrawingModal}
      onClose={() => (bobDrawingModal = false)}
      onSuccess={async (result) => {
        bobDrawingModal = false;
        await handleDrawingComplete({ focusBaganId: result.bagan_id, silentToast: true });
        showToast(`Bagan BOB "${result.nama_bob}" berhasil dibuat (${result.athlete_count} juara)!`);
      }}
    />
  {/if}

  {#if !isBrowserClient}
    <LicensePanel onShowToast={showToast} />
  {/if}

  <!-- Unsaved changes: ask before leaving an editor (e.g. the timetable) -->
  {#if leaveRequest.guard}
    <div
      class="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/70 backdrop-blur-xs"
      role="presentation"
      onclick={(e) => e.target === e.currentTarget && !leaveRequest.saving && cancelLeave()}
      onkeydown={(e) => e.key === "Escape" && !leaveRequest.saving && cancelLeave()}
    >
      <div class="w-full max-w-md bg-[#181a20] border border-white/10 rounded-2xl p-6 shadow-2xl" role="alertdialog" aria-modal="true" aria-labelledby="leave-title" aria-describedby="leave-desc">
        <h2 id="leave-title" class="text-base font-black text-white tracking-tight">Perubahan belum disimpan</h2>
        <p id="leave-desc" class="mt-2 text-sm text-zinc-300">
          {leaveRequest.guard.label} punya perubahan yang belum disimpan. Simpan dulu sebelum pindah?
        </p>
        <div class="flex flex-wrap items-center justify-end gap-2 mt-6">
          <button
            type="button"
            onclick={cancelLeave}
            disabled={leaveRequest.saving}
            class="h-9 px-3.5 bg-white/[0.04] text-zinc-200 border border-white/[0.1] font-semibold text-xs rounded-xl hover:bg-white/[0.08] disabled:opacity-50 mr-auto"
          >
            Tetap di sini
          </button>
          <button
            type="button"
            onclick={discardAndLeave}
            disabled={leaveRequest.saving}
            class="h-9 px-3.5 text-rose-300 border border-rose-500/30 hover:bg-rose-500/10 font-semibold text-xs rounded-xl disabled:opacity-50"
          >
            Buang perubahan
          </button>
          <button
            type="button"
            onclick={saveAndLeave}
            disabled={leaveRequest.saving}
            class="h-9 px-4 bg-white text-black hover:bg-zinc-200 font-bold text-xs rounded-xl shadow-md disabled:opacity-50"
          >
            {leaveRequest.saving ? "Menyimpan…" : "Simpan dan lanjut"}
          </button>
        </div>
      </div>
    </div>
  {/if}

  {#if hostOfflineWaiting}
    <div class="fixed top-3 left-1/2 -translate-x-1/2 z-50 bg-[#181a20] border border-amber-500/50 text-amber-200 text-xs font-semibold px-4 py-2.5 rounded-xl shadow-2xl flex items-center gap-2">
      <span class="w-1.5 h-1.5 rounded-full bg-amber-400 animate-pulse"></span>
      <span>Laptop utama terputus. Selesaikan dulu pertandingan ini. Setelah Control Panel ditutup, laptop ini kembali ke layar awal.</span>
    </div>
  {/if}

  <!-- Toast Notification Overlay -->
  {#if toastMessage}
    <div class="fixed {activeChannel?.type === 'timetable' ? 'bottom-24' : 'bottom-6'} right-6 z-50 bg-[#181a20] border border-white/[0.12] text-white font-medium text-xs px-4 py-3 rounded-xl shadow-2xl flex items-center space-x-2 animate-in slide-in-from-bottom duration-200">
      <span class="w-1.5 h-1.5 rounded-full bg-emerald-400"></span>
      <span>{toastMessage}</span>
    </div>
  {/if}
</div>
