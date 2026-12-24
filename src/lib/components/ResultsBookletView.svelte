<script lang="ts">
  import { readStartTime } from "$lib/timetable_helpers";
  import { tick, type Snippet } from "svelte";
  import { apiCall, getConnectionConfig } from "$lib/api_client";
  import type { BaganDaysResult } from "$lib/types";
  import type {
    BracketGroup,
    ResultsBookletData,
    TatamiBookletCategory,
    DetailBaganItem,
    TimetableEditorData,
  } from "$lib/types";
  import RosterSheet from "$lib/components/RosterSheet.svelte";
  import { notPlayed, readSchedule } from "$lib/roster_adapter";
  import { loadRosterData } from "$lib/roster_data";
  import { readRosterSettings } from "$lib/roster_settings";
  import { validateSchedule } from "$lib/roster_scheduler";
  import { parseTimeToMinutes } from "$lib/auto_schedule";
  import { printWithOrientation } from "$lib/print_helper";
  import { resolveMediaLogos } from "$lib/media_helper";
  import { FORKI_LOGO_DATA_URL, AMBRILINDO_LOGO_DATA_URL } from "$lib/assets_base64";
  import DaftarJuaraPrintSheet from "$lib/components/DaftarJuaraPrintSheet.svelte";
  import KlasemenMedaliPrintSheet from "$lib/components/KlasemenMedaliPrintSheet.svelte";
  import ResultCoverSheet from "$lib/components/ResultCoverSheet.svelte";
  import BracketPaperPage from "$lib/components/BracketPaperPage.svelte";
  import { computePodium, deriveBracketMeta, isFestivalName, winnersToPodium } from "$lib/bracket_layout";
  import { formatTanggalIndonesia, loadCoverSettings, resolveCoverText, signatureOf, type CoverSettings } from "$lib/cover_settings";
  import {
    buildBookletJumpItems,
    computeBookletPreviewScale,
    widestVisibleSheetPx,
    type BookletJumpItem,
    type BookletZoomMode,
  } from "$lib/bookletPreview";

  interface Props {
    eventId: number;
    eventName?: string;
    hostAddress?: string;
    /** Cover settings being edited live (from the #cetak channel). */
    coverSettings?: CoverSettings | null;
    /** Reports the event data the cover falls back to (for form placeholders). */
    onCoverDefaults?: (d: { namaEvent: string; tempat: string; tanggalRaw: string; hasEventLogo: boolean }) => void;
    /**
     * "hasil" = results booklet; "roster_bagan" = cover, the event roster and the brackets of
     * one Jadwal day + tatami (`rosterSelection`).
     */
    mode?: "hasil" | "roster_bagan";
    rosterSelection?: { dayId: number; tatamiId: number } | null;
  }

  let {
    eventId,
    eventName = "",
    hostAddress = "",
    coverSettings = null,
    onCoverDefaults,
    mode = "hasil",
    rosterSelection = null,
  }: Props = $props();

  // Jadwal: the roster page and the Day -> Tatami order of the bracket attachment
  let timetable = $state<TimetableEditorData | null>(null);
  let bracketGroups = $state<BracketGroup[]>([]);
  // Jadwal day of each bagan: Juara per bagan is listed per day
  let baganDays = $state<BaganDaysResult | null>(null);
  let rosterSettings = $derived.by(() => {
    void timetable;
    return readRosterSettings(eventId);
  });
  let rosterSchedules = $derived(
    timetable
      ? timetable.days
          .filter((d) => d.rows.length > 0)
          .map((d) => readSchedule(d, timetable!.tatamis, timetable!.categories, parseTimeToMinutes(readStartTime(eventId)), parseTimeToMinutes(rosterSettings.targetEnd)))
      : []
  );
  let rosterProblems = $derived(validateSchedule(rosterSchedules, { sameCohortRestBufferMin: rosterSettings.restMin }).checks.filter((c) => !c.ok));
  let rosterMerged = $derived(new Map((timetable?.categories ?? []).flatMap((c) => (c.merged_names ? [[c.id, c.merged_names] as const] : []))));
  let rosterHasDays = $derived(!!timetable && timetable.days.some((d) => d.rows.length > 0));
  let rosterKopLogo = $derived.by(() => {
    const path = timetable?.kop_surat?.logo;
    if (!path) return null;
    return logoMap[path] || (path.startsWith("data:") || path.startsWith("http") || path.startsWith("/img/") ? path : null);
  });
  let selectedGroup = $derived(
    rosterSelection
      ? bracketGroups.find((g) => g.day_id === rosterSelection.dayId && g.tatami_id === rosterSelection.tatamiId) ?? null
      : null
  );

  /** The category of this bracket has a referchange bracket (it decides the bronze). */
  function hasRepechage(baganName: string): boolean {
    const isRep = (n: string) => /REFERCHANGE|REPECHAGE/i.test(n);
    if (isRep(baganName)) return false;
    const base = baganName.replace(/\s*-\s*FINAL\s*$/i, "").replace(/\s*-\s*POOL\s+\w+\s*$/i, "").trim().toUpperCase();
    return (bookletData?.category_brackets ?? []).some((b) => {
      const n = (b.bagan_nama || b.category_name || "").toUpperCase();
      return isRep(n) && n.replace(/\s*-\s*(REFERCHANGE|REPECHAGE)\s*$/, "").trim() === base;
    });
  }

  function groupTitle(g: { day_label: string; tatami_number: number }): string {
    return `${g.day_label.toUpperCase()} - TATAMI ${g.tatami_number}`;
  }

  type LampiranItem =
    | { kind: "cover"; key: string; group: BracketGroup }
    | { kind: "bracket"; key: string; b: TatamiBookletCategory };

  /**
   * Bracket pages in roster order: Day 1 Tatami 1 (Jadwal row order), Day 1 Tatami 2, ...,
   * each group behind its own cover. Results booklet: a bracket prints once (first group
   * that plays it); brackets on no Jadwal day come last. Roster Bagan: the chosen group only.
   */
  let lampiranItems = $derived.by((): LampiranItem[] => {
    if (!bookletData?.category_brackets) return [];
    const withMatches = bookletData.category_brackets.filter((b) => b.matches && b.matches.length > 0);
    const byId = new Map(withMatches.filter((b) => b.bagan_id != null).map((b) => [b.bagan_id as number, b]));
    const items: LampiranItem[] = [];
    if (mode === "roster_bagan") {
      for (const id of selectedGroup?.bagan_ids ?? []) {
        const b = byId.get(id);
        if (b) items.push({ kind: "bracket", key: `b-${id}`, b });
      }
      return items;
    }
    const days = coverSettings?.lampiranDays ?? null;
    const used = new Set<number>();
    for (const g of bracketGroups) {
      const ids = g.bagan_ids.filter((id) => byId.has(id) && !used.has(id));
      ids.forEach((id) => used.add(id));
      if (ids.length === 0 || (days && !days.includes(String(g.day_id)))) continue;
      items.push({ kind: "cover", key: `g-${g.day_id}-${g.tatami_id}`, group: g });
      for (const id of ids) items.push({ kind: "bracket", key: `b-${id}`, b: byId.get(id)! });
    }
    if (!days || days.includes("none")) {
      for (const b of withMatches) {
        if (b.bagan_id != null && used.has(b.bagan_id)) continue;
        items.push({ kind: "bracket", key: `b-${b.bagan_id ?? b.category_id}`, b });
      }
    }
    return items;
  });


  let bookletData = $state<ResultsBookletData | null>(null);
  let isLoading = $state(true);
  let errorMessage = $state<string | null>(null);
  let isEditing = $state(false);
  let logoMap = $state<Record<string, string>>({});

  // Print Mode & In-App View Filter state
  let printMode = $state<"combined" | "portrait" | "landscape">("combined");
  let viewFilter = $state<"all" | "portrait" | "landscape">("all");
  let zoomLevel = $state<BookletZoomMode>("fit");
  let canvasEl = $state<HTMLDivElement | null>(null);
  let canvasWidth = $state<number>(0);
  let isJumpMenuOpen = $state(false);
  let isExportingPdf = $state(false);
  let exportSuccessMessage = $state<string | null>(null);
  let exportErrorMessage = $state<string | null>(null);

  // Roster Bagan has no portrait recap pages: always keep viewFilter on "all" in that mode.
  $effect(() => {
    if (mode === "roster_bagan" && viewFilter !== "all") {
      viewFilter = "all";
    }
  });

  // Measure the preview scroll canvas so "Fit" scales physical mm sheets cleanly without clipping.
  $effect(() => {
    const el = canvasEl;
    if (!el || typeof ResizeObserver === "undefined") return;
    const measure = () => {
      canvasWidth = el.clientWidth;
    };
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  });

  // Event metadata overrides for header & covers
  let editableOrganisasi = $state("FEDERASI OLAHRAGA KARATE-DO INDONESIA KALIMANTAN TIMUR");
  let editableEventName = $state("");
  let editableTempat = $state("");
  let editableTanggal = $state("");
  let editableKota = $state("");

  // Cover: settings come from the #cetak channel when embedded there; otherwise the
  // ones saved for this event (or the defaults) are used.
  let savedCoverSettings = $derived(loadCoverSettings(eventId));
  let cover = $derived<CoverSettings>(coverSettings ?? savedCoverSettings);
  /** Signature under the recap pages (Cetak → Tanda tangan) */
  let signature = $derived(signatureOf(cover));
  let coverText = $derived.by(() => {
    const base = resolveCoverText(cover, {
      namaEvent: editableEventName || bookletData?.event_info?.nama_event || eventName,
      tempat: editableTempat,
      tanggalRaw: mode === "roster_bagan" && selectedGroup?.day_date ? selectedGroup.day_date : editableTanggal,
    });
    if (mode !== "roster_bagan") return base;
    // Roster Bagan: "BAGAN: DAY 1 - TATAMI 1" unless the operator typed another title
    const g = selectedGroup;
    return {
      ...base,
      badge: cover.badge ?? "BAGAN PERTANDINGAN",
      judul: cover.judul ?? (g ? `BAGAN: ${groupTitle(g)}` : "BAGAN PERTANDINGAN"),
    };
  });
  $effect(() => {
    if (!bookletData || !onCoverDefaults) return;
    onCoverDefaults({
      namaEvent: editableEventName || bookletData.event_info?.nama_event || eventName,
      tempat: editableTempat,
      tanggalRaw: editableTanggal,
      hasEventLogo: !!bookletData.event_info?.logo,
    });
  });

  let coverLogoUrl = $derived.by(() => {
    if (cover.logoMode === "none") return null;
    if (cover.logoMode === "custom") return cover.customLogo;
    const path = bookletData?.event_info?.logo;
    if (!path) return null;
    return logoMap[path] || (path.startsWith("data:") || path.startsWith("http") || path.startsWith("/img/") ? path : null);
  });

  let topKontingen = $derived(bookletData?.standings_kontingen?.[0]);
  let topPerguruan = $derived(bookletData?.standings_perguruan?.[0]);
  let totalKategori = $derived(bookletData?.category_winners?.length || 0);

  // Juara per bagan follows the day choice of "Lampiran resmi": with Day 1 only, only the
  // classes played on Day 1 are listed (a class on no Jadwal day counts as "Belum terjadwal").
  let juaraBagans = $derived.by(() => {
    const list = bookletData?.category_winners ?? [];
    const days = coverSettings?.lampiranDays ?? null;
    if (mode !== "hasil" || !days) return list;
    const dayOf = new Map<number, Set<string>>();
    for (const g of bracketGroups) {
      for (const id of g.bagan_ids) {
        if (!dayOf.has(id)) dayOf.set(id, new Set());
        dayOf.get(id)!.add(String(g.day_id));
      }
    }
    return list.filter((b) => {
      const ds = dayOf.get(b.id);
      if (!ds || ds.size === 0) return days.includes("none");
      return [...ds].some((d) => days.includes(d));
    });
  });
  let top3Kontingen = $derived(bookletData?.standings_kontingen?.slice(0, 3) || []);
  let top3Perguruan = $derived(bookletData?.standings_perguruan?.slice(0, 3) || []);
  let totalMedaliEmas = $derived(bookletData?.standings_kontingen?.reduce((acc, k) => acc + (k.gold || 0), 0) || 0);
  let totalMedaliPerak = $derived(bookletData?.standings_kontingen?.reduce((acc, k) => acc + (k.silver || 0), 0) || 0);
  let totalMedaliPerunggu = $derived(bookletData?.standings_kontingen?.reduce((acc, k) => acc + (k.bronze || 0), 0) || 0);

