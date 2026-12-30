<!--
  #cetak channel: one place to preview and print documents: the results booklet (with a
  customizable cover and a day filter for the bracket attachment) and the Roster Bagan of
  one Jadwal day and tatami. The kop surat (organisation, venue, contact) is set here too.
-->
<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import { onDestroy, tick, untrack } from "svelte";
  import Dialog, { FIELD, LABEL } from "$lib/components/Dialog.svelte";
  import { SECONDARY } from "$lib/components/ListPage.svelte";
  import PerguruanLogoPickerModal from "$lib/components/PerguruanLogoPickerModal.svelte";
  import PrintSection from "$lib/components/PrintSection.svelte";
  import ResultsBookletView from "$lib/components/ResultsBookletView.svelte";
  import Segmented from "$lib/components/Segmented.svelte";
  import Tick from "$lib/components/Tick.svelte";
  import { invoke } from "$lib/api_client";
  import BlockPanel from "$lib/components/print_design/BlockPanel.svelte";
  import ContextBar from "$lib/components/print_design/ContextBar.svelte";
  import DesignStage from "$lib/components/print_design/DesignStage.svelte";
  import Icon, { type IconName } from "$lib/components/print_design/Icon.svelte";
  import ImagePanel from "$lib/components/print_design/ImagePanel.svelte";
  import LayersPanel from "$lib/components/print_design/LayersPanel.svelte";
  import PagesPanel from "$lib/components/print_design/PagesPanel.svelte";
  import ShapePanel from "$lib/components/print_design/ShapePanel.svelte";
  import TemplatePanel from "$lib/components/print_design/TemplatePanel.svelte";
  import TextPanel from "$lib/components/print_design/TextPanel.svelte";
  import { colorsOf } from "$lib/print_design/colors";
  import { image, inkFor, put, words } from "$lib/print_design/make";
  import { ratioOf, readPicture } from "$lib/print_design/pictures";
  import { DesignStore } from "$lib/print_design/store.svelte";
  import type { PageKind } from "$lib/print_design/types";
  import { FORKI_LOGO_DATA_URL } from "$lib/assets_base64";
  import type { BookletPart } from "$lib/bookletPreview";
  import { reason } from "$lib/eventData.svelte";
  import { subscribeBracketUpdates } from "$lib/liveSync";
  import { resolveMediaLogos } from "$lib/media_helper";
  import { bonesOut, pop, popOut } from "$lib/motion";
  import { dayName } from "$lib/timetable_helpers";
  import { venueFromAlamat } from "$lib/venue";
  import { registerUnsavedGuard } from "$lib/unsavedGuard.svelte";
  import type { BaganDaysResult, BracketGroup, KopSurat, TatamiItem } from "$lib/types";
  import {
    clearCoverSettings,
    defaultCoverSettings,
    loadCoverSettings,
    saveCoverSettings,
    signatureOf,
    type CoverSettings,
  } from "$lib/cover_settings";

  interface Props {
    eventId: number;
    eventName?: string;
    hostAddress?: string;
    onShowToast?: (msg: string) => void;
    onOpenSchedule?: () => void;
  }

  let { eventId, eventName = "", hostAddress = "", onShowToast, onOpenSchedule }: Props = $props();

  type DocumentKind = "hasil" | "roster_bagan";
  let documentKind = $state<DocumentKind>("hasil");
  /** The document on the right. Follows a moment later: a big book takes a while to draw. */
  let shownKind = $state<DocumentKind>("hasil");
  let switching = $state(false);
  let part = $state<BookletPart>("all");
  let shownPart = $state<BookletPart>("all");
  let booklet = $state<ReturnType<typeof ResultsBookletView>>();

  async function show(kind: DocumentKind, which: BookletPart) {
    documentKind = kind;
    part = which;
    switching = true;
    await tick();
    await new Promise((done) => setTimeout(done, 60));
    shownKind = documentKind;
    shownPart = part;
    await tick();
    booklet?.goTo(shownPart === "landscape" ? "page-roster" : "page-cover");
    switching = false;
    store.active = null;
  }

  // Jadwal: which days there are, and which tatami has a bagan on which day
  let baganDays = $state<BaganDaysResult | null>(null);
  let groups = $state<BracketGroup[]>([]);
  let tatamiList = $state<TatamiItem[]>([]);
  let rosterDayId = $state<number | null>(null);
  let rosterTatamiId = $state<number | null>(null);
  let jadwalAsked = 0;
  async function loadJadwal() {
    const mine = ++jadwalAsked;
    const id = eventId;
    try {
      const [days, found, tatamis] = await Promise.all([
        invoke<BaganDaysResult>("get_bagan_days", { eventId: id }),
        invoke<BracketGroup[]>("get_bracket_groups", { eventId: id }),
        invoke<TatamiItem[]>("get_tatamis", { eventId: id }),
      ]);
      if (mine !== jadwalAsked) return;
      baganDays = days;
      groups = found.filter((g) => g.bagan_ids.length > 0);
      tatamiList = tatamis;
      // The chosen day and tatami stay for as long as they have a bagan.
      if (rosterTatamiId === null || !hasBagan(rosterDayId, rosterTatamiId)) pickDay(groups[0]?.day_id ?? days.days[0]?.id ?? null);
    } catch (err) {
      console.error("Jadwal untuk halaman cetak gagal dimuat:", err);
    }
  }
  $effect(() => {
    void eventId;
    baganDays = null;
    groups = [];
    tatamiList = [];
    rosterDayId = null;
    rosterTatamiId = null;
    untrack(loadJadwal);
    let timer: ReturnType<typeof setTimeout> | undefined;
    const stop = subscribeBracketUpdates(() => {
      clearTimeout(timer);
      timer = setTimeout(loadJadwal, 600);
    });
    return () => {
      stop();
      clearTimeout(timer);
    };
  });
  const hasBagan = (day: number | null, tatami: number) => groups.some((g) => g.day_id === day && g.tatami_id === tatami);

  /** Stays on the same tatami when it has a bagan that day too. */
  function pickDay(day: number | null) {
    rosterDayId = day;
    if (rosterTatamiId === null || !hasBagan(day, rosterTatamiId)) {
      rosterTatamiId = groups.find((g) => g.day_id === day)?.tatami_id ?? tatamiList[0]?.id ?? null;
    }
  }
  const shortDay = (label: string) => dayName(label).split(",")[0];

  let settings = $state<CoverSettings>(defaultCoverSettings());
  let loadedFor = $state<number | null>(null);
  let loadedDoc = $state<DocumentKind>("hasil");
  let storageWarning = $state(false);

  // Each document keeps its own cover (same options): load the saved one.
  $effect(() => {
    const id = eventId;
    const doc = shownKind;
    settings = loadCoverSettings(id, doc);
    storageWarning = false;
    loadedFor = id;
    loadedDoc = doc;
  });

  // Remember edits for this event and document.
  $effect(() => {
    const snapshot = $state.snapshot(settings);
    if (loadedFor !== eventId || loadedDoc !== shownKind) return;
    storageWarning = !saveCoverSettings(eventId, snapshot as CoverSettings, shownKind);
  });

  // Kop surat (organiser, venue, contact): shared by every printout of the event, including the
  // bracket pages (first line of the address = venue name). Shown while typing, saved by itself.
  interface Kop { nama: string; gedung: string; alamat: string; kontak: string; logo: string | null }
  const NO_KOP: Kop = { nama: "", gedung: "", alamat: "", kontak: "", logo: null };
  let kop = $state<Kop>({ ...NO_KOP });
  let kopState = $state<"loading" | "ready" | "failed">("loading");
  let kopLogoUrl = $state<string | null>(null);
  /** Why the last change is not saved yet. */
  let kopError = $state("");
  let kopSaved = $state(false);
  const alamatOf = (k: Kop) => [k.gedung.trim(), k.alamat.trim()].filter(Boolean).join("\n");
  let kopShown = $derived(kopState === "ready" ? { nama: kop.nama.trim(), alamat: alamatOf(kop), kontak: kop.kontak.trim(), logoUrl: kopLogoUrl } : null);

  let kopLine2 = $derived([kopShown?.alamat.replace(/\s*\n\s*/g, ", "), kopShown?.kontak].filter(Boolean).join(" • "));

  async function loadKop() {
    const id = eventId;
    kopState = "loading";
    try {
      const found = await invoke<KopSurat | null>("get_kop_surat", { eventId: id });
      if (id !== eventId) return;
      const alamat = (found?.alamat ?? "").trim();
      const gedung = venueFromAlamat(alamat);
      kop = { nama: found?.nama_organisasi ?? "", gedung, alamat: alamat.slice(gedung.length).replace(/^[\s,]+/, ""), kontak: found?.kontak ?? "", logo: found?.logo || null };
      kopState = "ready";
    } catch {
      // Without knowing what is there, nothing may be written over it.
      if (id === eventId) kopState = "failed";
    }
  }
  $effect(() => {
    void eventId;
    untrack(() => {
      kop = { ...NO_KOP };
      kopError = "";
      kopSaved = false;
      void loadKop();
    });
    // Not saved and left on purpose: then it is not tried again.
    return () => {
      if (!untrack(() => kopError)) void flushKop();
    };
  });
  $effect(() => {
    const logo = kop.logo;
    if (!logo) kopLogoUrl = null;
    else void resolveMediaLogos([logo], hostAddress).then((urls) => logo === kop.logo && (kopLogoUrl = urls[logo] ?? null));
  });

  /** The last change that still has to be saved, with the event it belongs to. */
  let kopWaiting: { id: number; kop: Kop } | null = null;
  let kopTimer: ReturnType<typeof setTimeout> | undefined;
  let kopLine: Promise<unknown> = Promise.resolve();
  function kopChanged() {
    if (kopState !== "ready") return;
    kopWaiting = { id: eventId, kop: $state.snapshot(kop) };
    kopSaved = false;
    clearTimeout(kopTimer);
    kopTimer = setTimeout(flushKop, 700);
  }
  /** One after the other, so an older text never lands on top of a newer one. */
  function flushKop(): Promise<boolean> {
    clearTimeout(kopTimer);
    const run = async () => {
      const job = kopWaiting;
      if (!job) return true;
      kopWaiting = null;
      const { nama, kontak, logo } = job.kop;
      try {
        // "" takes the logo away
        await invoke<KopSurat>("save_kop_surat", { eventId: job.id, namaOrganisasi: nama.trim(), alamat: alamatOf(job.kop), kontak: kontak.trim(), logo: logo ?? "" });
        if (job.id === eventId) {
          kopError = "";
          kopSaved = !kopWaiting;
        }
        return true;
      } catch (err) {
        kopWaiting ??= job;
        if (job.id === eventId) kopError = reason(err);
        return false;
      }
    };
    const mine = kopLine.then(run);
    kopLine = mine;
    return mine;
  }

  // ---- the design ----
  const hiddenIn = (id: number, doc: DocumentKind): PageKind[] => {
    const old = loadCoverSettings(id, doc);
    return [...(old.enabled ? [] : ["cover" as const]), ...(old.penutupEnabled ? [] : ["back" as const])];
  };
  /** Both documents of this event; each keeps its own steps back. */
  const storesFor = (id: number) => ({ hasil: new DesignStore(id, "hasil", hiddenIn(id, "hasil")), roster_bagan: new DesignStore(id, "roster_bagan", hiddenIn(id, "roster_bagan")) });
  // Not a $derived: that may be worked out again, and then the steps back are gone
  let stores = $state.raw(untrack(() => storesFor(eventId)));
  $effect.pre(() => {
    const id = eventId;
    untrack(() => {
      if (stores.hasil.eventId !== id) stores = storesFor(id);
    });
  });
  let store = $derived(stores[shownKind]);
  const unsaved = (s: DesignStore) => s.saving === "failed" || s.saving === "conflict";
  $effect(() => {
    const mine = stores;
    return () => Object.values(mine).forEach((s) => (unsaved(s) ? s.abandon() : void s.flush()));
  });
  /** Loaded once, when the document is first shown */
  const asked = new WeakSet<DesignStore>();
  $effect(() => {
    const mine = store;
    if (asked.has(mine)) return;
    asked.add(mine);
    untrack(() => void mine.load());
  });
  onDestroy(
    registerUnsavedGuard({
      label: t("Halaman cetak"),
      isDirty: () => !!kopError || Object.values(stores).some(unsaved),
      save: async () => {
        const kopOk = !kopError || (await flushKop());
        const all = await Promise.all(Object.values(stores).filter(unsaved).map((s) => (s.saving === "conflict" ? s.settle(true).then(() => !unsaved(s)) : s.flush())));
        return kopOk && all.every(Boolean);
      },
    }),
  );
  // Closing the window right after a change
  const onpagehide = () => Object.values(stores).forEach((s) => !unsaved(s) && void s.flush());

  let sample = $derived(booklet?.sampleFields() ?? { text: {}, image: {} });
  let logoColors = $state.raw<string[]>([]);
  $effect(() => {
    const url = kopLogoUrl;
    if (!url) logoColors = [];
    else void colorsOf(url).then((c) => url === kopLogoUrl && (logoColors = c));
  });

  // Panels
  type Panel = "isi" | "templat" | "teks" | "gambar" | "bentuk" | "halaman" | "lapisan" | "tabel";
  let panel = $state<Panel | null>("isi");
  const RAIL: { id: Panel; label: string; icon: IconName }[] = $derived([
    { id: "isi", label: t("Isi"), icon: "settings" },
    { id: "templat", label: t("Templat"), icon: "template" },
    { id: "teks", label: t("Teks"), icon: "text" },
    { id: "gambar", label: t("Gambar"), icon: "image" },
    { id: "bentuk", label: t("Bentuk"), icon: "shapes" },
    { id: "halaman", label: t("Halaman", { ctx: "panel" }), icon: "pages" },
    { id: "lapisan", label: t("Lapisan"), icon: "layers" },
  ]);
  // The look of a table belongs to that table
  $effect(() => {
    if (panel === "tabel" && !store.here.some((e) => e.type === "data")) panel = "isi";
  });

  // Pictures
  let taking = $state(false);
  let replaceInput = $state<HTMLInputElement>();
  let replacing: string | null = null;
  let logoFor = $state<"kop" | "sheet" | null>(null);
  async function addPictures(files: File[], at?: { x: number; y: number }) {
    if (!files.length) return onShowToast?.(t("Itu bukan gambar. Pakai file PNG atau JPG."));
    taking = true;
    const mine = store;
    try {
      for (const [i, file] of files.slice(0, 12).entries()) {
        const { url, ratio } = await readPicture(file);
        const path = await mine.storePicture(url);
        const h = Math.min(70, 100 / ratio);
        put(mine, [image(path, { w: h * ratio, h })], at && { x: at.x + i * 6, y: at.y + i * 6 });
      }
    } catch (err) {
      onShowToast?.(err instanceof Error ? err.message : reason(err));
    } finally {
      taking = false;
    }
  }
  async function replacePicture(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const file = input.files?.[0], id = replacing;
    input.value = "";
    if (!file || !id) return;
    try {
      const { url } = await readPicture(file);
      const path = await store.storePicture(url);
      store.update((x) => (x.type === "image" ? { ...x, src: path, crop: undefined, flip: undefined, fit: x.crop || x.fit === "cover" ? "cover" : "contain", name: x.locked ? x.name : undefined } : x), "", [id]);
    } catch (err) {
      onShowToast?.(err instanceof Error ? err.message : reason(err));
    }
  }
  function askPicture(id: string) {
    replacing = id;
    replaceInput?.click();
  }
  async function addLogo(path: string) {
    const url = (await resolveMediaLogos([path], hostAddress))[path];
    if (!url) return onShowToast?.(t("Logo ini belum bisa dibuka."));
    const ratio = await ratioOf(url), h = Math.min(45, 80 / ratio);
    store.pictures = { ...store.pictures, [path]: url };
    put(store, [image(path, { w: h * ratio, h })]);
  }

  const showPage = (id: string) => {
    if (store.page(id)?.hidden) return;
    if (!booklet?.showPage(id)) onShowToast?.(t("Halaman ini belum ada isinya di pilihan sekarang."));
  };
  let pageChanged = $derived(!!store.activePage && store.activePage.kind !== "custom" && (!!store.activePage.elements || !!store.activePage.fill));
  let pristine = $derived(store.design.pages.every((p) => !p.elements && !p.fill && !p.hidden && p.kind !== "custom") && !looksChanged(settings));
  /** Texts and pictures of the covers from before there was an editor */
  function looksChanged(s: CoverSettings) {
    const { lampiranDays: _a, ttdEnabled: _b, ttdJabatan: _c, ttdNama: _d, ttdTempatTanggal: _e, ttdImage: _f, ...look } = { ...defaultCoverSettings(), ...s };
    const plain = defaultCoverSettings() as unknown as Record<string, unknown>;
    return Object.entries(look).some(([k, v]) => v !== plain[k]);
  }
  function resetPage() {
    const id = store.active?.page;
    if (!id) return;
    store.deselect();
    store.setPage(id, { elements: null, fill: undefined });
  }

  function setKopLogo(logo: string | null) {
    kop.logo = logo;
    kopChanged();
    void flushKop();
  }

  // Settings: one part open at a time, with its page beside it
  type Section = "ttd" | "hari" | "kop";
  let section = $state<Section | null>(null);
  const PAGE: Partial<Record<Section, string>> = { ttd: "page-klasemen" };

  function toggleSection(which: Section) {
    section = section === which ? null : which;
    // Kop surat: the head of the roster, or the cover when there is no roster in this document.
    if (section === "kop") void (booklet?.goTo("page-roster") || booklet?.goTo("page-cover"));
    const page = section && PAGE[section];
    if (page) booklet?.goTo(page);
  }

  async function signature(on: boolean) {
    settings.ttdEnabled = on;
    // Nothing is printed yet without a name.
    section = on ? "ttd" : section === "ttd" ? null : section;
    if (!on) return;
    await tick();
    booklet?.goTo("page-klasemen");
  }

  // Days of the results and the brackets
  let dayOptions = $derived([
    ...(baganDays?.days ?? []).map((d) => ({ value: String(d.id), label: dayName(d.label) })),
    { value: "none", label: t("Belum terjadwal") },
  ]);
  const isDayChecked = (value: string) => !settings.lampiranDays || settings.lampiranDays.includes(value);

  function toggleDay(value: string) {
    const all = dayOptions.map((d) => d.value);
    const current = settings.lampiranDays ?? all;
    const next = current.includes(value) ? current.filter((v) => v !== value) : [...current, value];
    settings.lampiranDays = all.every((v) => next.includes(v)) ? null : next;
  }

  let daysNow = $derived.by(() => {
    const days = settings.lampiranDays;
    if (!days) return t("Semua hari");
    const chosen = dayOptions.filter((d) => days.includes(d.value));
    return chosen.length === 0 ? t("Pilih hari dulu") : chosen.map((d) => d.label.split(",")[0]).join(", ");
  });

  /** Reads an image file and scales it down so it stays small enough to remember. */
  function readImage(file: File, maxWidth: number, type: "image/jpeg" | "image/png"): Promise<string> {
    return new Promise((resolve, reject) => {
      const reader = new FileReader();
      reader.onerror = () => reject(reader.error);
      reader.onload = () => {
        const img = new Image();
        img.onerror = () => reject(new Error(t("Gambar belum bisa dibaca.")));
        img.onload = () => {
          const scale = Math.min(1, maxWidth / img.naturalWidth);
          const canvas = document.createElement("canvas");
          canvas.width = Math.round(img.naturalWidth * scale);
          canvas.height = Math.round(img.naturalHeight * scale);
          const ctx = canvas.getContext("2d");
          if (!ctx) return resolve(String(reader.result));
          ctx.drawImage(img, 0, 0, canvas.width, canvas.height);
          resolve(canvas.toDataURL(type, 0.9));
        };
        img.src = String(reader.result);
      };
      reader.readAsDataURL(file);
    });
  }

  /** File field: hands over the picture, or says why it could not be read. */
  function picture(maxWidth: number, type: "image/jpeg" | "image/png", use: (url: string) => void) {
    return async (e: Event) => {
      const input = e.currentTarget as HTMLInputElement;
      const file = input.files?.[0];
      if (!file) return;
      try {
        use(await readImage(file, maxWidth, type));
      } catch {
        onShowToast?.(t("Gambar ini belum bisa dibuka. Coba gambar lain."));
      } finally {
        input.value = "";
      }
    };
  }

  let resetOpen = $state(false);
  /** Everything as it comes from the app; what is printed (days, signature) stays. */
  function resetAll() {
    const { lampiranDays, ttdEnabled, ttdJabatan, ttdNama, ttdTempatTanggal, ttdImage } = $state.snapshot(settings) as CoverSettings;
    clearCoverSettings(eventId, shownKind);
    settings = { ...defaultCoverSettings(), lampiranDays, ttdEnabled, ttdJabatan, ttdNama, ttdTempatTanggal, ttdImage };
    store.forgetHidden();
    store.active = null;
    store.deselect();
    store.apply(() => store.plain());
    resetOpen = false;
    onShowToast?.(t("Desain kembali seperti awal"));
  }
