<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import { absoluteFontUrls } from "$lib/print_design/font_urls";
  import { dayName, readStartTime } from "$lib/timetable_helpers";
  import { tick, untrack, type Snippet } from "svelte";
  import { reason } from "$lib/eventData.svelte";
  import { bonesOut, isCalm, pop } from "$lib/motion";
  import PageNote from "$lib/components/PageNote.svelte";
  import PageMenu from "$lib/components/PageMenu.svelte";
  import { PRIMARY, SECONDARY } from "$lib/components/ListPage.svelte";
  import { apiCall, getConnectionConfig } from "$lib/api_client";
  import { subscribeBracketUpdates } from "$lib/liveSync";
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
  import { daysTitle } from "$lib/roster_sheet";
  import { parseTimeToMinutes } from "$lib/auto_schedule";
  import { resolveMediaLogos } from "$lib/media_helper";
  import { venueFromAlamat } from "$lib/venue";
  import { FORKI_LOGO_DATA_URL, AMBRILINDO_LOGO_DATA_URL } from "$lib/assets_base64";
  import DaftarJuaraPrintSheet from "$lib/components/DaftarJuaraPrintSheet.svelte";
  import KlasemenMedaliPrintSheet from "$lib/components/KlasemenMedaliPrintSheet.svelte";
  import ResultCoverSheet from "$lib/components/ResultCoverSheet.svelte";
  import DesignSheet from "$lib/components/print_design/DesignSheet.svelte";
  import { piece, type SheetFields } from "$lib/print_design/fields";
  import { BOOK_PRINT_CSS } from "$lib/print_design/print_css";
  import { DesignStore } from "$lib/print_design/store.svelte";
  import { partOf, sizeName, type BlockStyle, type DataElement, type DesignPage } from "$lib/print_design/types";
  import { KIND_NAMES } from "$lib/print_design/types";
  import BracketPaperPage from "$lib/components/BracketPaperPage.svelte";
  import { computePodium, deriveBracketMeta, isFestivalName, winnersToPodium } from "$lib/bracket_layout";
  import { formatTanggalIndonesia, loadCoverSettings, resolveCoverText, signatureOf, type CoverSettings } from "$lib/cover_settings";
  import {
    buildBookletJumpItems,
    computeBookletPreviewScale,
    A4_PORTRAIT_WIDTH_PX,
    CSS_PX_PER_MM,
    type BookletJumpItem,
    type BookletPart,
  } from "$lib/bookletPreview";

  interface Props {
    eventId: number;
    eventName?: string;
    hostAddress?: string;
    /** Cover settings being edited live (from the #cetak channel). */
    coverSettings?: CoverSettings | null;
    /** Reports the event data the cover falls back to (for form placeholders). */
    /**
     * "hasil" = results booklet; "roster_bagan" = cover, the event roster and the brackets of
     * one Jadwal day + tatami (`rosterSelection`).
     */
    mode?: "hasil" | "roster_bagan";
    rosterSelection?: { dayId: number; tatamiId: number } | null;
    /** Results booklet: the whole book, only the results, or only the roster and the brackets. */
    part?: BookletPart;
    /** Kop surat while it is being edited: shown at once, before it is saved. */
    kop?: { nama: string; alamat: string; kontak: string; logoUrl: string | null } | null;
    /** Points out where the kop surat is printed. */
    markKop?: boolean;
    onShowToast?: (msg: string) => void;
    onOpenSchedule?: () => void;
    /** Design that is being edited; without one the saved design of this event is used. */
    design?: DesignStore | null;
    /** Drawn over the sheets: the hands of the editor. */
    overlay?: Snippet<[{ canvas: HTMLElement; scale: number; fields: SheetFields }]>;
    /** Above the sheets, under the toolbar */
    contextBar?: Snippet;
    /** Buttons at the left of the toolbar */
    tools?: Snippet;
  }

  let {
    eventId,
    eventName = "",
    hostAddress = "",
    coverSettings = null,
    mode = "hasil",
    rosterSelection = null,
    part = "all",
    kop = null,
    markKop = false,
    onShowToast,
    onOpenSchedule,
    design = null,
    overlay,
    contextBar,
    tools,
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
          // "Roster Bagan" is for one day: its schedule is that day's
          .filter((d) => d.rows.length > 0 && (mode !== "roster_bagan" || !rosterSelection || d.id === rosterSelection.dayId))
          .map((d) => readSchedule(d, timetable!.tatamis, timetable!.categories, parseTimeToMinutes(readStartTime(eventId)), parseTimeToMinutes(rosterSettings.targetEnd)))
      : []
  );
  let rosterProblems = $derived(validateSchedule(rosterSchedules, { sameCohortRestBufferMin: rosterSettings.restMin }).checks.filter((c) => !c.ok));
  let rosterMerged = $derived(new Map((timetable?.categories ?? []).flatMap((c) => (c.merged_names ? [[c.id, c.merged_names] as const] : []))));
  let rosterHasDays = $derived(rosterSchedules.length > 0);
  let rosterKopLogo = $derived.by(() => {
    if (kop) return kop.logoUrl;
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
    return t("{day} - TATAMI {number}", { day: dayName(g.day_label).toUpperCase(), number: g.tatami_number });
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
  let logoMap = $state<Record<string, string>>({});

  /** Roster Bagan has no results pages of its own. */
  let viewFilter = $derived<BookletPart>(mode === "roster_bagan" ? "all" : part);
  /** Zoom somebody chose; until then the sheets fit the window. */
  let userZoom = $state<number | null>(null);
  let canvasEl = $state<HTMLDivElement | null>(null);
  let canvasWidth = $state<number>(0);
  /** The page that is in view. */
  let currentId = $state("");
  let isExportingPdf = $state(false);
  let exportSuccessMessage = $state<string | null>(null);
  let exportErrorMessage = $state<string | null>(null);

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
  let editableEventName = $state("");
  let savedTempat = $state("");
  let editableTempat = $derived(kop ? venueFromAlamat(kop.alamat) : savedTempat);
  let editableTanggal = $state("");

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
      badge: cover.badge ?? t("BAGAN PERTANDINGAN"),
      judul: cover.judul ?? (g ? t("BAGAN: {where}", { where: groupTitle(g) }) : t("BAGAN PERTANDINGAN")),
    };
  });
  let eventLogoUrl = $derived.by(() => {
    if (kop) return kop.logoUrl;
    const path = bookletData?.event_info?.logo;
    if (!path) return null;
    return logoMap[path] || (path.startsWith("data:") || path.startsWith("http") || path.startsWith("/img/") ? path : null);
  });
  let coverLogoUrl = $derived(cover.logoMode === "none" ? null : cover.logoMode === "custom" ? cover.customLogo : eventLogoUrl);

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

  $effect(() => {
    void eventId;
    untrack(() => {
      bookletData = null;
      void loadData();
    });
  });

  // A result or the Jadwal changed on any laptop: never print an old book.
  $effect(() => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    const refresh = () => {
      clearTimeout(timer);
      timer = setTimeout(() => (isExportingPdf ? refresh() : void loadData()), 600);
    };
    const stop = subscribeBracketUpdates(refresh);
    return () => {
      stop();
      clearTimeout(timer);
    };
  });

  let asked = 0;
  async function loadData() {
    if (!eventId) return;
    const mine = ++asked;
    isLoading = !bookletData;
    errorMessage = null;
    try {
      const res = await apiCall<ResultsBookletData>("get_results_booklet_data", {
        eventId,
        event_id: eventId,
      });
      if (mine !== asked) return;
      bookletData = res;
      editableEventName = res.event_info.nama_event;
      savedTempat = res.event_info.tempat;
      editableTanggal = res.event_info.tanggal;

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
      if (mine !== asked) return;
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
      if (mine === asked) errorMessage = reason(err);
    } finally {
      if (mine === asked) isLoading = false;
    }
  }

  

  /** The paper of the book, only for as long as it is being printed. */
  function printBook() {
    document.getElementById("print-page-orientation-style")?.remove();
    const paper = document.createElement("style");
    paper.id = "print-page-orientation-style";
    paper.textContent = BOOK_PRINT_CSS;
    document.head.appendChild(paper);
    window.addEventListener("afterprint", () => paper.remove(), { once: true });
    window.print();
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
          const res = await fetch(u);
          // A path that does not exist answers with the app's own page.
          if (!res.ok || res.headers.get("content-type")?.includes("text/html")) return;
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
  async function preparePrintHtml(): Promise<{ html: string; assets: Record<string, string> }> {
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
              inlinedCss += absoluteFontUrls(rule.cssText, sheet.href || document.baseURI) + "\n";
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
  <title>${editableEventName || t("Buku hasil turnamen")}</title>
  <style>
${inlinedCss}
    @page { margin: 0; }
    ${BOOK_PRINT_CSS}
    body {
      background: #ffffff !important;
      color: #000000 !important;
      margin: 0 !important;
      padding: 0 !important;
      font-family: system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
      -webkit-print-color-adjust: exact !important;
      print-color-adjust: exact !important;
    }
  </style>
</head>
<body class="bg-white text-black">
  <main class="booklet-workspace-container">
    ${cloned.innerHTML}
  </main>
</body>
</html>`;
    return { html, assets };
  }

  function saved(message: string) {
    if (onShowToast) return onShowToast(message);
    exportSuccessMessage = message;
    setTimeout(() => (exportSuccessMessage = null), 6000);
  }

  async function handleExportPdf() {
    if (!bookletData || isExportingPdf) return;
    isExportingPdf = true;
    exportErrorMessage = null;

    try {
      const cleanEventName = (editableEventName || t("Turnamen")).replace(/[^a-zA-Z0-9]/g, "_");
      const suggestedFilename =
        mode === "roster_bagan" && selectedGroup
          ? t("BAGAN_{where}_{event}.pdf", { where: groupTitle(selectedGroup).replace(/[^A-Z0-9]+/gi, "_"), event: cleanEventName }).replace(/_+/g, "_")
          : t("Buku_Hasil_{event}_{date}.pdf", { event: cleanEventName, date: new Date().toISOString().slice(0, 10) });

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
        const { html: htmlContent, assets } = await preparePrintHtml();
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
          saved(t("PDF tersimpan: {path}", { path: savedPath }));
        }
      } else {
        const { html: htmlContent, assets } = await preparePrintHtml();
        const host = hostAddress || getConnectionConfig().hostUrl || window.location.origin;
        const res = await fetch(`${host.replace(/\/$/, "")}/api/export/html-to-pdf`, {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ html_content: htmlContent, filename: suggestedFilename, assets }),
        });

        if (!res.ok) {
          throw new Error(t("PDF belum bisa dibuat ({status}). {text}", { status: res.status, text: await res.text() }));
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
        saved(t("PDF terunduh: {name}", { name: suggestedFilename }));
      }
    } catch (err: any) {
      console.error("Gagal export PDF:", err);
      exportErrorMessage = reason(err);
    } finally {
      isExportingPdf = false;
    }
  }

  let ownDesign = $state.raw<DesignStore | null>(null);
  $effect(() => {
    if (design) return;
    const mine = new DesignStore(eventId, mode, hiddenCovers);
    ownDesign = mine;
    void mine.load();
  });
  /** Covers that were switched off before there was an editor */
  let hiddenCovers = $derived([...(cover.enabled ? [] : ["cover" as const]), ...(cover.penutupEnabled ? [] : ["back" as const])]);
  let store = $derived(design ?? ownDesign);

  /** The pages that are in this document now, in their order. An own page goes along with the one before it. */
  let bookPages = $derived.by((): DesignPage[] => {
    const all = store?.design.pages ?? [];
    let part: BookletPart | null = null;
    const list: DesignPage[] = [];
    for (const [i, p] of all.entries()) {
      part = partOf(p.kind) ?? part ?? all.slice(i).map((q) => partOf(q.kind)).find(Boolean) ?? "portrait";
      if (p.hidden || (viewFilter !== "all" && part !== viewFilter)) continue;
      if (p.kind === "roster" && !(timetable && rosterHasDays)) continue;
      // In front of the brackets of a day and tatami, wherever these are
      if (p.kind !== "day-cover") list.push(p);
    }
    return list;
  });
  let dayCover = $derived(store?.design.pages.find((p) => p.kind === "day-cover" && !p.hidden));
  let bracketItems = $derived(dayCover ? lampiranItems : lampiranItems.filter((i) => i.kind === "bracket"));

  /** How many sheets a page takes; the lists tell it once they are drawn. */
  let listCounts = $state<Record<string, number>>({});
  const sheetCount = (p: DesignPage) => (p.kind === "bracket" ? bracketItems.length : (listCounts[p.id] ?? 1));
  let firstSheet = $derived.by(() => {
    let n = 1;
    return new Map(bookPages.map((p) => { const at = n; n += sheetCount(p); return [p.id, at]; }));
  });
  let sheetTotal = $derived(bookPages.reduce((n, p) => n + sheetCount(p), 0));
  let lastPageId = $derived(bookPages.findLast((p) => sheetCount(p) > 0)?.id);
  /** Sheets a page takes, for the editor */
  export function sheetsOf(id: string): number {
    if (id === "day-cover") return lampiranItems.filter((i) => i.kind === "cover").length;
    if (id === "bracket") return lampiranItems.filter((i) => i.kind === "bracket").length;
    const p = bookPages.find((q) => q.id === id);
    return p ? sheetCount(p) : 0;
  }

  let kopNow = $derived({
    nama: (kop ? kop.nama : timetable?.kop_surat?.nama_organisasi) || "",
    alamat: (kop ? kop.alamat : timetable?.kop_surat?.alamat) || "",
    kontak: (kop ? kop.kontak : timetable?.kop_surat?.kontak) || "",
  });
  /** What the fields say on every sheet */
  let eventFields = $derived.by((): SheetFields => {
    const top = bookletData?.standings_kontingen ?? [];
    const medals = (i: number) => (top[i] ? t("{g} emas, {s} perak, {b} perunggu", { g: top[i].gold, s: top[i].silver, b: top[i].bronze }) : "");
    const it = coverText;
    const one = (x: string) => x.replace(/\s*\n\s*/g, ", ");
    return {
      text: {
        tulisan_atas: it.federasi,
        label_sampul: it.badge,
        judul_sampul: it.judul,
        judul_penutup: it.penutupJudul,
        nama_event_sampul: it.namaEvent,
        gedung_sampul: it.tempat,
        tanggal_sampul: it.tanggal,
        ucapan: it.penutupPesan,
        nama_event: editableEventName || eventName,
        tanggal: formatTanggalIndonesia(editableTanggal),
        gedung: editableTempat,
        alamat: one(kopNow.alamat),
        penyelenggara: kopNow.nama,
        kontak: kopNow.kontak,
        alamat_kontak: [one(kopNow.alamat), kopNow.kontak].filter(Boolean).join(" • "),
        event_lengkap: [editableEventName, editableTempat?.trim(), editableTanggal?.trim()].filter(Boolean).join(" • "),
        event_rapi: [editableEventName || eventName, editableTempat?.trim(), formatTanggalIndonesia(editableTanggal)].filter(Boolean).join(" • "),
        event_bagan: [editableEventName, editableTempat, editableTanggal].filter((x) => x && x.trim()).join(" • "),
        juara_umum_1: top[0]?.nama ?? "",
        juara_umum_2: top[1]?.nama ?? "",
        juara_umum_3: top[2]?.nama ?? "",
        medali_juara_1: medals(0),
        medali_juara_2: medals(1),
        medali_juara_3: medals(2),
        jumlah_kontingen: String(top.length),
        jumlah_kelas: String(bookletData?.category_winners?.length ?? 0),
        jumlah_medali: String(bookletData?.grand_total ?? 0),
        jumlah_halaman: String(sheetTotal),
      },
      image: {
        logo_sampul: coverLogoUrl,
        logo_event: rosterKopLogo ?? eventLogoUrl,
        logo_roster: rosterKopLogo ?? FORKI_LOGO_DATA_URL,
        logo_juara_1: (top[0]?.logo && logoMap[top[0].logo]) || null,
        logo_juara_2: (top[1]?.logo && logoMap[top[1].logo]) || null,
        logo_juara_3: (top[2]?.logo && logoMap[top[2].logo]) || null,
      },
    };
  });
  /** The same with what differs on this sheet */
  function fieldsOf(p: DesignPage, i: number, more: Record<string, string> = {}): SheetFields {
    const n = sheetCount(p);
    return { ...eventFields, text: { ...eventFields.text, halaman: String((firstSheet.get(p.id) ?? 1) + i), urutan_lembar: n > 1 ? ` (${i + 1}/${n})` : "", ...more } };
  }
  /** Example of the fields, for pictures of a design */
  export function sampleFields(): SheetFields {
    const g = lampiranItems.find((i) => i.kind === "cover") as { group: BracketGroup } | undefined;
    const b = activeBrackets[0];
    const day = rosterSchedules[0];
    return {
      ...eventFields,
      text: {
        ...eventFields.text,
        halaman: "1",
        urutan_lembar: "",
        judul_bagan: b ? bracketTitle(b) : "(001) KUMITE -60 KG PUTRA",
        judul_pembatas: g ? groupTitle(g.group) : t("HARI 1 - TATAMI 1"),
        tanggal_pembatas: g?.group.day_date ? formatTanggalIndonesia(g.group.day_date) : "",
        judul_hari: day ? daysTitle(rosterSchedules) : t("HARI 1"),
        jam_mulai: "",
      },
    };
  }
  $effect(() => {
    void [eventFields.text, eventFields.image];
    untrack(() => store?.dropTaken());
  });
  const bracketTitle = (b: TatamiBookletCategory) => `${b.bagan_kode ? `(${b.bagan_kode}) ` : ""}${b.bagan_nama || b.category_name}`;

  const listOf = (p: DesignPage) => store?.settled(p)?.find((e): e is DataElement => e.type === "data") ?? null;
  const boxOf = (e: DataElement | null) => (e ? { w: e.w, h: e.h, scale: e.style?.scale ?? 1 } : null);
  const lookOf = (e: DataElement | null): BlockStyle | null => e?.style ?? null;

  const PAGE_IDS: Partial<Record<DesignPage["kind"], string>> = { cover: "page-cover", back: "page-back-cover", "klasemen-kontingen": "page-klasemen", "klasemen-perguruan": "page-klasemen-perguruan", juara: "page-daftar-juara", roster: "page-roster" };
  const pageDomId = (p: DesignPage) => PAGE_IDS[p.kind] ?? `page-${p.id}`;
  /** Shows the first sheet of a page of the design. */
  export function showPage(id: string): boolean {
    const el = document.querySelector<HTMLElement>(`[data-sheet^="${id}:"]`)?.closest<HTMLElement>(".booklet-page");
    return !!el && goTo(el.id);
  }

  /** Shows this page (id of the sheet). False when it is not in the document. */
  export function goTo(id: string): boolean {
    const el = document.getElementById(id);
    if (!el || !canvasEl) return false;
    const top = canvasEl.scrollTop + el.getBoundingClientRect().top - canvasEl.getBoundingClientRect().top - 16;
    // Far away: straight there, or everything in between has to be drawn.
    const far = Math.abs(top - canvasEl.scrollTop) > canvasEl.clientHeight * 4;
    canvasEl.scrollTo({ top: Math.max(0, top), behavior: far || isCalm() ? "auto" : "smooth" });
    return true;
  }

  let looking = 0;
  /** Which page is in view, for the name on the page menu. */
  function look() {
    cancelAnimationFrame(looking);
    looking = requestAnimationFrame(() => {
      if (!canvasEl) return;
      const line = canvasEl.getBoundingClientRect().top + canvasEl.clientHeight * 0.35;
      let found = jumpItems[0]?.id ?? "";
      for (const item of jumpItems) {
        const el = document.getElementById(item.id);
        if (!el) continue;
        if (el.getBoundingClientRect().top > line) break;
        found = item.id;
      }
      currentId = found;
    });
  }
  $effect(() => {
    void [jumpItems, previewScale, isLoading];
    look();
  });

  /** Ctrl and the wheel: around the pointer, as in other programs */
  $effect(() => {
    const el = canvasEl;
    if (!el) return;
    const onwheel = async (e: WheelEvent) => {
      if (!e.ctrlKey) return;
      e.preventDefault();
      const c = el.getBoundingClientRect(), from = previewScale;
      const x = e.clientX - c.left + el.scrollLeft, y = e.clientY - c.top + el.scrollTop;
      userZoom = Math.max(0.25, Math.min(3, Math.round(from * (e.deltaY < 0 ? 1.1 : 1 / 1.1) * 100) / 100));
      await tick();
      const k = previewScale / from;
      el.scrollLeft = x * k - (e.clientX - c.left);
      el.scrollTop = y * k - (e.clientY - c.top);
    };
    el.addEventListener("wheel", onwheel, { passive: false });
    return () => el.removeEventListener("wheel", onwheel);
  });

  /** Zooms and keeps the same place of the book in view. */
  async function zoomTo(next: number | null) {
    const at = canvasEl ? canvasEl.scrollTop / Math.max(1, canvasEl.scrollHeight) : 0;
    userZoom = next === null ? null : Math.max(0.25, Math.min(3, Math.round(next * 20) / 20));
    await tick();
    if (canvasEl) canvasEl.scrollTop = at * canvasEl.scrollHeight;
  }

  // Filtered brackets that actually have matches
  let activeBrackets = $derived(
    lampiranItems.filter((i) => i.kind === "bracket").map((i) => (i as { b: TatamiBookletCategory }).b)
  );

  let widestSheetPx = $derived(Math.max(A4_PORTRAIT_WIDTH_PX, ...bookPages.map((p) => p.w * CSS_PX_PER_MM)));

  let previewScale = $derived(
    userZoom ?? computeBookletPreviewScale({
      canvasWidthPx: canvasWidth,
      widestSheetPx,
      horizontalPaddingPx: 64,
    })
  );

  let jumpItems = $derived(
    buildBookletJumpItems(
      bookPages.map((p) => ({ id: pageDomId(p), kind: p.kind, name: p.name })),
      bracketItems.map((item) =>
        item.kind === "cover"
          ? { id: `page-${item.key}`, label: t("{day}, Tatami {number}", { day: dayName(item.group.day_label), number: item.group.tatami_number }), isGroup: true }
          : { id: `page-bagan-${item.b.bagan_id ?? item.b.category_id}`, label: `${item.b.bagan_kode ? `${item.b.bagan_kode} ` : ""}${item.b.bagan_nama || item.b.category_name}` }
      )
    )
  );

  /** Roster Bagan: this tatami has no bagan that day. */
  let nothingHere = $derived(mode === "roster_bagan" && lampiranItems.length === 0 && !bookPages.some((p) => p.kind === "custom"));
  let ready = $derived(!!bookletData && !isLoading && !nothingHere && jumpItems.length > 0 && !!store && store.loading !== "loading");
</script>

<!-- One sheet of the document. `plain` = how it looks without a design of its own. -->
{#snippet sheet(p: DesignPage, i: number, o: { id: string; name: string; fields: SheetFields; last: boolean; plain?: Snippet; block?: Snippet<[DataElement]> })}
  <section id={o.id} class="booklet-page size-{sizeName(p)}" class:last={o.last}>
    <div class="no-print mx-auto text-sm font-semibold text-zinc-300" style="width: {p.w}mm; padding-bottom: {8 / previewScale}px">
      <span style="font-size: {13 / previewScale}px; line-height: 1.4">{o.name}</span>
    </div>
    <DesignSheet page={p} elements={store?.elements(p, i) ?? null} fields={o.fields} stored={store?.pictures} sheet="{p.id}:{i}" plain={o.plain} block={o.block} typing={store?.active?.page === p.id && store.active.index === i ? store.typing : null} editing={!!design} />
  </section>
{/snippet}

{#snippet coverPage(p: DesignPage, last: boolean)}
  {#snippet plain()}
    <ResultCoverSheet
      federasi={coverText.federasi}
      badge={coverText.badge}
      judul={p.kind === "back" ? coverText.penutupJudul : coverText.judul}
      judulOneLine={mode === "roster_bagan"}
      judulField={p.kind === "back" ? "judul_penutup" : undefined}
      namaEvent={coverText.namaEvent}
      tempat={p.kind === "back" ? coverText.penutupPesan : coverText.tempat}
      tempatField={p.kind === "back" ? "ucapan" : undefined}
      tanggal={coverText.tanggal}
      showSupportedBy={cover.showSupportedBy}
      logoUrl={coverLogoUrl}
      backgroundUrl={cover.customBackground}
      backgroundBox={cover.backgroundBox}
    />
  {/snippet}
  {@render sheet(p, 0, { id: pageDomId(p), name: KIND_NAMES[p.kind], fields: fieldsOf(p, 0), last, plain })}
{/snippet}

<!-- Page of a list: the list fills as many sheets as it needs -->
{#snippet listSheet(p: DesignPage, content: Snippet, i: number, count: number, more?: Record<string, string>)}
  {#snippet block(_: DataElement)}{@render content()}{/snippet}
  {@render sheet(p, i, {
    id: i === 0 ? pageDomId(p) : `${pageDomId(p)}-${i + 1}`,
    name: count > 1 ? t("{name}, halaman {i} dari {n}", { name: KIND_NAMES[p.kind], i: i + 1, n: count }) : KIND_NAMES[p.kind],
    fields: fieldsOf(p, i, more),
    last: p.id === lastPageId && i === count - 1,
    plain: content,
    block,
  })}
{/snippet}

{#snippet klasemenPage(p: DesignPage, data: ResultsBookletData)}
  {@const list = listOf(p)}
  {#snippet paper(content: Snippet, i: number, count: number)}{@render listSheet(p, content, i, count)}{/snippet}
  <KlasemenMedaliPrintSheet
    {paper}
    only={p.kind === "klasemen-perguruan" ? "perguruan" : "kontingen"}
    box={boxOf(list)}
    look={lookOf(list)}
    oncount={(n) => (listCounts[p.id] = n)}
    standingsKontingen={data.standings_kontingen}
    standingsPerguruan={data.standings_perguruan}
    totalGold={data.total_gold}
    totalSilver={data.total_silver}
    totalBronze={data.total_bronze}
    grandTotal={data.grand_total}
    eventName={editableEventName}
    subTitle={[editableTempat?.trim(), editableTanggal?.trim()].filter(Boolean).join(" • ")}
    pageLabelKontingen={t("Halaman 2 • Rekapitulasi Medali Kontingen")}
    pageLabelPerguruan={t("Halaman 2B • Rekapitulasi Medali Perguruan")}
    {logoMap}
    {signature}
  />
{/snippet}

{#snippet juaraPage(p: DesignPage)}
  {@const list = listOf(p)}
  {#snippet frame(content: Snippet, i: number, count: number)}{@render listSheet(p, content, i, count)}{/snippet}
  <DaftarJuaraPrintSheet
    {frame}
    box={boxOf(list)}
    look={lookOf(list)}
    oncount={(n) => (listCounts[p.id] = n)}
    bagans={juaraBagans}
    {baganDays}
    eventName={editableEventName}
    pageLabel={t("Halaman 3 • Podium Semua Kategori")}
    {logoMap}
    {signature}
  />
{/snippet}

{#snippet rosterPage(p: DesignPage, tt: TimetableEditorData)}
  {@const list = listOf(p)}
  {@const box = boxOf(list)}
  <!-- The same sheets as Jadwal's print -->
  {#snippet frame(content: Snippet, i: number, count: number, day: { title: string; start: string })}
    {#snippet paper()}
      {#if box}
        <div style:zoom={box.scale === 1 ? undefined : box.scale}><div style="width: {box.w / box.scale}mm; height: {box.h / box.scale}mm;">{@render content()}</div></div>
      {:else}
        <div class="roster-paper-box">{@render content()}</div>
      {/if}
    {/snippet}
    {@render listSheet(p, paper, i, count, { judul_hari: day.title, jam_mulai: day.start })}
  {/snippet}
  <RosterSheet
    days={rosterSchedules}
    notPlayed={notPlayed(tt.categories)}
    merged={rosterMerged}
    timezone={rosterSettings.timezoneLabel}
    eventName={editableEventName || eventName}
    kopNama={kopNow.nama}
    kopAlamat={kopNow.alamat}
    kopKontak={kopNow.kontak}
    kopLogo={rosterKopLogo}
    {box}
    look={lookOf(list)}
    oncount={(n) => (listCounts[p.id] = n)}
    {frame}
  />
{/snippet}

{#snippet dayCoverPage(p: DesignPage, group: BracketGroup, key: string, i: number)}
  {#snippet plain()}
    <div class="group-cover">
      <div class="group-cover-label" {...piece("label", t("Label"))}>{t("BAGAN:")}</div>
      <div class="group-cover-title" {...piece("judul", t("Judul"), "{judul_pembatas}")}>{groupTitle(group)}</div>
      <div class="group-cover-event" {...piece("event", t("Nama event"), "{nama_event}")}>{editableEventName || eventName}</div>
      {#if group.day_date}
        <div class="group-cover-date" {...piece("tanggal", t("Tanggal"), "{tanggal_pembatas}")}>{formatTanggalIndonesia(group.day_date)}</div>
      {/if}
    </div>
  {/snippet}
  {@render sheet(p, i, {
    id: `page-${key}`,
    name: t("{day}, Tatami {number}", { day: dayName(group.day_label), number: group.tatami_number }),
    fields: fieldsOf(p, i, { judul_pembatas: groupTitle(group), tanggal_pembatas: formatTanggalIndonesia(group.day_date), halaman: "" }),
    last: false,
    plain,
  })}
{/snippet}

{#snippet bracketPage(p: DesignPage, b: TatamiBookletCategory, i: number)}
  {@const name = b.bagan_nama || b.category_name}
  {@const meta = deriveBracketMeta(name, b.bagan_pool)}
  <!-- Same page as printing from the bagan channel (BracketPaperPage). -->
  {#snippet tree(widthMm: number, heightMm: number, bare: boolean)}
    <BracketPaperPage
      kind={isFestivalName(name) ? "festival" : "elim"}
      matches={b.matches}
      categoryName={name}
      baganKode={b.bagan_kode}
      eventName={editableEventName}
      eventVenue={editableTempat}
      eventDate={editableTanggal}
      {logoMap}
      {meta}
      podium={computePodium(b.matches, meta, winnersToPodium(b.winners), hasRepechage(name))}
      festivalGroupCount={b.bagan_pool ?? 0}
      festivalLayout={b.bagan_layout_type}
      {widthMm}
      {heightMm}
      {bare}
    />
  {/snippet}
  {#snippet plain()}{@render tree(281, 194, false)}{/snippet}
  {#snippet block(e: DataElement)}{@render tree(e.w, e.h, true)}{/snippet}
  {@render sheet(p, i, {
    id: `page-bagan-${b.bagan_id ?? b.category_id}`,
    name: `${b.bagan_kode ? `${b.bagan_kode} ` : ""}${name}`,
    fields: fieldsOf(p, i, { judul_bagan: bracketTitle(b), ...(isFestivalName(name) ? { event_bagan: "" } : {}) }),
    last: p.id === lastPageId && i === bracketItems.length - 1,
    plain,
    block,
  })}
{/snippet}

<svelte:head>
  {@html `<style>${BOOK_PRINT_CSS}</style>`}
</svelte:head>

<div class="relative h-full flex flex-col bg-[#0b0d13] text-zinc-100 font-sans overflow-hidden select-none print-view-root is-printing-combined">
  <header class="no-print relative z-20 bg-[#14161b] border-b border-white/[0.08] px-4 py-2.5 flex flex-wrap items-center gap-2 shrink-0">
    <PageMenu items={jumpItems} current={currentId} onpick={goTo} disabled={!ready} />
    {@render tools?.()}
    <div class="ml-auto flex items-center gap-2">
      <button type="button" onclick={handleExportPdf} disabled={!ready || isExportingPdf} aria-busy={isExportingPdf} class="{SECONDARY} {isExportingPdf ? 'working !opacity-100' : ''}">
        <svg class="w-[18px] h-[18px]" fill="none" stroke="currentColor" stroke-width="2" viewBox="0 0 24 24" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M12 4v11m0 0l-4-4m4 4l4-4M4 17v1a2 2 0 002 2h12a2 2 0 002-2v-1" /></svg>
        {isExportingPdf ? t("Menyimpan PDF…") : t("Simpan PDF")}
      </button>
      <button type="button" onclick={printBook} disabled={!ready} class={PRIMARY}>
        <svg class="w-[18px] h-[18px]" fill="none" stroke="currentColor" stroke-width="2" viewBox="0 0 24 24" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M17 17h2a2 2 0 002-2v-4a2 2 0 00-2-2H5a2 2 0 00-2 2v4a2 2 0 002 2h2m2 4h6a2 2 0 002-2v-4H7v4a2 2 0 002 2zm8-12V5a2 2 0 00-2-2H9a2 2 0 00-2 2v4h10z" /></svg>
        {t("Cetak")}
      </button>
    </div>
  </header>

  {#if exportSuccessMessage}
    <p class="no-print px-4 py-2.5 bg-emerald-500/15 border-b border-emerald-500/40 text-sm text-emerald-100" role="status">{exportSuccessMessage}</p>
  {/if}
  {#if exportErrorMessage}
    <div class="no-print px-4 py-2 bg-rose-500/15 border-b border-rose-500/40 flex items-center gap-3 text-sm text-rose-50" role="alert">
      <span class="flex-1 min-w-0 break-words"><strong>{t("PDF belum bisa disimpan.")}</strong> {exportErrorMessage}</span>
      <button type="button" onclick={handleExportPdf} class="h-9 px-3 rounded-lg bg-white text-black font-bold cursor-pointer shrink-0">{t("Coba lagi")}</button>
      <button type="button" onclick={() => (exportErrorMessage = null)} aria-label={t("Tutup")} class="w-9 h-9 rounded-lg hover:bg-white/10 flex items-center justify-center cursor-pointer shrink-0"><svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" d="M6 18L18 6M6 6l12 12" /></svg></button>
    </div>
  {/if}
  {#if ready && rosterHasDays && viewFilter !== "portrait" && rosterProblems.length > 0}
    <div class="no-print px-4 py-2 bg-amber-500/10 border-b border-amber-500/40 flex items-center gap-3 text-sm text-amber-100" role="alert">
      <svg class="w-[18px] h-[18px] shrink-0 text-amber-300" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M12 9v4m0 4h.01M10.3 3.9L1.8 18a2 2 0 001.7 3h17a2 2 0 001.7-3L13.7 3.9a2 2 0 00-3.4 0z" /></svg>
      <span class="flex-1 min-w-0 font-semibold">{t("Jadwalnya masih ada {n} masalah. Perbaiki dulu sebelum dibagikan.", { n: rosterProblems.length })}</span>
      {#if onOpenSchedule}<button type="button" onclick={onOpenSchedule} class="h-9 px-3 rounded-lg bg-white text-black font-bold cursor-pointer shrink-0">{t("Buka Jadwal")}</button>{/if}
    </div>
  {/if}

  <!-- ================= IN-APP DOCUMENT WORKSPACE CANVAS ================= -->
  {@render contextBar?.()}
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <div
    bind:this={canvasEl}
    onscroll={look}
    tabindex={overlay ? 0 : undefined}
    role={overlay ? "application" : undefined}
    aria-label={overlay ? t("Lembar cetak") : undefined}
    class="outline-none relative flex-1 min-h-0 flex flex-col overflow-auto p-4 sm:p-6 bg-[#0b0d13] print:block print:bg-white print:p-0 {overlay ? '' : 'select-text'}"
    aria-busy={isLoading}
  >
    {#if errorMessage && !bookletData}
      <PageNote failed title={t("Halaman cetak belum bisa disiapkan")} text={errorMessage}>
        <button type="button" onclick={() => loadData()} class={PRIMARY}>{t("Coba lagi")}</button>
      </PageNote>
    {:else if bookletData && nothingHere}
      <PageNote title={bracketGroups.some((g) => g.bagan_ids.length > 0) ? t("Tatami ini kosong di hari itu") : t("Belum ada bagan di Jadwal")} icon="M8 7V3m8 4V3M4 11h16M5 5h14a1 1 0 011 1v13a1 1 0 01-1 1H5a1 1 0 01-1-1V6a1 1 0 011-1z">
        {#if onOpenSchedule}<button type="button" onclick={onOpenSchedule} class={PRIMARY}>{t("Buka Jadwal")}</button>{/if}
      </PageNote>
    {:else if bookletData}
      <div
        class="booklet-zoom-wrapper mx-auto shrink-0"
        class:mark-kop={markKop}
        style="width: {widestSheetPx}px; zoom: {previewScale};"
      >
      <main class="booklet-workspace-container mx-auto">
        {#each bookPages as p (p.id)}
          {#if p.kind === "cover" || p.kind === "back"}
            {@render coverPage(p, p.id === lastPageId)}
          {:else if p.kind === "klasemen-kontingen" || p.kind === "klasemen-perguruan"}
            {@render klasemenPage(p, bookletData)}
          {:else if p.kind === "juara"}
            {@render juaraPage(p)}
          {:else if p.kind === "roster" && timetable}
            {@render rosterPage(p, timetable)}
          {:else if p.kind === "custom"}
            {@render sheet(p, 0, { id: pageDomId(p), name: p.name || KIND_NAMES.custom, fields: fieldsOf(p, 0), last: p.id === lastPageId })}
          {:else if p.kind === "bracket"}
            {#if activeBrackets.length === 0}
              <p class="no-print text-center text-zinc-300 font-semibold" style="font-size: {14 / previewScale}px">{coverSettings?.lampiranDays ? t("Tidak ada bagan di hari yang dipilih") : t("Belum ada bagan")}</p>
            {/if}
            {#each bracketItems as item, i (item.key)}
              {#if item.kind === "cover"}
                {#if dayCover}{@render dayCoverPage(dayCover, item.group, item.key, i)}{/if}
              {:else}
                {@render bracketPage(p, item.b, i)}
              {/if}
            {/each}
          {/if}
        {/each}
      </main>
      </div>
      {#if overlay && canvasEl && ready}{@render overlay({ canvas: canvasEl, scale: previewScale, fields: eventFields })}{/if}
    {/if}
  </div>
  <div class="no-print absolute bottom-4 right-6 z-20 flex items-center gap-0.5 h-10 px-1 rounded-xl bg-[#1b1e25] border border-white/[0.16] shadow-xl" role="group" aria-label={t("Ukuran pratinjau")}>
    <button type="button" onclick={() => zoomTo(previewScale - 0.1)} disabled={!ready || previewScale <= 0.25} aria-label={t("Perkecil")} title={t("Perkecil")} class="w-9 h-8 rounded-lg flex items-center justify-center text-zinc-300 hover:text-white hover:bg-white/[0.1] transition-colors cursor-pointer disabled:opacity-40 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/50">
      <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" d="M5 12h14" /></svg>
    </button>
    <span class="w-12 text-center text-sm font-semibold text-zinc-200 tabular-nums">{Math.round(previewScale * 100)}%</span>
    <button type="button" onclick={() => zoomTo(previewScale + 0.1)} disabled={!ready || previewScale >= 3} aria-label={t("Perbesar")} title={t("Perbesar")} class="w-9 h-8 rounded-lg flex items-center justify-center text-zinc-300 hover:text-white hover:bg-white/[0.1] transition-colors cursor-pointer disabled:opacity-40 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/50">
      <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" d="M12 5v14M5 12h14" /></svg>
    </button>
    {#if userZoom !== null}
      <button in:pop type="button" onclick={() => zoomTo(null)} class="h-8 px-2.5 rounded-lg text-sm font-semibold text-zinc-200 hover:text-white hover:bg-white/[0.1] transition-colors cursor-pointer whitespace-nowrap focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/50">{t("Pas layar")}</button>
    {/if}
  </div>
  {#if isLoading}
    <div out:bonesOut class="no-print bones absolute inset-0 top-[61px] z-10 bg-[#0b0d13] flex flex-col items-center gap-8 p-6" role="status">
      <span class="sr-only">{t("Menyiapkan halaman cetak")}</span>
      <div class="bone w-full max-w-[1120px] aspect-[16/9] shrink-0" aria-hidden="true"></div>
      <div class="bone w-[70%] max-w-[794px] aspect-[210/297] shrink-0" aria-hidden="true"></div>
    </div>
  {/if}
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

  .booklet-page {
    margin-bottom: 2.5rem;
  }

  /* Kop surat is open: this is where it is printed. Screen only. */
  @media screen {
    .mark-kop :global(.roster-head),
    .mark-kop:not(:has(:global(.roster-head))) :global(#page-cover .cover-meta) {
      outline: 3px solid #f59e0b;
      outline-offset: 3px;
      border-radius: 2px;
    }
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
  }
</style>