$effect(() => {
    if (eventId) {
      loadData();
    }
  });

  async function loadData() {
    if (!eventId) return;
    isLoading = true;
    errorMessage = null;
    try {
      const res = await apiCall<ResultsBookletData>("get_results_booklet_data", {
        eventId,
        event_id: eventId,
      });
      bookletData = res;
      editableOrganisasi = "FEDERASI OLAHRAGA KARATE-DO INDONESIA KALIMANTAN TIMUR";
      editableEventName = res.event_info.nama_event;
      editableTempat = res.event_info.tempat;
      editableTanggal = res.event_info.tanggal;
      editableKota = res.event_info.kota;

      // Resolve event logo, contingent logos, perguruan logos, category winners logos, and bracket match logos
      const allLogos: string[] = [];
      if (res.event_info?.logo) {
        allLogos.push(res.event_info.logo);
      }
      if (res.standings_kontingen) {
        for (const k of res.standings_kontingen) {
          if (k.logo) allLogos.push(k.logo);
        }
      }
      if (res.standings_perguruan) {
        for (const p of res.standings_perguruan) {
          if (p.logo) allLogos.push(p.logo);
        }
      }
      if (res.category_winners) {
        for (const cat of res.category_winners) {
          for (const w of cat.winners) {
            if (w.logo) allLogos.push(w.logo);
          }
        }
      }
      if (res.category_brackets) {
        for (const b of res.category_brackets) {
          for (const m of b.matches) {
            if (m.atlet1_logo) allLogos.push(m.atlet1_logo);
            if (m.atlet2_logo) allLogos.push(m.atlet2_logo);
          }
        }
      }

      // Jadwal roster + Day -> Tatami bracket order (a booklet still prints without them)
      const [tt, groups, days] = await Promise.all([
        loadRosterData(eventId).catch(() => null),
        apiCall<BracketGroup[]>("get_bracket_groups", { eventId }).catch(() => []),
        apiCall<BaganDaysResult>("get_bagan_days", { eventId }).catch(() => null),
      ]);
      timetable = tt;
      bracketGroups = groups || [];
      baganDays = days;
      if (tt?.kop_surat?.logo) allLogos.push(tt.kop_surat.logo);

      if (allLogos.length > 0) {
        const cleanHost = hostAddress || getConnectionConfig().hostUrl;
        resolveMediaLogos(allLogos, cleanHost).then((resolved) => {
          logoMap = resolved;
        });
      }
    } catch (err: any) {
      console.error("Gagal memuat data buku hasil:", err);
      errorMessage = err?.message || String(err);
    } finally {
      isLoading = false;
    }
  }

  

  function printCombined() {
    printMode = "combined";
    setTimeout(() => {
      printWithOrientation("combined", "8mm");
    }, 80);
  }

  function printPortrait() {
    printMode = "portrait";
    setTimeout(() => {
      printWithOrientation("portrait", "8mm");
    }, 80);
  }

  function printLandscape() {
    printMode = "landscape";
    setTimeout(() => {
      printWithOrientation("landscape", "6mm");
    }, 80);
  }

  /**
   * The exported HTML is rendered from a temp file by headless Edge, so font files
   * referenced by URL (the cover's Oswald/Roboto/Inter) would not load there.
   * Inline every @font-face source as a data URL.
   */
  async function inlineFontFaces(css: string): Promise<string> {
    const urlRe = /url\((["']?)([^"')]+)\1\)/g;
    const urls = new Set<string>();
    for (const block of css.match(/@font-face\s*{[^}]*}/g) || []) {
      for (const m of block.matchAll(urlRe)) {
        if (!m[2].startsWith("data:")) urls.add(m[2]);
      }
    }
    const inlined: Record<string, string> = {};
    await Promise.all(
      [...urls].map(async (u) => {
        try {
          const res = await fetch(new URL(u, document.baseURI).href);
          if (!res.ok) return;
          const blob = await res.blob();
          inlined[u] = await new Promise<string>((resolve) => {
            const reader = new FileReader();
            reader.onload = () => resolve(String(reader.result));
            reader.readAsDataURL(blob);
          });
        } catch (_) {}
      })
    );
    return css.replace(/@font-face\s*{[^}]*}/g, (block) =>
      block.replace(urlRe, (full, q, u) => (inlined[u] ? `url("${inlined[u]}")` : full))
    );
  }

  /**
   * The page as one HTML document for headless Edge. Images are encoded once per distinct
   * source and sent beside the HTML as `assets` (the page refers to `assets/img_N.ext`):
   * a booklet shows the same contingent logos hundreds of times, and inlining each copy made
   * one HTML of hundreds of MB that froze the app. The work yields to the UI between images.
   */
  async function preparePrintHtml(
    mode: "combined" | "portrait" | "landscape"
  ): Promise<{ html: string; assets: Record<string, string> }> {
    const container = document.querySelector(".booklet-workspace-container");
    if (!container) return { html: "", assets: {} };
    const cloned = container.cloneNode(true) as HTMLElement;
    cloned.querySelectorAll(".no-print").forEach((el) => el.remove());

    const assets: Record<string, string> = {};
    const nameBySrc = new Map<string, string>();
    const origImgs = container.querySelectorAll("img");
    const cloneImgs = cloned.querySelectorAll("img");
    const canvas = document.createElement("canvas");
    const ctx = canvas.getContext("2d");
    for (let i = 0; i < origImgs.length; i++) {
      const orig = origImgs[i] as HTMLImageElement;
      const clone = cloneImgs[i] as HTMLImageElement;
      if (!clone) continue;
      const src = orig.currentSrc || orig.src;
      if (!src) continue;
      let name = nameBySrc.get(src);
      if (name === undefined) {
        name = "";
        if (src.startsWith("data:")) {
          const ext = src.startsWith("data:image/jpeg")
            ? "jpg"
            : src.startsWith("data:image/svg")
            ? "svg"
            : src.startsWith("data:image/webp")
            ? "webp"
            : "png";
          name = `img_${nameBySrc.size}.${ext}`;
          assets[name] = src;
        } else if (ctx && orig.naturalWidth > 0 && orig.naturalHeight > 0) {
          try {
            canvas.width = orig.naturalWidth;
            canvas.height = orig.naturalHeight;
            ctx.clearRect(0, 0, canvas.width, canvas.height);
            ctx.drawImage(orig, 0, 0);
            // Photos (e.g. the cover background) as JPEG: a 2000 px PNG is ~4 MB.
            const isLargePhoto = orig.naturalWidth * orig.naturalHeight > 1_000_000;
            name = `img_${nameBySrc.size}.${isLargePhoto ? "jpg" : "png"}`;
            assets[name] = isLargePhoto ? canvas.toDataURL("image/jpeg", 0.9) : canvas.toDataURL("image/png");
          } catch (_) {
            name = "";
          }
          // let the spinner (and the rest of the app) breathe between encodes
          await new Promise((r) => setTimeout(r, 0));
        }
        nameBySrc.set(src, name);
      }
      if (name) clone.setAttribute("src", `assets/${name}`);
      clone.removeAttribute("srcset");
    }

    // Extract compiled CSS rules from document.styleSheets (Tailwind + component styles)
    let inlinedCss = "";
    if (typeof document !== "undefined") {
      try {
        for (const sheet of Array.from(document.styleSheets)) {
          try {
            const rules = sheet.cssRules || sheet.rules;
            if (!rules) continue;
            for (const rule of Array.from(rules)) {
              // Filter out rogue or un-named @page rules that might conflict with our named pages
              if (rule.type === CSSRule.PAGE_RULE || rule.cssText.startsWith("@page")) {
                continue;
              }
              inlinedCss += rule.cssText + "\n";
            }
          } catch (_) {}
        }
      } catch (_) {}
    }

    inlinedCss = await inlineFontFaces(inlinedCss);

    const html = `<!DOCTYPE html>
<html>
<head>
  <meta charset="utf-8">
  <title>${editableEventName || "Buku Hasil Turnamen"}</title>
  <style>
${inlinedCss}

    @page {
      margin: 0;
    }
    @page cover-sheet {
      size: 297mm 167.0625mm;
      margin: 0;
    }
    .booklet-page-cover {
      page: cover-sheet !important;
      break-after: page !important;
      page-break-after: always !important;
      display: block !important;
      width: 100% !important;
      margin: 0 !important;
      padding: 0 !important;
      /* The 16:9 sheet is 167.06 mm tall; a hair over the page height spills a blank page. */
      height: 167mm !important;
      max-height: 167mm !important;
      overflow: hidden !important;
    }
    .paper-sheet-cover {
      width: 100% !important;
      max-width: none !important;
      box-shadow: none !important;
      margin: 0 !important;
    }
    @page portrait-sheet {
      size: A4 portrait;
      margin: 8mm;
    }
    @page landscape-sheet {
      size: A4 landscape;
      margin: 6mm;
    }
    body {
      background: #ffffff !important;
      color: #000000 !important;
      margin: 0 !important;
      padding: 0 !important;
      font-family: system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
      -webkit-print-color-adjust: exact !important;
      print-color-adjust: exact !important;
    }
    img {
      max-width: 100%;
    }
    .booklet-page {
      box-shadow: none !important;
      border: none !important;
      margin: 0 !important;
      border-radius: 0 !important;
      width: 100% !important;
    }
    .booklet-page-portrait, .paper-sheet-portrait {
      page: portrait-sheet !important;
      break-after: page !important;
      page-break-after: always !important;
      width: 100% !important;
      min-height: 275mm !important;
      box-shadow: none !important;
      border: none !important;
      margin: 0 !important;
      padding: 0 !important;
    }
    /* Prevent double page breaks on nested paper-sheet-portrait */
    .booklet-page-portrait .paper-sheet-portrait {
      break-after: auto !important;
      page-break-after: auto !important;
      min-height: 0 !important;
      width: 100% !important;
      max-width: 210mm !important;
      box-shadow: none !important;
      border: none !important;
      margin: 0 !important;
      padding: 0 !important;
    }
    /* Full-page sheets (Cover and Lembar Penutup) must fill 280mm exact printable A4 height */
    .sheet-full-portrait {
      height: 280mm !important;
      min-height: 280mm !important;
      max-height: 280mm !important;
      box-sizing: border-box !important;
    }
    .booklet-page-landscape {
      page: landscape-sheet !important;
      break-after: page !important;
      page-break-after: always !important;
      width: 100% !important;
      min-height: 195mm !important;
      box-shadow: none !important;
      border: none !important;
      margin: 0 !important;
      padding: 0 !important;
    }
    /* Prevent double page breaks on nested paper-sheet-landscape */
    .booklet-page-landscape .paper-sheet-landscape {
      break-after: auto !important;
      page-break-after: auto !important;
      width: 100% !important;
      max-width: 285mm !important;
      box-shadow: none !important;
      border: none !important;
      margin: 0 !important;
      padding: 0 !important;
    }
    /* Nothing follows the last page of the active section: a forced break there spills a blank sheet. */
    .booklet-section-landscape > .booklet-page-landscape:last-of-type,
    .is-printing-portrait .booklet-section-portrait > .booklet-page:last-of-type {
      break-after: auto !important;
      page-break-after: auto !important;
    }
    ${mode === "portrait" ? ".booklet-section-landscape, .booklet-page-landscape, .paper-sheet-landscape { display: none !important; }" : ""}
    ${mode === "landscape" ? ".booklet-section-portrait, .booklet-page-portrait, .paper-sheet-portrait, .booklet-page-cover { display: none !important; }" : ""}
  </style>
</head>
<body class="bg-white text-black">
  <main class="booklet-workspace-container ${mode === 'portrait' ? 'is-printing-portrait' : mode === 'landscape' ? 'is-printing-landscape' : 'is-printing-combined'}">
    ${cloned.innerHTML}
  </main>
</body>
</html>`;
    return { html, assets };
  }

  async function handleExportPdf() {
    if (!bookletData) return;
    isExportingPdf = true;
    exportSuccessMessage = null;

    try {
      const printPart = viewFilter === "portrait" ? "portrait" : viewFilter === "landscape" ? "landscape" : "combined";
      const cleanEventName = (editableEventName || "Turnamen").replace(/[^a-zA-Z0-9]/g, "_");
      const suggestedFilename =
        mode === "roster_bagan" && selectedGroup
          ? `BAGAN_${groupTitle(selectedGroup).replace(/[^A-Z0-9]+/gi, "_")}_${cleanEventName}.pdf`.replace(/_+/g, "_")
          : `Buku_Hasil_${cleanEventName}_${new Date().toISOString().slice(0, 10)}.pdf`;

      let isTauri = false;
      try {
        isTauri = typeof window !== "undefined" && Boolean((window as any).__TAURI_INTERNALS__);
      } catch (_) {}

      if (isTauri) {
        // Where to save first: the dialog opens at once, the page is prepared afterwards.
        const targetPath = await apiCall<string | null>("choose_pdf_save_path", {
          suggestedFilename,
          suggested_filename: suggestedFilename,
        });
        if (!targetPath) return;
        const { html: htmlContent, assets } = await preparePrintHtml(printPart);
        const savedPath = await apiCall<string | null>("export_html_to_pdf", {
          htmlContent,
          html_content: htmlContent,
          suggestedFilename,
          suggested_filename: suggestedFilename,
          targetPath,
          target_path: targetPath,
          assets,
        });

        if (savedPath) {
          exportSuccessMessage = `PDF berhasil disimpan: ${savedPath}`;
          setTimeout(() => { exportSuccessMessage = null; }, 6000);
        }
      } else {
        const { html: htmlContent, assets } = await preparePrintHtml(printPart);
        const host = hostAddress || getConnectionConfig().hostUrl || window.location.origin;
        const res = await fetch(`${host.replace(/\/$/, "")}/api/export/html-to-pdf`, {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ html_content: htmlContent, filename: suggestedFilename, assets }),
        });

        if (!res.ok) {
          throw new Error(`Server returned ${res.status}: ${await res.text()}`);
        }

        const blob = await res.blob();
        const url = URL.createObjectURL(blob);
        const a = document.createElement("a");
        a.href = url;
        a.download = suggestedFilename;
        document.body.appendChild(a);
        a.click();
        document.body.removeChild(a);
        URL.revokeObjectURL(url);
        exportSuccessMessage = `PDF berhasil diunduh: ${suggestedFilename}`;
        setTimeout(() => { exportSuccessMessage = null; }, 6000);
      }
    } catch (err: any) {
      console.error("Gagal export PDF:", err);
      exportErrorMessage = "Gagal menyimpan PDF: " + (err?.message || err);
      setTimeout(() => { exportErrorMessage = null; }, 8000);
    } finally {
      isExportingPdf = false;
    }
  }

  async function scrollToTarget(target: BookletJumpItem) {
    isJumpMenuOpen = false;
    if (mode === "hasil" && viewFilter !== "all" && viewFilter !== target.section) {
      viewFilter = "all";
      await tick();
    }
    const el = document.getElementById(target.id);
    if (!el) return;
    if (canvasEl) {
      const canvasRect = canvasEl.getBoundingClientRect();
      const targetRect = el.getBoundingClientRect();
      const nextTop = Math.max(0, canvasEl.scrollTop + (targetRect.top - canvasRect.top) - 16);
      canvasEl.scrollTo({ top: nextTop, behavior: "smooth" });
    } else {
      el.scrollIntoView({ behavior: "smooth", block: "start" });
    }
  }

  // Filtered brackets that actually have matches
  let activeBrackets = $derived(
    lampiranItems.filter((i) => i.kind === "bracket").map((i) => (i as { b: TatamiBookletCategory }).b)
  );

  let widestSheetPx = $derived(
    widestVisibleSheetPx({
      mode,
      viewFilter,
      coverEnabled: cover.enabled,
      penutupEnabled: mode === "hasil" && cover.penutupEnabled,
    })
  );

  let previewScale = $derived(
    computeBookletPreviewScale({
      canvasWidthPx: canvasWidth,
      zoomMode: zoomLevel,
      widestSheetPx,
      horizontalPaddingPx: 52,
    })
  );

  let jumpItems = $derived(
    buildBookletJumpItems({
      mode,
      coverEnabled: cover.enabled,
      penutupEnabled: cover.penutupEnabled,
      hasRoster: !!(timetable && rosterHasDays),
      lampiran: lampiranItems.map((item) =>
        item.kind === "cover"
          ? { kind: "cover", key: item.key, title: groupTitle(item.group) }
          : {
              kind: "bracket",
              id: `page-bagan-${item.b.bagan_id ?? item.b.category_id}`,
              label: `${item.b.bagan_kode ? `(${item.b.bagan_kode}) ` : ""}${item.b.bagan_nama || item.b.category_name}`,
            }
      ),
    })
  );