</script>

{#snippet upload(label: string, onchange: (e: Event) => void, accept = "image/*")}
  <label class="{SECONDARY} flex-1 justify-center focus-within:ring-2 focus-within:ring-white/50">
    {label}
    <input type="file" {accept} {onchange} class="sr-only" />
  </label>
{/snippet}

{#snippet remove(what: string, run: () => void)}
  <button type="button" onclick={run} aria-label={t("Hapus {what}", { what })} title={t("Hapus", { ctx: "buang" })} class="w-10 h-10 shrink-0 rounded-xl text-rose-300 hover:bg-rose-500/15 flex items-center justify-center transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-rose-300">
    <svg class="w-[18px] h-[18px]" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M5 7h14M10 11v6m4-6v6M6 7l1 12a2 2 0 002 2h6a2 2 0 002-2l1-12M9 7V4h6v3" /></svg>
  </button>
{/snippet}

<!-- Empty = what the event says, shown in the field -->
{#snippet text(label: string, value: string | null, standard: string, set: (v: string | null) => void, rows = 1)}
  <label class="block">
    <span class={LABEL}>{label}</span>
    <span class="relative block">
      {#if rows > 1}
        <textarea {rows} value={value ?? ""} oninput={(e) => set(e.currentTarget.value || null)} placeholder={standard} class="{FIELD} !h-auto py-2.5 resize-none leading-snug"></textarea>
      {:else}
        <input type="text" value={value ?? ""} oninput={(e) => set(e.currentTarget.value || null)} placeholder={standard} class="{FIELD} {value !== null ? 'pr-11' : ''}" />
      {/if}
      {#if value !== null}
        <button in:pop out:popOut type="button" onclick={() => set(null)} aria-label={t("Kosongkan {what}", { what: label.toLowerCase() })} class="absolute right-1.5 top-1.5 w-8 h-8 rounded-lg text-zinc-400 hover:text-white hover:bg-white/[0.08] flex items-center justify-center transition-colors cursor-pointer">
          <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M6 18L18 6M6 6l12 12" /></svg>
        </button>
      {/if}
    </span>
  </label>
{/snippet}

{#snippet tools()}
  <button type="button" class="bar-btn" disabled={!store.canUndo} onclick={() => store.undo()} aria-label={t("Urungkan")} title={t("Urungkan (Ctrl Z)")}><Icon name="undo" /></button>
  <button type="button" class="bar-btn" disabled={!store.canRedo} onclick={() => store.redo()} aria-label={t("Ulangi", { ctx: "urungkan" })} title={t("Ulangi (Ctrl Y)")}><Icon name="redo" /></button>
  <span class="w-[104px] text-[13px] font-semibold whitespace-nowrap" role="status">
    {#if store.saving === "saved"}<span in:pop class="text-emerald-300 flex items-center gap-1.5"><Icon name="check" size={16} />{t("Tersimpan")}</span>
    {:else if store.saving === "waiting" || store.saving === "saving"}<span class="text-zinc-300">{t("Menyimpan…")}</span>
    {:else if unsaved(store)}<span class="text-amber-300">{t("Belum tersimpan")}</span>{/if}
  </span>
{/snippet}

{#snippet notice(title: string, text: string, actions: { label: string; run: () => void }[])}
  <div class="no-print shrink-0 px-4 py-2 bg-amber-500/10 border-b border-amber-500/40 flex items-center gap-2 text-sm text-amber-100" role="alert">
    <span class="flex-1 min-w-0 break-words"><strong>{title}</strong> {text}</span>
    {#each actions as a (a.label)}<button type="button" onclick={a.run} class="h-9 px-3 rounded-lg bg-white text-black font-bold cursor-pointer shrink-0">{a.label}</button>{/each}
  </div>
{/snippet}

{#snippet contextBar()}
  {#if store.loading === "failed"}
    {@render notice(t("Desain belum bisa dibuka."), store.error, [{ label: t("Coba lagi"), run: () => void store.load() }])}
  {:else if store.saving === "conflict"}
    {@render notice(t("Desain ini baru diubah di laptop lain."), "", [{ label: t("Pakai yang di sana"), run: () => void store.settle(false) }, { label: t("Pakai punyaku"), run: () => void store.settle(true) }])}
  {:else if store.saving === "failed"}
    {@render notice(t("Desain belum tersimpan."), store.error, [{ label: t("Coba lagi"), run: () => void store.flush() }])}
  {:else if store.broken}
    {@render notice(t("File desainnya rusak."), t("Sekarang memakai tampilan awal."), [])}
  {/if}
  <ContextBar {store} logo={logoColors} sheets={store.active ? (booklet?.sheetsOf(store.active.page) ?? 1) : 1} changed={pageChanged} onreplace={askPicture} onblock={() => (panel = "tabel")} onresetPage={resetPage} />
{/snippet}

{#snippet overlay(o: { canvas: HTMLElement; scale: number; fields: typeof sample })}
  <DesignStage {store} canvas={o.canvas} scale={o.scale} fields={o.fields} onblock={() => (panel = "tabel")} onfiles={addPictures} onpasteText={(text) => store.openInView() && put(store, [words(text.slice(0, 2000), { w: 120, h: 8, color: inkFor(store) })])} />
{/snippet}

<svelte:window {onpagehide} />
<input bind:this={replaceInput} type="file" accept="image/*" class="sr-only" tabindex="-1" aria-label={t("Ganti gambar")} onchange={replacePicture} />

<div class="h-full flex overflow-hidden bg-[#14161b] text-zinc-200 font-sans select-none">
  <nav class="no-print w-[68px] shrink-0 border-r border-white/[0.08] flex flex-col items-center gap-1 py-2" aria-label={t("Alat desain")}>
    {#each RAIL as r (r.id)}
      {@const on = panel === r.id || (r.id === "isi" && panel === "tabel")}
      <button type="button" aria-pressed={on} onclick={() => (panel = panel === r.id ? null : r.id)} class="rail {on ? 'bg-white/[0.12] text-white' : 'text-zinc-300 hover:bg-white/[0.07] hover:text-white'}"><Icon name={r.icon} size={22} />{r.label}</button>
    {/each}
  </nav>
  {#if panel}
  <aside class="no-print w-[272px] shrink-0 border-r border-white/[0.08] flex flex-col min-h-0" aria-label={RAIL.find((r) => r.id === panel)?.label ?? t("Atur isi")}>
    {#if panel === "isi"}
    <div class="px-4 py-3.5 border-b border-white/[0.08] shrink-0 space-y-3">
      <Segmented
        label={t("Dokumen")}
        value={documentKind}
        onpick={(v) => v !== documentKind && show(v, part)}
        options={[
          { value: "hasil" as const, label: t("Buku hasil") },
          { value: "roster_bagan" as const, label: t("Roster bagan") },
        ]}
      />
      {#if documentKind === "hasil"}
        <div in:pop>
          <Segmented
            label={t("Yang dicetak")}
            value={part}
            onpick={(v) => v !== part && show(documentKind, v)}
            options={[
              { value: "all" as const, label: t("Semua") },
              { value: "portrait" as const, label: t("Juara") },
              { value: "landscape" as const, label: t("Bagan") },
            ]}
          />
        </div>
      {:else if groups.length > 0}
        <div in:pop class="space-y-3">
          <div class="flex items-start gap-3">
            <span class="w-14 pt-3 text-sm font-semibold text-zinc-300 shrink-0">{t("Hari")}</span>
            <Segmented label={t("Hari")} value={rosterDayId} onpick={pickDay} options={(baganDays?.days ?? []).map((d) => ({ value: d.id, label: shortDay(d.label).replace(/^(Hari|Day) (?=\d)/, ""), off: groups.some((g) => g.day_id === d.id) ? undefined : t("Belum ada bagan di hari ini") }))} />
          </div>
          <div class="flex items-start gap-3">
            <span class="w-14 pt-3 text-sm font-semibold text-zinc-300 shrink-0">{t("Tatami")}</span>
            <Segmented label={t("Tatami")} value={rosterTatamiId} onpick={(v) => (rosterTatamiId = v)} options={tatamiList.map((it) => ({ value: it.id, label: String(it.tatami_number), off: hasBagan(rosterDayId, it.id) ? undefined : t("Kosong di hari ini") }))} />
          </div>
        </div>
      {/if}
    </div>

    <div class="flex-1 overflow-y-auto scrollbar-thin">
      {#if documentKind === "hasil" && (baganDays?.days.length ?? 0) > 0}
        <PrintSection title={t("Hari")} now={daysNow} warn={settings.lampiranDays?.length === 0} open={section === "hari"} ontoggle={() => toggleSection("hari")}>
          <div class="-mx-2">
            {#each [{ value: "", label: t("Semua hari") }, ...dayOptions] as day (day.value)}
              {@const on = day.value ? isDayChecked(day.value) : !settings.lampiranDays}
              <button
                type="button"
                role="checkbox"
                aria-checked={on}
                onclick={() => (day.value ? toggleDay(day.value) : (settings.lampiranDays = settings.lampiranDays ? null : []))}
                class="w-full min-h-10 px-2 rounded-lg flex items-center gap-3 text-left text-sm cursor-pointer transition-colors hover:bg-white/[0.05] focus-visible:outline-none focus-visible:bg-white/[0.08] {day.value ? 'text-zinc-200' : 'font-bold text-white'}"
              >
                <Tick {on} />{day.label}
              </button>
            {/each}
          </div>
        </PrintSection>
      {/if}

      {#if documentKind === "hasil" && part !== "landscape"}
        <PrintSection
          title={t("Tanda tangan")}
          now={signatureOf(settings) ? settings.ttdNama?.trim() || t("Gambar tanda tangan") : t("Isi nama dulu")}
          warn={!signatureOf(settings)}
          on={settings.ttdEnabled}
          onswitch={signature}
          open={section === "ttd"}
          ontoggle={() => toggleSection("ttd")}
        >
          {@render text(t("Nama"), settings.ttdNama, t("Nama lengkap dan gelar"), (v) => (settings.ttdNama = v))}
          {@render text(t("Jabatan"), settings.ttdJabatan, "Technical Delegate", (v) => (settings.ttdJabatan = v))}
          {@render text(t("Tempat dan tanggal"), settings.ttdTempatTanggal, t("Tana Paser, 21 November 2026"), (v) => (settings.ttdTempatTanggal = v))}
          <div>
            <span class={LABEL}>{t("Gambar tanda tangan")}</span>
            {#if settings.ttdImage}
              <div class="mb-2 h-16 rounded-xl bg-white flex items-center justify-center overflow-hidden"><img src={settings.ttdImage} alt={t("Tanda tangan")} class="max-h-14 max-w-full object-contain" /></div>
            {/if}
            <div class="flex items-center gap-2">
              {@render upload(settings.ttdImage ? t("Ganti gambar") : t("Pilih gambar"), picture(900, "image/png", (url) => (settings.ttdImage = url)), "image/png,image/jpeg,image/webp")}
              {#if settings.ttdImage}{@render remove(t("tanda tangan"), () => (settings.ttdImage = null))}{/if}
            </div>
          </div>
        </PrintSection>
      {/if}

      <PrintSection title={t("Kop surat")} now={kopError || kopState === "failed" ? (kopError ? t("Belum tersimpan") : t("Belum bisa dibuka")) : kop.nama || kop.gedung || t("Belum diisi")} warn={!!kopError || kopState === "failed"} open={section === "kop"} ontoggle={() => toggleSection("kop")}>
        {#if kopState === "failed"}
          <button type="button" onclick={loadKop} class="{SECONDARY} w-full justify-center">{t("Coba buka lagi")}</button>
        {:else}
          <!-- As on the roster. Always here: without a Jadwal the document has no roster to show it on. -->
          <div class="sticky top-0 z-10 -mx-5 px-5 pt-1 pb-3 bg-[#14161b]">
            <span class={LABEL}>{t("Dicetak di atas roster")}</span>
            <div class="min-h-16 px-3 py-2.5 rounded-xl bg-white text-slate-900 flex items-center gap-2.5" aria-live="off">
              {#if kopLogoUrl}
                <img src={kopLogoUrl} alt="" class="w-9 h-10 object-contain shrink-0" />
              {:else}
                <img src={FORKI_LOGO_DATA_URL} alt="" class="w-9 h-10 object-contain shrink-0" />
              {/if}
              <div class="min-w-0 break-words leading-tight">
                <div class="text-[13px] font-extrabold uppercase line-clamp-2">{eventName}</div>
                {#if kop.nama.trim() && kop.nama.trim() !== eventName}<div class="mt-0.5 text-[11px] font-bold line-clamp-2">{kop.nama}</div>{/if}
                {#if kopLine2}<div class="mt-0.5 text-[11px] font-semibold text-slate-700 line-clamp-3">{kopLine2}</div>{/if}
              </div>
            </div>
          </div>
          <fieldset disabled={kopState !== "ready"} oninput={kopChanged} onchange={() => void flushKop()} class="space-y-3.5 min-w-0">
            <label class="block"><span class={LABEL}>{t("Penyelenggara")}</span><input type="text" bind:value={kop.nama} maxlength="200" placeholder={t("Contoh: Panitia Kejurda Karate 2026")} class={FIELD} /></label>
            <label class="block"><span class={LABEL}>{t("Nama gedung")}</span><input type="text" bind:value={kop.gedung} maxlength="120" placeholder={t("Contoh: GOR Segiri")} class={FIELD} /></label>
            <label class="block"><span class={LABEL}>{t("Alamat")}</span><textarea rows="2" bind:value={kop.alamat} maxlength="170" placeholder={t("Contoh: Jl. Kesuma Bangsa, Samarinda")} class="{FIELD} !h-auto py-2.5 resize-none leading-snug"></textarea></label>
            <label class="block"><span class={LABEL}>{t("Kontak")}</span><input type="text" bind:value={kop.kontak} maxlength="200" placeholder={t("Contoh: 0812 3456 7890")} class={FIELD} /></label>
          </fieldset>
          <div>
            <span class={LABEL}>{t("Logo event")}</span>
            <div class="flex items-center gap-2">
              {#if kopLogoUrl}<img src={kopLogoUrl} alt={t("Logo event")} class="w-10 h-10 object-contain rounded-lg bg-white p-1 shrink-0" />{/if}
              {@render upload(kop.logo ? t("Ganti") : t("Pilih gambar"), picture(900, "image/png", setKopLogo))}
              <button type="button" onclick={() => (logoFor = "kop")} class={SECONDARY}>{t("Perguruan")}</button>
              {#if kop.logo}{@render remove(t("logo event"), () => setKopLogo(null))}{/if}
            </div>
          </div>
          <p class="h-5 text-[13px] font-semibold text-emerald-300" role="status">{#if kopSaved}<span in:pop out:popOut class="inline-flex items-center gap-1.5"><svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M5 13l4 4L19 7" /></svg>{t("Tersimpan")}</span>{/if}</p>
        {/if}
      </PrintSection>

      {#if storageWarning}<p class="mx-5 mt-4 text-[13px] text-amber-300" role="status">{t("Gambarnya terlalu besar untuk diingat. Setelah aplikasi ditutup, pilih lagi.")}</p>{/if}
    </div>

    {:else}
      {#key panel}
        <div in:pop class="flex-1 min-h-0 overflow-y-auto scrollbar-thin px-4 py-4 text-zinc-100">
          {#if store.loading !== "ready"}
            <div class="bones space-y-3" aria-hidden="true">{#each [1, 2, 3, 4] as n (n)}<div class="bone h-14 w-full"></div>{/each}</div>
          {:else if panel === "templat"}<TemplatePanel {store} fields={sample} logo={logoColors} ontoast={onShowToast} onreset={() => (pristine ? undefined : (resetOpen = true))} onused={() => booklet?.goTo("page-cover")} />
          {:else if panel === "teks"}<TextPanel {store} fields={sample} logo={logoColors} />
          {:else if panel === "gambar"}<ImagePanel {store} fields={sample} busy={taking} onfiles={addPictures} onperguruan={() => (logoFor = "sheet")} onkop={() => ((panel = "isi"), (section = "kop"))} />
          {:else if panel === "bentuk"}<ShapePanel {store} logo={logoColors} />
          {:else if panel === "halaman"}<PagesPanel {store} sheetsOf={(id) => booklet?.sheetsOf(id) ?? 0} onshow={showPage} />
          {:else if panel === "lapisan"}<LayersPanel {store} fields={sample} />
          {:else if panel === "tabel"}<BlockPanel {store} logo={logoColors} onback={() => (panel = "isi")} />
          {/if}
        </div>
      {/key}
    {/if}

    {#if kopError}
      <div in:pop out:popOut role="alert" class="shrink-0 px-5 py-3 border-t border-white/[0.1] bg-[#1b1e25] flex items-center gap-2">
        <span class="flex-1 min-w-0 text-sm text-amber-200 break-words"><strong class="block text-amber-300">{t("Kop surat belum tersimpan")}</strong>{kopError}</span>
        <button type="button" onclick={flushKop} class="h-10 px-4 rounded-xl bg-white text-black text-sm font-bold hover:bg-zinc-200 transition-colors cursor-pointer shrink-0">{t("Coba lagi")}</button>
      </div>
    {/if}
  </aside>
  {/if}

  <div class="relative flex-1 min-w-0 min-h-0">
    <ResultsBookletView
      bind:this={booklet}
      {eventId}
      {eventName}
      {hostAddress}
      coverSettings={settings}
      mode={shownKind}
      part={shownPart}
      rosterSelection={shownKind === "roster_bagan" && rosterDayId && rosterTatamiId ? { dayId: rosterDayId, tatamiId: rosterTatamiId } : null}
      kop={kopShown}
      markKop={section === "kop"}
      {onShowToast}
      {onOpenSchedule}
      design={store}
      {contextBar}
      {tools}
      {overlay}
    />
    {#if switching}
      <div out:bonesOut class="no-print bones absolute inset-0 top-[61px] z-10 bg-[#0b0d13] flex flex-col items-center gap-8 p-6" aria-hidden="true">
        <div class="bone w-full max-w-[1120px] aspect-[16/9] shrink-0"></div>
        <div class="bone w-[70%] max-w-[794px] aspect-[210/297] shrink-0"></div>
      </div>
    {/if}
  </div>
</div>

{#if logoFor}
  <PerguruanLogoPickerModal
    selectedPath={logoFor === "kop" ? kop.logo : null}
    onSelect={(item) => {
      if (logoFor === "kop") setKopLogo(item.path);
      else if (item.path) void addLogo(item.path);
      logoFor = null;
    }}
    onClose={() => (logoFor = null)}
  />
{/if}

{#if resetOpen}
  <Dialog title={t("Kembalikan semua?")} submit={t("Kembalikan")} danger onclose={() => (resetOpen = false)} onsubmit={resetAll}>
    <p class="text-sm text-zinc-200 leading-relaxed">{t("Semua halaman {doc} kembali seperti awal. Kop surat, tanda tangan, dan pilihan hari tidak berubah.", { doc: shownKind === "hasil" ? t("Buku hasil") : t("Roster bagan") })}</p>
  </Dialog>
{/if}

<style>
  .rail {
    width: 58px;
    height: 56px;
    border-radius: 12px;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 4px;
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
    transition: background-color 120ms, color 120ms;
  }
  .rail:focus-visible {
    outline: 2px solid rgb(255 255 255 / 0.7);
    outline-offset: -2px;
  }
</style>