</script>



<svelte:head>
  <style>
    @page {
      margin: 0;
    }
    @page portrait-sheet {
      size: A4 portrait;
      margin: 8mm;
    }
    @page landscape-sheet {
      size: A4 landscape;
      margin: 6mm;
    }
    @page cover-sheet {
      size: 297mm 167.0625mm;
      margin: 0;
    }
    .booklet-page-cover {
      page: cover-sheet;
      break-after: page;
      page-break-after: always;
    }
    .booklet-page-portrait {
      page: portrait-sheet;
      break-after: page;
      page-break-after: always;
    }
    .booklet-page-landscape {
      page: landscape-sheet;
      break-after: page;
      page-break-after: always;
    }
  </style>
</svelte:head>

<div class="h-full flex flex-col bg-[#0b0d13] text-zinc-100 font-sans overflow-hidden select-none print-view-root {printMode === 'portrait' ? 'is-printing-portrait' : printMode === 'landscape' ? 'is-printing-landscape' : 'is-printing-combined'}">
  <!-- ================= IN-APP STICKY HEADER TOOLBAR ================= -->
  <header class="no-print bg-[#12151d] border-b border-white/[0.08] px-4 py-2.5 flex flex-wrap items-center justify-between gap-3 shrink-0 shadow-lg z-20">
    <!-- Left: Identity, Title & Jump Menu -->
    <div class="flex items-center space-x-3 min-w-0">
      <div class="w-8 h-8 rounded-lg bg-amber-500/20 border border-amber-500/40 text-amber-400 font-black font-mono text-xs flex items-center justify-center shrink-0">
        {mode === "roster_bagan" ? "RB" : "BH"}
      </div>
      <div class="min-w-0">
        <div class="flex items-center space-x-2">
          <span class="text-xs font-black text-white tracking-tight uppercase truncate">
            {mode === "roster_bagan" ? `Roster Bagan${selectedGroup ? ` • ${groupTitle(selectedGroup)}` : ""}` : "Buku Hasil Turnamen"}
          </span>
          <span class="text-[10px] font-mono px-1.5 py-px rounded bg-amber-500/10 text-amber-300 border border-amber-500/20">
            OFFICIAL
          </span>
        </div>
        <p class="text-[11px] text-zinc-400 truncate">
          {[editableEventName || "Memuat event...", editableKota?.trim()].filter(Boolean).join(" • ")}
        </p>
      </div>

      <!-- Quick Jump Navigator Dropdown -->
      <div class="relative ml-2">
        <button
          type="button"
          onclick={() => (isJumpMenuOpen = !isJumpMenuOpen)}
          class="px-2.5 py-1 rounded-lg bg-white/[0.05] hover:bg-white/[0.1] border border-white/[0.1] text-zinc-300 text-xs font-semibold flex items-center space-x-1.5 transition cursor-pointer"
        >
          <span>📑</span>
          <span>Lompat Halaman</span>
          <span class="text-[9px] text-zinc-500">▼</span>
        </button>

        {#if isJumpMenuOpen}
          <button
            type="button"
            class="fixed inset-0 z-40 cursor-default bg-transparent"
            onclick={() => (isJumpMenuOpen = false)}
            aria-label="Tutup menu lompat halaman"
            tabindex="-1"
          ></button>
          <div
            class="absolute left-0 mt-1.5 w-80 max-w-[calc(100vw-24px)] max-h-[380px] overflow-y-auto bg-[#181a22] border border-white/[0.14] rounded-xl shadow-2xl py-1.5 z-50 text-xs text-zinc-200 divide-y divide-white/[0.06]"
          >
            <div class="py-1">
              {#each jumpItems.filter((i) => !i.isBracket) as item (item.id)}
                <button
                  type="button"
                  onclick={() => scrollToTarget(item)}
                  class="w-full text-left px-3 py-1.5 hover:bg-white/[0.08] flex items-center justify-between gap-2 cursor-pointer"
                >
                  <span class="truncate">{item.label}</span>
                  <span class="text-[9px] font-mono shrink-0 {item.badge === 'LANDSCAPE' ? 'text-sky-400' : 'text-amber-400/90'}">{item.badge}</span>
                </button>
              {/each}
            </div>
            {#if jumpItems.some((i) => i.isBracket)}
              <div class="py-1">
                <div class="px-3 py-1 text-[10px] font-mono font-bold uppercase tracking-wider text-zinc-500">
                  Lampiran Bagan ({activeBrackets.length} Kategori)
                </div>
                {#each jumpItems.filter((i) => i.isBracket) as item (item.id)}
                  <button
                    type="button"
                    onclick={() => scrollToTarget(item)}
                    class="w-full text-left px-3 py-1.5 hover:bg-white/[0.08] flex items-center justify-between gap-2 cursor-pointer {item.id.startsWith('page-g-') ? 'text-sky-300 font-bold' : 'text-zinc-300'}"
                  >
                    <span class="truncate">{item.label}</span>
                    <span class="text-[9px] font-mono text-sky-400/80 shrink-0">{item.badge}</span>
                  </button>
                {/each}
              </div>
            {/if}
          </div>
        {/if}
      </div>
    </div>

    <!-- Center: View Filter Tabs & Zoom Controls -->
    <div class="flex items-center space-x-2">
      <!-- Section Filters (only relevant for Buku Hasil which mixes Portrait and Landscape) -->
      {#if mode === "hasil"}
        <div class="flex items-center bg-[#181a22] p-1 rounded-xl border border-white/[0.08] text-xs">
          <button
            type="button"
            onclick={() => (viewFilter = "all")}
            class="px-2.5 py-1 rounded-lg font-bold transition cursor-pointer {viewFilter === 'all' ? 'bg-white text-slate-950 shadow-sm' : 'text-zinc-400 hover:text-white hover:bg-white/[0.06]'}"
            title="Tampilkan seluruh lembar gabungan (Portrait + Landscape berurutan)"
          >
            Semua
          </button>
          <button
            type="button"
            onclick={() => (viewFilter = "portrait")}
            class="px-2.5 py-1 rounded-lg font-bold transition cursor-pointer {viewFilter === 'portrait' ? 'bg-amber-500 text-slate-950 shadow-sm' : 'text-zinc-400 hover:text-amber-300 hover:bg-white/[0.06]'}"
            title="Tampilkan hanya lembar dokumen hasil (A4 Portrait & Sampul)"
          >
            Portrait
          </button>
          <button
            type="button"
            onclick={() => (viewFilter = "landscape")}
            class="px-2.5 py-1 rounded-lg font-bold transition cursor-pointer {viewFilter === 'landscape' ? 'bg-sky-500 text-white shadow-sm' : 'text-zinc-400 hover:text-sky-300 hover:bg-white/[0.06]'}"
            title="Tampilkan hanya lembar lampiran bagan pertandingan (A4 Landscape)"
          >
            Landscape
          </button>
        </div>
      {/if}

      <!-- Zoom Level Selector -->
      <div class="flex items-center bg-[#181a22] p-1 rounded-xl border border-white/[0.08] text-[11px] font-mono text-zinc-400">
        <button
          type="button"
          onclick={() => (zoomLevel = "fit")}
          class="px-2 py-0.5 rounded font-bold transition cursor-pointer {zoomLevel === 'fit' ? 'bg-white/[0.15] text-white' : 'hover:text-white'}"
          title="Sesuaikan otomatis ke lebar layar preview tanpa terpotong"
        >
          {zoomLevel === "fit" && previewScale < 0.995 ? `Fit (${Math.round(previewScale * 100)}%)` : "Fit"}
        </button>
        <button
          type="button"
          onclick={() => (zoomLevel = "75")}
          class="px-2 py-0.5 rounded font-bold transition cursor-pointer {zoomLevel === '75' ? 'bg-white/[0.15] text-white' : 'hover:text-white'}"
          title="Skala 75%"
        >
          75%
        </button>
        <button
          type="button"
          onclick={() => (zoomLevel = "85")}
          class="px-2 py-0.5 rounded font-bold transition cursor-pointer {zoomLevel === '85' ? 'bg-white/[0.15] text-white' : 'hover:text-white'}"
          title="Skala 85%"
        >
          85%
        </button>
        <button
          type="button"
          onclick={() => (zoomLevel = "100")}
          class="px-2 py-0.5 rounded font-bold transition cursor-pointer {zoomLevel === '100' ? 'bg-white/[0.15] text-white' : 'hover:text-white'}"
          title="Ukuran Asli 100% (1:1 mm cetak)"
        >
          100%
        </button>
      </div>
    </div>

    <!-- Right: Edit Toggle, Primary Print & Direct PDF Actions -->
    <div class="flex items-center space-x-2 shrink-0">
      <!-- EXPORT ACTION 1: 1-CLICK SAVE AS PDF (.pdf) -->
      <button
        type="button"
        onclick={handleExportPdf}
        disabled={isExportingPdf}
        class="px-3.5 py-1.5 rounded-xl bg-emerald-600 hover:bg-emerald-500 disabled:opacity-50 text-white text-xs font-black tracking-wide shadow-md transition flex items-center space-x-1.5 active:scale-95 cursor-pointer"
        title="Simpan dokumen buku hasil langsung ke file PDF (.pdf) dengan orientasi gabungan Portrait dan Landscape"
      >
        {#if isExportingPdf}
          <svg class="w-3.5 h-3.5 text-white animate-spin" fill="none" viewBox="0 0 24 24">
            <circle class="opacity-25" cx="12" cy="12" r="10" stroke="currentColor" stroke-width="4"></circle>
            <path class="opacity-75" fill="currentColor" d="M4 12a8 8 0 018-8v8H4z"></path>
          </svg>
          <span>Menyimpan PDF...</span>
        {:else}
          <svg class="w-3.5 h-3.5 text-white" fill="none" stroke="currentColor" viewBox="0 0 24 24">
            <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M12 10v6m0 0l-3-3m3 3l3-3m2 8H7a2 2 0 01-2-2V5a2 2 0 012-2h5.586a1 1 0 01.707.293l5.414 5.414a1 1 0 01.293.707V19a2 2 0 01-2 2z" />
          </svg>
          <span>📥 Simpan PDF (.pdf)</span>
        {/if}
      </button>

      <!-- PRINT ACTION: UNIFIED PRINT DIALOG (PORTRAIT + LANDSCAPE) -->
      <button
        type="button"
        onclick={printCombined}
        class="px-4 py-1.5 rounded-xl bg-amber-500 hover:bg-amber-400 text-slate-950 text-xs font-black tracking-wide shadow-md transition flex items-center space-x-1.5 active:scale-95 cursor-pointer"
        title="Buka dialog cetak Windows / WebView2 untuk mencetak seluruh buku (Portrait & Landscape otomatis)"
      >
        <svg class="w-3.5 h-3.5 text-slate-950" fill="none" stroke="currentColor" viewBox="0 0 24 24">
          <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M17 17h2a2 2 0 002-2v-4a2 2 0 00-2-2H5a2 2 0 00-2 2v4a2 2 0 002 2h2m2 4h6a2 2 0 002-2v-4H7v4a2 2 0 002 2zm8-12V5a2 2 0 00-2-2H9a2 2 0 00-2 2v4h10z" />
        </svg>
        <span>🖨️ Cetak Buku (Dialog)</span>
      </button>
    </div>
  </header>

  {#if exportSuccessMessage}
    <div class="no-print bg-emerald-950/90 border-b border-emerald-500/40 px-4 py-2 flex items-center justify-between text-xs text-emerald-200 shadow-md">
      <div class="flex items-center space-x-2">
        <span>✅</span>
        <span class="font-bold">{exportSuccessMessage}</span>
      </div>
      <button type="button" onclick={() => (exportSuccessMessage = null)} class="text-emerald-400 hover:text-white cursor-pointer">✕</button>
    </div>
  {/if}
  {#if exportErrorMessage}
    <div class="no-print bg-rose-950/90 border-b border-rose-500/40 px-4 py-2 flex items-center justify-between text-xs text-rose-200 shadow-md">
      <div class="flex items-center space-x-2">
        <span class="font-bold">{exportErrorMessage}</span>
      </div>
      <button type="button" onclick={() => (exportErrorMessage = null)} class="text-rose-400 hover:text-white cursor-pointer">✕</button>
    </div>
  {/if}


  <!-- ================= IN-APP DOCUMENT WORKSPACE CANVAS ================= -->
  <div
    bind:this={canvasEl}
    class="flex-1 overflow-auto p-4 sm:p-6 bg-[#0b0d13] print:bg-white print:p-0 select-text"
  >
    {#if isLoading}
      <div class="min-h-[500px] flex flex-col items-center justify-center text-zinc-400">
        <svg class="w-10 h-10 text-amber-500 animate-spin mb-3" fill="none" viewBox="0 0 24 24">
          <circle class="opacity-25" cx="12" cy="12" r="10" stroke="currentColor" stroke-width="4"></circle>
          <path class="opacity-75" fill="currentColor" d="M4 12a8 8 0 018-8v8H4z"></path>
        </svg>
        <p class="text-xs font-mono tracking-wider uppercase text-zinc-300">
          {mode === "roster_bagan" ? "Memuat Dokumen Roster Bagan..." : "Memuat Dokumen Buku Hasil Turnamen..."}
        </p>
      </div>
    {:else if errorMessage}
      <div class="max-w-md mx-auto my-12 bg-red-950/40 border border-red-500/30 p-6 rounded-2xl text-center">
        <h3 class="text-sm font-bold text-red-300 mb-2">Gagal Memuat Data Buku Hasil</h3>
        <p class="text-xs text-red-200/80 mb-4">{errorMessage}</p>
        <button
          type="button"
          onclick={loadData}
          class="px-4 py-2 bg-red-600 hover:bg-red-500 text-white text-xs font-bold rounded-xl transition"
        >
          Coba Lagi
        </button>
      </div>
    {:else if bookletData}
      <div
        class="booklet-zoom-wrapper mx-auto"
        style="width: {widestSheetPx}px; zoom: {previewScale};"
      >
      <main class="booklet-workspace-container mx-auto">

        <!-- ========================================================================= -->
        <!-- SEKSI 1: DOKUMEN BUKU HASIL (SAMPUL, MEDALI, DAFTAR JUARA, SAMPUL PENUTUP) -->
        <!-- ========================================================================= -->
        {#if viewFilter === "all" || viewFilter === "portrait"}
          <div class="booklet-section-portrait">

            <!-- ================= HALAMAN 1: SAMPUL (16:9 LANDSCAPE, see ResultCoverSheet) ================= -->
            {#if cover.enabled}
              <section id="page-cover" class="booklet-page booklet-page-cover">
                <div class="no-print max-w-[297mm] mx-auto mb-2 flex items-center justify-between px-1 text-[11px] font-mono text-zinc-400">
                  <span class="inline-flex items-center px-2 py-0.5 rounded bg-amber-500/10 text-amber-300 border border-amber-500/20 font-bold">
                    SAMPUL 16:9 (297 × 167 mm)
                  </span>
                  <span class="text-zinc-500">Halaman 1 • Sampul</span>
                </div>
                <div class="paper-sheet paper-sheet-cover">
                  <ResultCoverSheet
                    federasi={coverText.federasi}
                    badge={coverText.badge}
                    judul={coverText.judul}
                    judulOneLine={mode === "roster_bagan"}
                    namaEvent={coverText.namaEvent}
                    tempat={coverText.tempat}
                    tanggal={coverText.tanggal}
                    showSupportedBy={cover.showSupportedBy}
                    logoUrl={coverLogoUrl}
                    backgroundUrl={cover.customBackground}
                  />
                </div>
              </section>
            {/if}

<!-- ================= HALAMAN 2: KLASEMEN MEDALI (KONTINGEN & PERGURUAN) ================= -->
            {#if mode === "hasil"}
            <section id="page-klasemen" class="booklet-page booklet-page-portrait">
              <div class="no-print max-w-[210mm] mx-auto mb-2 flex items-center justify-between px-1 text-[11px] font-mono text-zinc-400">
                <span class="inline-flex items-center space-x-1.5 px-2 py-0.5 rounded bg-amber-500/10 text-amber-300 border border-amber-500/20 font-bold">
                  <span>📄</span> <span>A4 PORTRAIT (210 × 297 mm)</span>
                </span>
                <span class="text-zinc-500">Halaman 2 • Rekapitulasi Medali Kontingen & Perguruan</span>
              </div>
              <div class="paper-sheet paper-sheet-portrait">
                <KlasemenMedaliPrintSheet
                  standingsKontingen={bookletData.standings_kontingen}
                  standingsPerguruan={bookletData.standings_perguruan}
                  totalGold={bookletData.total_gold}
                  totalSilver={bookletData.total_silver}
                  totalBronze={bookletData.total_bronze}
                  grandTotal={bookletData.grand_total}
                  eventName={editableEventName}
                  subTitle={[editableTempat?.trim(), editableTanggal?.trim()].filter(Boolean).join(" • ")}
                  pageLabelKontingen="Halaman 2 • Rekapitulasi Medali Kontingen"
                  pageLabelPerguruan="Halaman 2B • Rekapitulasi Medali Perguruan"
                  {logoMap}
                  {signature}
                />
              </div>
            </section>

            
<!-- ================= HALAMAN 3: DAFTAR JUARA SELURUH KATEGORI ================= -->
            <section id="page-daftar-juara" class="booklet-page booklet-page-portrait">
              <div class="no-print max-w-[210mm] mx-auto mb-2 flex items-center justify-between px-1 text-[11px] font-mono text-zinc-400">
                <span class="inline-flex items-center space-x-1.5 px-2 py-0.5 rounded bg-amber-500/10 text-amber-300 border border-amber-500/20 font-bold">
                  <span>📄</span> <span>A4 PORTRAIT (210 × 297 mm)</span>
                </span>
                <span class="text-zinc-500">Halaman 3 • Rekapitulasi Juara Seluruh Nomor Pertandingan</span>
              </div>
              <div class="paper-sheet paper-sheet-portrait">
                <DaftarJuaraPrintSheet
                  bagans={juaraBagans}
                  {baganDays}
                  eventName={editableEventName}
                  pageLabel="Halaman 3 • Rekapan Podium Seluruh Kategori"
                  {logoMap}
                  {signature}
                />
              </div>
            </section>

            <!-- ================= HALAMAN 4: SAMPUL PENUTUP (sebelum Lampiran Resmi) ================= -->
            {#if cover.penutupEnabled}
              <section id="page-back-cover" class="booklet-page booklet-page-cover">
                <div class="no-print max-w-[297mm] mx-auto mb-2 flex items-center justify-between px-1 text-[11px] font-mono text-zinc-400">
                  <span class="inline-flex items-center px-2 py-0.5 rounded bg-amber-500/10 text-amber-300 border border-amber-500/20 font-bold">
                    SAMPUL 16:9 (297 × 167 mm)
                  </span>
                  <span class="text-zinc-500">Halaman 4 • Sampul Penutup</span>
                </div>
                <div class="paper-sheet paper-sheet-cover">
                  <ResultCoverSheet
                    federasi={coverText.federasi}
                    badge={coverText.badge}
                    judul={coverText.penutupJudul}
                    namaEvent={coverText.namaEvent}
                    tempat={coverText.penutupPesan}
                    tanggal={coverText.tanggal}
                    showSupportedBy={cover.showSupportedBy}
                    logoUrl={coverLogoUrl}
                    backgroundUrl={cover.customBackground}
                  />
                </div>
              </section>
            {/if}
            {/if}

          </div>
        {/if}


        <!-- ========================================================================= -->
        <!-- SEKSI 2: LAMPIRAN BAGAN PERTANDINGAN (A4 LANDSCAPE SHEET SIMULATION) -->
        <!-- ========================================================================= -->
        {#if viewFilter === "all" || viewFilter === "landscape"}
          <div class="booklet-section-landscape mt-8 print:mt-0">
            <!-- Screen-Only Section Separator -->
            <div class="no-print max-w-[297mm] mx-auto mb-6 px-4 py-3 rounded-xl bg-gradient-to-r from-sky-950/80 to-slate-900 border border-sky-500/30 flex items-center justify-between shadow-lg">
              <div class="flex items-center space-x-3">
                <span class="text-xl">🌿</span>
                <div>
                  <h4 class="text-xs font-black uppercase text-sky-300 tracking-wider">
                    LAMPIRAN RESMI: BAGAN PERTANDINGAN (A4 LANDSCAPE)
                  </h4>
                  <p class="text-[11px] text-zinc-400">
                    Seluruh bagan pohon eliminasi kategori ({activeBrackets.length} nomor tanding) dalam format A4 Landscape penuh.
                  </p>
                </div>
              </div>
              <button
                type="button"
                onclick={printLandscape}
                class="px-3 py-1 bg-sky-500 hover:bg-sky-400 text-white font-bold text-xs rounded-lg transition shadow flex items-center space-x-1.5 cursor-pointer"
              >
                <span>Cetak Lampiran Bagan</span>
              </button>
            </div>

            <!-- The same sheets as Jadwal's print -->
            {#if timetable && rosterHasDays}
              {#if rosterProblems.length > 0}
                <div class="no-print max-w-[297mm] mx-auto mb-4 px-4 py-3 rounded-xl bg-rose-500/10 border border-rose-500/50 text-sm text-rose-50" role="alert">
                  <strong class="block">Roster di Jadwal belum lolos {rosterProblems.length} pemeriksaan. Perbaiki di Jadwal sebelum dibagikan.</strong>
                  <ul class="list-disc pl-5">
                    {#each rosterProblems as check}<li>{check.name}</li>{/each}
                  </ul>
                </div>
              {/if}
              {#snippet rosterPaper(content: Snippet, i: number)}
                <section id={i === 0 ? "page-roster" : `page-roster-${i + 1}`} class="booklet-page booklet-page-landscape">
                  <div class="paper-sheet paper-sheet-landscape">
                    <div class="roster-paper-box">{@render content()}</div>
                  </div>
                </section>
              {/snippet}
              <RosterSheet
                days={rosterSchedules}
                notPlayed={notPlayed(timetable.categories)}
                merged={rosterMerged}
                timezone={rosterSettings.timezoneLabel}
                eventName={editableEventName || eventName}
                kopNama={timetable.kop_surat?.nama_organisasi || ""}
                kopAlamat={timetable.kop_surat?.alamat || ""}
                kopKontak={timetable.kop_surat?.kontak || ""}
                kopLogo={rosterKopLogo}
                frame={rosterPaper}
              />
            {/if}

            {#if activeBrackets.length === 0}
              <div class="paper-sheet paper-sheet-landscape text-center p-12 text-slate-400 italic">
                {mode === "roster_bagan" ? "Belum ada bagan yang dijadwalkan di hari dan tatami ini." : "Belum ada bagan pertandingan yang dibuat untuk turnamen ini."}
              </div>
            {:else}
              {#each lampiranItems as item (item.key)}
                {#if item.kind === "cover"}
                  <section id="page-{item.key}" class="booklet-page booklet-page-landscape">
                    <div class="no-print max-w-[297mm] mx-auto mb-2 flex items-center justify-between px-1 text-[11px] font-mono text-zinc-400">
                      <span class="inline-flex items-center space-x-1.5 px-2 py-0.5 rounded bg-sky-500/10 text-sky-300 border border-sky-500/20 font-bold">
                        <span>A4 LANDSCAPE (297 × 210 mm)</span>
                      </span>
                      <span class="text-zinc-500">Sampul grup • {groupTitle(item.group)}</span>
                    </div>
                    <div class="paper-sheet paper-sheet-landscape">
                      <div class="group-cover">
                        <div class="group-cover-label">BAGAN:</div>
                        <div class="group-cover-title">{groupTitle(item.group)}</div>
                        <div class="group-cover-event">{editableEventName || eventName}</div>
                        {#if item.group.day_date}
                          <div class="group-cover-date">{formatTanggalIndonesia(item.group.day_date)}</div>
                        {/if}
                      </div>
                    </div>
                  </section>
                {:else}
                {@const bCat = item.b}
                {@const bIdx = activeBrackets.indexOf(bCat)}
                {@const bName = bCat.bagan_nama || bCat.category_name}
                {@const bMeta = deriveBracketMeta(bName, bCat.bagan_pool)}
                <section id="page-bagan-{bCat.bagan_id ?? bCat.category_id}" class="booklet-page booklet-page-landscape">
                  <div class="no-print max-w-[297mm] mx-auto mb-2 flex items-center justify-between px-1 text-[11px] font-mono text-zinc-400">
                    <span class="inline-flex items-center space-x-1.5 px-2 py-0.5 rounded bg-sky-500/10 text-sky-300 border border-sky-500/20 font-bold">
                      <span>🌿</span> <span>A4 LANDSCAPE (297 × 210 mm)</span>
                    </span>
                    <span class="text-zinc-500">Lampiran Bagan {bIdx + 1} dari {activeBrackets.length} • {bCat.category_name}</span>
                  </div>
                  <!-- Same page as printing from the bagan channel (BracketPaperPage). -->
                  <div class="paper-sheet paper-sheet-landscape paper-sheet-bracket">
                    <BracketPaperPage
                      kind={isFestivalName(bName) ? "festival" : "elim"}
                      matches={bCat.matches}
                      categoryName={bName}
                      baganKode={bCat.bagan_kode}
                      eventName={editableEventName}
                      eventVenue={editableTempat}
                      eventDate={editableTanggal}
                      {logoMap}
                      meta={bMeta}
                      podium={computePodium(bCat.matches, bMeta, winnersToPodium(bCat.winners), hasRepechage(bName))}
                      festivalGroupCount={bCat.bagan_pool ?? 0}
                      festivalLayout={bCat.bagan_layout_type}
                      widthMm={281}
                      heightMm={194}
                    />
                  </div>
                </section>
                {/if}
              {/each}
            {/if}
          </div>
        {/if}

      </main>
      </div>
    {/if}
  </div>
</div>


<style>
  /* Roster page: the content box of an A4 landscape bracket page */
  .roster-paper-box {
    width: 281mm;
    height: 194mm;
    margin: 0 auto;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    background: #ffffff;
  }
  /* Simple cover in front of each Day / Tatami group of brackets */
  .group-cover {
    width: 281mm;
    height: 194mm;
    margin: 0 auto;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 4mm;
    text-align: center;
    background: #ffffff;
    color: #0f172a;
    font-family: "Oswald", "Inter", sans-serif;
  }
  .group-cover-label {
    font-size: 22pt;
    font-weight: 700;
    letter-spacing: 0.08em;
    color: #475569;
  }
  .group-cover-title {
    font-size: 44pt;
    font-weight: 800;
    line-height: 1.05;
  }
  .group-cover-event {
    font-size: 18pt;
    font-weight: 700;
    text-transform: uppercase;
    margin-top: 4mm;
  }
  .group-cover-date {
    font-size: 14pt;
    font-weight: 600;
    color: #334155;
  }

  /* ==========================================================================
     In-App Screen Paper Simulation Styles
     ========================================================================== */
  .paper-sheet {
    box-sizing: border-box;
    transition: box-shadow 0.2s ease;
  }

  .paper-sheet-portrait {
    width: 210mm;
    min-height: 297mm;
    margin-left: auto;
    margin-right: auto;
    margin-bottom: 2.5rem;
    background-color: #ffffff;
    color: #0f172a;
    padding: 8mm;
    border-radius: 2px;
    box-shadow: 0 12px 30px -4px rgba(0, 0, 0, 0.45);
    display: flex;
    flex-direction: column;
    justify-content: space-between;
  }

  .paper-sheet-cover {
    width: 297mm;
    margin-left: auto;
    margin-right: auto;
    margin-bottom: 2.5rem;
    box-shadow: 0 12px 30px -4px rgba(0, 0, 0, 0.45);
  }

  .paper-sheet-landscape {
    width: 297mm;
    min-height: 210mm;
    margin-left: auto;
    margin-right: auto;
    margin-bottom: 2.5rem;
    background-color: #ffffff;
    color: #0f172a;
    padding: 8mm;
    border-radius: 2px;
    box-shadow: 0 12px 30px -4px rgba(0, 0, 0, 0.45);
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
  }

  /* ==========================================================================
     Dual-Action Print Engine Styles (@media print)
     ========================================================================== */
  @media print {
    :global(body) {
      background: #ffffff !important;
      color: #000000 !important;
      padding: 0 !important;
      margin: 0 !important;
      -webkit-print-color-adjust: exact !important;
      print-color-adjust: exact !important;
    }

    .no-print {
      display: none !important;
    }

    .print-view-root {
      background: #ffffff !important;
      color: #000000 !important;
      height: auto !important;
      overflow: visible !important;
    }

    .booklet-zoom-wrapper {
      zoom: 1 !important;
      transform: none !important;
      width: auto !important;
    }

    .booklet-workspace-container {
      max-width: 100% !important;
      padding: 0 !important;
      margin: 0 !important;
    }

    /* Print Mode 0: COMBINED (Default) - Shows both portrait and landscape */
    .is-printing-combined .booklet-section-portrait {
      display: block !important;
    }
    .is-printing-combined .booklet-page-portrait {
      display: flex !important;
      page: portrait-sheet !important;
      break-after: page !important;
      page-break-after: always !important;
    }

    .is-printing-combined .booklet-section-landscape {
      display: block !important;
    }
    .is-printing-combined .booklet-page-landscape {
      display: flex !important;
      page: landscape-sheet !important;
      break-after: page !important;
      page-break-after: always !important;
    }

    .booklet-page-cover {
      display: block !important;
      page: cover-sheet !important;
      break-after: page !important;
      page-break-after: always !important;
      /* The 16:9 sheet is 167.06 mm tall; a hair over the page height spills a blank page. */
      height: 167mm !important;
      max-height: 167mm !important;
      overflow: hidden !important;
    }
    .paper-sheet-cover {
      width: 100% !important;
      max-width: none !important;
      box-shadow: none !important;
      margin: 0 !important;
    }
    .is-printing-landscape .booklet-page-cover {
      display: none !important;
    }

    /* Print Mode 1: PORTRAIT ONLY */
    .is-printing-portrait .booklet-section-landscape,
    .is-printing-portrait .booklet-page-landscape {
      display: none !important;
    }
    .is-printing-portrait .booklet-section-portrait,
    .is-printing-portrait .booklet-page-portrait {
      display: flex !important;
    }

    /* Print Mode 2: LANDSCAPE ONLY */
    .is-printing-landscape .booklet-section-portrait,
    .is-printing-landscape .booklet-page-portrait {
      display: none !important;
    }
    .is-printing-landscape .booklet-section-landscape,
    .is-printing-landscape .booklet-page-landscape {
      display: flex !important;
    }

    .booklet-page {
      box-shadow: none !important;
      border: none !important;
      margin: 0 !important;
      border-radius: 0 !important;
      page-break-after: always !important;
      break-after: page !important;
      width: 100% !important;
    }

    .paper-sheet-portrait {
      width: 100% !important;
      box-shadow: none !important;
      border: none !important;
      margin: 0 !important;
      padding: 0 !important;
      break-after: auto !important;
      page-break-after: auto !important;
    }

    /* Nothing follows the last page of the active section: a forced break there spills a blank sheet. */
    .booklet-section-landscape > .booklet-page-landscape:last-of-type,
    .is-printing-portrait .booklet-section-portrait > .booklet-page:last-of-type {
      break-after: auto !important;
      page-break-after: auto !important;
    }

    .paper-sheet-landscape {
      width: 100% !important;
      max-width: 285mm !important;
      min-height: 195mm !important;
      box-shadow: none !important;
      border: none !important;
      margin: 0 !important;
      padding: 0 !important;
      break-after: auto !important;
      page-break-after: auto !important;
    }
  }
</style>
