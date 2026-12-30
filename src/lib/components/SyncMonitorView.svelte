<script lang="ts">
  import { locale, t } from "$lib/i18n.svelte";
  import { hostWords } from "$lib/host_words";
  import { onDestroy, onMount, untrack } from "svelte";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { invoke, isClientMode } from "$lib/api_client";
  import { eventData, reason } from "$lib/eventData.svelte";
  import { errorText, openLicensePanel } from "$lib/license.svelte";
  import { arrive, bonesOut, dealChildren, pop } from "$lib/motion";
  import { missedLabel, reasonText, rowDetail, rowState, rowTitle, stamp, syncStatus, type RowState, type SyncAction, type SyncStatus } from "$lib/sync_words";
  import type { BaganItem, EventItem, EventMapping, HostedEventOption, PingResult, PullResult, SyncConfig, SyncQueueEntry, SyncQueueStats, UnsentChanges } from "$lib/types";
  import Dialog, { FIELD, LABEL } from "./Dialog.svelte";
  import FuzzySelect, { type SelectOption } from "./FuzzySelect.svelte";
  import { PRIMARY, SECONDARY } from "./ListPage.svelte";
  import PageNote from "./PageNote.svelte";
  import Segmented from "./Segmented.svelte";
  import Switch from "./Switch.svelte";
  import Tick from "./Tick.svelte";

  interface Props {
    eventId: number;
    activeEvent: EventItem | null;
    onShowToast?: (msg: string) => void;
  }

  let { eventId, activeEvent, onShowToast }: Props = $props();

  /** The oldest row of an event the web has not taken (each event waits for its own). */
  interface QueueHead {
    event_id: number | null;
    event_name: string;
    item_id: number;
    last_error: string | null;
    waiting: number;
    paused_until: number | null;
  }
  interface Data {
    config: SyncConfig;
    mapping: EventMapping;
    stats: SyncQueueStats;
    /** Not on the web yet, in the order they go. */
    unsent: SyncQueueEntry[];
    /** On the web, newest first. */
    sent: SyncQueueEntry[];
    bagans: BaganItem[];
    auth: { mode: string; message: string | null; blocked_reason: string | null };
    auto: boolean;
    heads: QueueHead[];
    /** Finished while sending was off; kept by the backend. */
    missed: UnsentChanges;
  }

  const WEB = "ambrilindo.com";
  const client = isClientMode();
  const toast = (message: string) => onShowToast?.(message);
  const number = { format: (n: number) => n.toLocaleString(locale()) };

  const nothing: Data = {
    config: { mode: "production", url: "", label: "" },
    mapping: { hosted_event_id: null, hosted_event_name: null, target_mode: "production", is_mismatch: false },
    stats: { total_count: 0, failed_count: 0, pending_count: 0, synced_count: 0 },
    unsent: [],
    sent: [],
    bagans: [],
    auth: { mode: "license", message: null, blocked_reason: null },
    auto: true,
    heads: [],
    missed: { results: 0, categories: 0 },
  };

  async function read(id: number): Promise<Data> {
    if (client) return nothing;
    const config = await invoke<SyncConfig>("get_sync_config");
    const items = (statusFilter: string) => invoke<SyncQueueEntry[]>("get_sync_queue_items", { eventId: id, statusFilter, limit: 200 });
    const [mapping, stats, failed, pending, sent, bagans, auth, auto, heads, missed] = await Promise.all([
      invoke<EventMapping>("get_event_mapping", { localEventId: id, localEventName: activeEvent?.nama_event || null, targetMode: config.mode }),
      invoke<SyncQueueStats>("get_sync_queue_stats", { eventId: id }),
      items("failed"),
      items("pending"),
      items("synced"),
      invoke<BaganItem[]>("get_bagans", { eventId: id }),
      invoke<Data["auth"]>("get_sync_auth_status"),
      invoke<boolean>("get_sync_auto_send"),
      invoke<QueueHead[]>("get_sync_queue_heads"),
      invoke<UnsentChanges>("get_unsent_changes", { eventId: id }),
    ]);
    return { config, mapping, stats, unsent: [...failed, ...pending].sort((a, b) => a.id - b.id), sent, bagans, auth, auto, heads, missed };
  }

  const data = eventData<Data>(() => eventId, nothing, read, toast);
  const d = $derived(data.value);

  const linked = $derived(!!d.mapping.hosted_event_id);
  const live = $derived(!!activeEvent?.is_live_sync_enabled);
  const realWeb = $derived(d.config.mode === "production");
  /** Rows that still go to the web; what an old version gave up on is not among them. */
  const inQueue = $derived(d.unsent.filter((x) => x.status !== "abandoned"));
  const waiting = $derived(d.stats.pending_count + d.stats.failed_count - (d.unsent.length - inQueue.length));
  // while a row is tried again it is "processing" but keeps its error: still the one that holds the rest
  const held = $derived(inQueue[0]?.last_error ?? null);
  const status = $derived(
    syncStatus({ auth: d.auth.mode, blocked: d.auth.blocked_reason, linked, live, auto: d.auto, waiting, held, missed: d.missed, sent: d.stats.synced_count > 0 }),
  );
  const others = $derived(d.heads.filter((h) => h.event_id !== eventId));

  // The backend tells of every change of the queue, so nothing here asks again and again.
  let unlisten: UnlistenFn | null = null;
  let gone = false;
  let later: ReturnType<typeof setTimeout> | null = null;
  /** When the held row is tried again (epoch seconds). */
  let retryAt = $state(0);
  let now = $state(Math.floor(Date.now() / 1000));

  onMount(async () => {
    if (client) return;
    const stop = await listen<{ retry_at?: number } | null>("sync_queue_changed", (e) => {
      if (typeof e.payload?.retry_at === "number") retryAt = e.payload.retry_at;
      later ??= setTimeout(() => {
        later = null;
        void data.reload();
      }, 500);
    });
    if (gone) stop();
    else unlisten = stop;
  });
  onDestroy(() => {
    gone = true;
    unlisten?.();
    if (later) clearTimeout(later);
  });

  const nextTry = $derived.by(() => {
    if (!held || !d.auto || !live || d.auth.blocked_reason) return 0;
    const paused = d.heads.find((h) => h.event_id === eventId)?.paused_until ?? 0;
    return Math.max(0, (paused > now ? paused : retryAt) - now);
  });
  $effect(() => {
    if (!held || !d.auto) return;
    now = Math.floor(Date.now() / 1000);
    const clock = setInterval(() => (now = Math.floor(Date.now() / 1000)), 1000);
    return () => clearInterval(clock);
  });

  // ---- What runs now, and the open dialog -------------------------------------------------
  type Work = "send" | "live" | "auto" | "roster" | "target" | "ping" | "link" | "pull" | "bagan" | "results" | "skip" | "clear" | "other";
  let busy = $state<Work | null>(null);
  let open = $state<"link" | "pull" | "bagan" | "results" | "missed" | "tech" | "row" | "skip" | null>(null);
  let dialogError = $state("");
  let row = $state.raw<SyncQueueEntry | null>(null);

  function show(which: NonNullable<typeof open>) {
    dialogError = "";
    open = which;
  }
  function close() {
    open = null;
  }
  $effect(() => {
    void eventId;
    untrack(close);
  });

  /** One thing at a time. A failure stays in the open dialog; without one it is a message. */
  async function work(what: Work, run: () => Promise<void>): Promise<boolean> {
    if (busy) return false;
    busy = what;
    dialogError = "";
    try {
      await run();
      return true;
    } catch (err) {
      if (open) dialogError = errorText(err);
      else toast(errorText(err));
      return false;
    } finally {
      busy = null;
    }
  }

  function act(action: SyncAction) {
    if (action === "license") openLicensePanel();
    else if (action === "link") void openLink();
    else if (action === "bagan") openBagan();
    else if (action === "live") void flipLive();
    else if (action === "auto") void flipAuto();
    else if (action === "missed") show("missed");
    else void sendNow();
  }

  const sendNow = () =>
    work("send", async () => {
      const [sent, failed] = await invoke<[number, number]>("send_sync_queue_now");
      toast(failed > 0 ? t("{n} data terkirim, sisanya masih menunggu", { n: number.format(sent) }) : t("{n} data terkirim", { n: number.format(sent) }));
      await data.reload();
    });

  async function flipLive() {
    const event = activeEvent;
    if (!event) return;
    const enabled = !event.is_live_sync_enabled;
    const ok = await work("live", async () => {
      await invoke("toggle_live_sync", { localEventId: event.id, enabled });
      event.is_live_sync_enabled = enabled;
      await data.reload();
    });
    // "Nanti saja" keeps the reminder at the top of the page
    if (ok && enabled && event.id === eventId && linked && missedLabel(d.missed)) show("missed");
  }

  const flipAuto = () =>
    work("auto", async () => {
      await invoke<boolean>("set_sync_auto_send", { enabled: !d.auto });
      await data.reload();
    });

  const stopOther = (head: QueueHead) =>
    work("other", async () => {
      await invoke("toggle_live_sync", { localEventId: head.event_id, enabled: false });
      toast(t("Pengiriman {event} dimatikan", { event: head.event_name || t("event itu") }));
      await data.reload();
    });

  // ---- Event on the web -------------------------------------------------------------------
  let hosted = $state.raw<HostedEventOption[]>([]);
  let hostedState = $state<"loading" | "ready" | "failed">("loading");
  let hostedId = $state<number | null>(null);
  const hostedOptions = $derived<SelectOption[]>(
    // place and date tell events with similar names apart
    hosted.map((e) => ({ value: e.id, label: e.nama_event, subLabel: [e.tempat, e.tanggal_mulai].filter(Boolean).join(" • ") || null })),
  );

  async function openLink() {
    show("link");
    hostedState = "loading";
    hostedId = d.mapping.hosted_event_id;
    try {
      hosted = await invoke<HostedEventOption[]>("get_hosted_events", { url: d.config.url });
      if (!hosted.some((e) => e.id === hostedId)) {
        // only a real match is filled in: a wrong event would get this event's results
        const name = (activeEvent?.nama_event ?? "").trim().toLowerCase();
        hostedId = (name && hosted.find((e) => e.nama_event.trim().toLowerCase() === name)?.id) || null;
      }
      hostedState = "ready";
    } catch (err) {
      hosted = [];
      hostedState = "failed";
      dialogError = reason(err);
    }
  }

  async function link() {
    const chosen = hosted.find((e) => e.id === hostedId);
    if (!chosen) return;
    const ok = await work("link", async () => {
      await invoke("set_event_mapping", { localEventId: eventId, hostedEventId: chosen.id, hostedEventName: chosen.nama_event, targetMode: d.config.mode });
      await data.reload();
    });
    if (ok) close();
  }

  // ---- All at once ------------------------------------------------------------------------
  /** These need the event on the web. */
  function needsLink(then: () => void) {
    if (linked) then();
    else void openLink();
  }

  async function pull() {
    const ok = await work("pull", async () => {
      toast(hostWords((await invoke<PullResult>("pull_athletes_from_hosted", { localEventId: eventId })).message));
      await data.reload();
    });
    if (ok) close();
  }

  const sendRoster = () => work("roster", async () => toast(hostWords(await invoke<string>("push_roster_to_hosted", { localEventId: eventId }))));

  let everyBagan = $state(true);
  let chosenBagans = $state<number[]>([]);
  let baganSearch = $state("");
  const foundBagans = $derived(d.bagans.filter((b) => baganName(b).toLowerCase().includes(baganSearch.trim().toLowerCase())));
  const baganName = (b: BaganItem) => b.nama_bagan || t("Bagan {id}", { id: b.id });

  function openBagan() {
    everyBagan = true;
    chosenBagans = [];
    baganSearch = "";
    show("bagan");
  }

  async function sendBagans() {
    const ok = await work("bagan", async () => {
      toast(hostWords(await invoke<string>("push_bagan_to_hosted", { localEventId: eventId, baganIds: everyBagan ? null : chosenBagans })));
      await data.reload();
    });
    if (ok) close();
  }

  async function sendResults() {
    const ok = await work("results", async () => {
      toast(hostWords(await invoke<string>("force_sync_results_to_hosted", { localEventId: eventId })));
      await data.reload();
    });
    if (ok) close();
  }

  // ---- The list ---------------------------------------------------------------------------
  let search = $state("");
  const matches = (x: SyncQueueEntry) => {
    const wanted = search.trim().toLowerCase();
    return !wanted || [rowTitle(x), rowDetail(x), x.last_error, x.kode_realtime, x.endpoint, `#${x.id}`].some((t) => t?.toLowerCase().includes(wanted));
  };
  const groups = $derived(
    [
      { key: "unsent", label: t("Belum terkirim"), count: d.stats.pending_count + d.stats.failed_count, rows: d.unsent.filter(matches) },
      { key: "sent", label: t("Terkirim"), count: d.stats.synced_count, rows: d.sent.filter(matches) },
    ].filter((g) => g.rows.length > 0),
  );

  function openRow(item: SyncQueueEntry) {
    row = item;
    show("row");
  }

  async function skip() {
    const item = row;
    if (!item) return;
    const ok = await work("skip", async () => {
      await invoke("mark_sync_item_synced", { itemId: item.id });
      await data.reload();
    });
    if (ok) close();
  }

  function pretty(payload: string): string {
    try {
      return JSON.stringify(JSON.parse(payload), null, 2);
    } catch {
      return payload;
    }
  }

  async function copyRow() {
    if (!row) return;
    try {
      await navigator.clipboard.writeText(pretty(row.payload));
      toast(t("Disalin"));
    } catch {
      toast(t("Belum bisa disalin"));
    }
  }

  const clearSent = () =>
    work("clear", async () => {
      const count = await invoke<number>("clear_synced_items", { eventId });
      toast(t("{n} catatan terkirim dibersihkan", { n: number.format(count) }));
      await data.reload();
    });

  // ---- For the technician -----------------------------------------------------------------
  let target = $state<SyncConfig["mode"]>("production");
  let address = $state("");
  let ping = $state.raw<PingResult | null>(null);

  function openTech() {
    target = d.config.mode;
    address = d.config.mode === "custom" ? d.config.url : "http://127.0.0.1:8001";
    ping = null;
    show("tech");
  }

  const setTarget = (mode: SyncConfig["mode"]) =>
    work("target", async () => {
      ping = null;
      try {
        await invoke<SyncConfig>("set_sync_config", { mode, customUrl: mode === "custom" ? address.trim() : null });
        await data.reload();
      } finally {
        target = d.config.mode;
      }
    });

  function pickTarget(mode: SyncConfig["mode"]) {
    if (busy) return;
    target = mode;
    if (mode !== "custom" && mode !== d.config.mode) void setTarget(mode);
  }

  const testWeb = () =>
    work("ping", async () => {
      ping = null;
      ping = await invoke<PingResult>("test_sync_connection", { url: d.config.url });
    });

  const TONE: Record<SyncStatus["tone"], { box: string; icon: string }> = {
    good: { box: "bg-emerald-500/15 text-emerald-300 border-emerald-500/40", icon: "M5 13l4 4L19 7" },
    busy: { box: "bg-sky-500/15 text-sky-300 border-sky-500/40", icon: "M12 19V5m0 0l-6 6m6-6l6 6" },
    warn: { box: "bg-amber-500/15 text-amber-300 border-amber-500/40", icon: "M12 8v5m0 3.5h.01" },
    bad: { box: "bg-rose-500/15 text-rose-300 border-rose-500/40", icon: "M6 18L18 6M6 6l12 12" },
    off: { box: "bg-white/[0.06] text-zinc-300 border-white/20", icon: "M12 4v8m5.7-5.7a8 8 0 11-11.4 0" },
  };
  const ROW: Record<RowState["key"], { color: string; icon: string }> = {
    sent: { color: "text-emerald-300", icon: TONE.good.icon },
    skipped: { color: "text-zinc-400", icon: "M5 6l7 6-7 6V6zm9 0l7 6-7 6V6z" },
    waiting: { color: "text-amber-300", icon: "M12 7v5l3 2m6-2a9 9 0 11-18 0 9 9 0 0118 0z" },
    stuck: { color: "text-rose-300", icon: "M12 9v4m0 4h.01M10.3 3.9L1.8 18a2 2 0 001.7 3h17a2 2 0 001.7-3L13.7 3.9a2 2 0 00-3.4 0z" },
    refused: { color: "text-rose-300", icon: TONE.bad.icon },
  };
  const CLOUD = "M7 18a4 4 0 01-.9-7.9 5.5 5.5 0 0110.7-1.4A4.5 4.5 0 0117.5 18H7z";
  const LINE = "flex flex-wrap items-center gap-x-3 gap-y-2 px-5 py-3 border-t border-white/[0.08]";
</script>

{#snippet icon(d: string, size = "w-5 h-5", stroke = 2)}
  <svg class="{size} shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width={stroke} aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" {d} /></svg>
{/snippet}

{#snippet bulk(label: string, d: string, run: () => void, what: Work | null = null)}
  <button type="button" onclick={run} disabled={!!busy} aria-busy={what !== null && busy === what} class="{SECONDARY} !h-12 w-full !text-[15px]">
    {@render icon(d, "w-5 h-5 text-zinc-400")}
    {what !== null && busy === what ? t("Mengirim…") : label}
  </button>
{/snippet}

<div class="h-full flex flex-col px-6 py-5 select-none bg-[#14161b] text-zinc-200 font-sans gap-4 overflow-y-auto">
  {#if client}
    <PageNote icon={CLOUD} title={t("Sinkronisasi web dibuka dari laptop utama")} />
  {:else if data.error}
    <PageNote failed title={t("Sinkronisasi web belum bisa dibuka")} text={data.error}>
      <button type="button" onclick={() => data.start()} class={PRIMARY}>{t("Coba lagi")}</button>
    </PageNote>
  {:else}
    <div class="relative flex-1 min-h-0 flex flex-col">
      {#if !data.loaded}
        <div out:bonesOut class="bones absolute inset-0 flex flex-col gap-4" aria-busy="true" aria-label={t("Memuat sinkronisasi web")}>
          <div class="bone h-48 rounded-2xl"></div>
          <div class="flex-1 min-h-0 grid lg:grid-cols-[1fr_300px] gap-4">
            <div class="bone rounded-2xl"></div>
            <div class="space-y-2.5">{#each [1, 2, 3, 4] as n (n)}<div class="bone h-12 rounded-xl"></div>{/each}</div>
          </div>
        </div>
      {:else}
        <div class="flex-1 min-h-0 flex flex-col gap-4">
          <section class="rounded-2xl border border-white/[0.1] bg-[#181a20] shadow-lg shrink-0" aria-label={t("Keadaan pengiriman")}>
            <div class="px-5 py-5 min-h-[104px] flex flex-wrap items-center gap-x-4 gap-y-3">
              {#key status.tone}
                <span in:pop class="w-14 h-14 rounded-2xl border flex items-center justify-center shrink-0 {TONE[status.tone].box}">
                  {@render icon(TONE[status.tone].icon, status.tone === "busy" ? "w-7 h-7 motion-safe:animate-pulse" : "w-7 h-7", 2.5)}
                </span>
              {/key}
              <div class="flex-1 min-w-[260px]">
                <p role="status" class="text-2xl font-black text-white tracking-tight leading-tight text-balance break-words">{status.title}</p>
                {#if status.detail || nextTry}
                  <p class="mt-1 text-sm text-zinc-300 break-words select-text tabular-nums">
                    {[status.detail, nextTry && t("dicoba lagi dalam {n} detik", { n: nextTry })].filter(Boolean).join(" • ")}
                  </p>
                {/if}
              </div>
              {#if status.action}
                {@const action = status.action}
                <button type="button" onclick={() => act(action)} disabled={!!busy && busy !== "send"} aria-busy={busy === "send"} class="{PRIMARY} !h-12 !px-6 !text-base {busy === 'send' ? 'working' : ''}">
                  {#key status.button}<span in:pop class="relative">{busy === "send" ? t("Mengirim…") : status.button}</span>{/key}
                </button>
              {/if}
            </div>

            {#if !realWeb}
              <div class="{LINE} text-amber-200">
                {@render icon(ROW.stuck.icon)}
                <span class="flex-1 min-w-[220px] text-sm font-semibold">{t("Dikirim ke web percobaan, bukan ke {web}", { web: WEB })}</span>
                <button type="button" onclick={() => setTarget("production")} disabled={!!busy} class={SECONDARY}>{t("Pakai {web}", { web: WEB })}</button>
              </div>
            {/if}

            {#each others as head (head.item_id)}
              <div class="{LINE} text-amber-200">
                {@render icon(ROW.stuck.icon)}
                <span class="flex-1 min-w-[220px] text-sm break-words select-text">
                  <strong class="font-semibold">{t("{event} tertahan:", { event: head.event_name || t("Data tanpa event") })}</strong>
                  {t("{why} • {n} data menunggu", { why: reasonText(head.last_error), n: number.format(head.waiting) })}
                </span>
                {#if head.event_id !== null}
                  <button type="button" onclick={() => stopOther(head)} disabled={!!busy} class={SECONDARY}>{t("Matikan pengiriman event itu")}</button>
                {/if}
              </div>
            {/each}

            <div class={LINE}>
              <span class="text-sm text-zinc-400 shrink-0">{t("Event di web")}</span>
              {#if linked}
                <span class="text-[15px] font-bold text-white truncate min-w-0 select-text" title={d.mapping.hosted_event_name}>{d.mapping.hosted_event_name}</span>
                {#if d.mapping.is_mismatch}
                  <span class="px-2.5 py-1 rounded-lg bg-amber-500/15 text-amber-200 text-[13px] font-semibold">{t("Namanya beda dengan event ini")}</span>
                {/if}
                <button type="button" onclick={openLink} disabled={!!busy} class={SECONDARY}>{t("Ganti")}</button>
              {:else}
                <span class="text-[15px] font-bold text-amber-200">{t("Belum dipilih")}</span>
                {#if status.action !== "link"}<button type="button" onclick={openLink} disabled={!!busy} class={SECONDARY}>{t("Pilih")}</button>{/if}
              {/if}
              <span class="ml-auto"><Switch label={t("Kirim skor selama pertandingan")} on={live} busy={busy === "live"} disabled={!activeEvent || (!!busy && busy !== "live")} onflip={flipLive} /></span>
            </div>
          </section>

          <div class="flex-1 lg:min-h-[320px] grid grid-cols-1 lg:grid-cols-[minmax(0,1fr)_300px] gap-4">
            <section class="min-h-[280px] lg:min-h-0 rounded-2xl border border-white/[0.08] bg-[#181a20] shadow-lg flex flex-col overflow-hidden" aria-label={t("Data yang dikirim")}>
              {#if d.stats.total_count === 0}
                <PageNote icon={CLOUD} title={t("Belum ada yang dikirim ke web")} />
              {:else}
                <div class="relative p-3 border-b border-white/[0.08] shrink-0">
                  <span class="absolute left-6 top-1/2 -translate-y-1/2 text-zinc-400 pointer-events-none">{@render icon("M21 21l-5-5m2-5a7 7 0 11-14 0 7 7 0 0114 0z")}</span>
                  <input type="search" bind:value={search} placeholder={t("Cari tatami, pemenang, atau masalah")} aria-label={t("Cari data yang dikirim")} class="{FIELD} !pl-11" />
                </div>
                <div class="flex-1 min-h-0 overflow-y-auto scrollbar-thin" use:dealChildren={eventId}>
                  {#each groups as group (group.key)}
                    <h3 class="sticky top-0 z-10 px-4 py-2 bg-[#111215] border-b border-white/[0.08] text-sm font-bold text-zinc-200 flex items-center gap-2">
                      {group.label}
                      <span class="tabular-nums text-zinc-400">{number.format(group.count)}</span>
                    </h3>
                    <ul>
                      {#each group.rows as item (item.id)}
                        {@const state = rowState(item.status, item.last_error)}
                        {@const detail = rowDetail(item)}
                        <li class="flex items-center border-b border-white/[0.05] pr-2">
                          <button type="button" onclick={() => openRow(item)} class="flex-1 min-w-0 min-h-12 px-4 py-2 flex items-center gap-3 text-left cursor-pointer hover:bg-white/[0.04] transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-white/50">
                            <span class={ROW[state.key].color}>{@render icon(ROW[state.key].icon)}</span>
                            <span class="flex-1 min-w-0">
                              <span class="block text-sm truncate"><strong class="font-semibold text-white">{rowTitle(item)}</strong>{#if detail}<span class="text-zinc-300">{` • ${detail}`}</span>{/if}</span>
                              {#if state.key === "stuck" || state.key === "refused"}<span class="block text-[13px] text-rose-200 truncate">{reasonText(item.last_error)}</span>{/if}
                            </span>
                            <span class={state.key === "skipped" || state.key === "refused" ? `text-[13px] shrink-0 ${ROW[state.key].color}` : "sr-only"}>{state.label}</span>
                            <span class="w-14 text-right text-[13px] text-zinc-400 tabular-nums shrink-0">{stamp(item.updated_at ?? item.created_at)}</span>
                          </button>
                          {#if state.key === "stuck" || state.key === "refused"}
                            <button
                              type="button"
                              onclick={() => {
                                row = item;
                                show("skip");
                              }}
                              class={SECONDARY}
                            >
                              {t("Lewati")}
                            </button>
                          {/if}
                        </li>
                      {/each}
                    </ul>
                  {:else}
                    <PageNote icon="M21 21l-5-5m2-5a7 7 0 11-14 0 7 7 0 0114 0z" title={t("Tidak ada yang cocok")}>
                      <button type="button" onclick={() => (search = "")} class={PRIMARY}>{t("Tampilkan semua")}</button>
                    </PageNote>
                  {/each}
                </div>
              {/if}
            </section>

            <div class="flex flex-col gap-2.5">
              {@render bulk(t("Ambil atlet dari web"), "M12 4v12m0 0l-5-5m5 5l5-5M5 20h14", () => needsLink(() => show("pull")))}
              {@render bulk(t("Kirim bagan"), "M4 6h5v5h6M4 18h5v-5m6-2h5", () => needsLink(openBagan))}
              {@render bulk(t("Kirim jadwal"), "M8 3v4m8-4v4M4 10h16M5 5h14a1 1 0 011 1v13a1 1 0 01-1 1H5a1 1 0 01-1-1V6a1 1 0 011-1z", () => needsLink(sendRoster), "roster")}
              {@render bulk(t("Kirim semua hasil"), "M12 20V8m0 0l-5 5m5-5l5 5M5 4h14", () => needsLink(() => show("results")))}
              <button type="button" onclick={openTech} class="mt-auto h-10 px-3 rounded-xl text-sm font-semibold text-zinc-400 hover:text-white hover:bg-white/[0.06] transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/40">{t("Info untuk teknisi")}</button>
            </div>
          </div>
        </div>
      {/if}
    </div>
  {/if}
</div>

{#if open === "link"}
  <Dialog title={t("Pilih event di web")} submit={t("Hubungkan")} submitting={t("Menghubungkan…")} busy={busy === "link"} disabled={hostedState !== "ready" || !hostedId} error={dialogError} onclose={close} onsubmit={link}>
    {#if hostedState === "loading"}
      <div class="bones" aria-busy="true" aria-label={t("Mengambil daftar event dari web")}><div class="bone h-11 rounded-xl"></div></div>
    {:else if hostedState === "failed"}
      <button type="button" onclick={openLink} class={SECONDARY}>{t("Coba lagi")}</button>
    {:else if hosted.length === 0}
      <p class="text-sm text-amber-200 leading-relaxed">{t("Belum ada event web untuk lisensi ini. Minta admin Ambrilindo menambahkannya.")}</p>
    {:else}
      <div in:arrive={{ y: 8 }}>
        <label for="hosted-event" class={LABEL}>{t("{event} dikirim ke", { event: activeEvent?.nama_event ?? t("Event ini") })}</label>
        <FuzzySelect id="hosted-event" items={hostedOptions} bind:value={hostedId} placeholder={t("Pilih event")} class="w-full" />
      </div>
    {/if}
  </Dialog>
{:else if open === "pull"}
  <Dialog title={t("Ambil atlet dari web?")} submit={t("Ambil atlet")} submitting={t("Mengambil…")} busy={busy === "pull"} error={dialogError} onclose={close} onsubmit={pull}>
    <ul class="space-y-2.5 text-sm text-zinc-200">
      <li class="flex gap-2.5"><span class="text-emerald-400">{@render icon(TONE.good.icon, "w-5 h-5", 2.5)}</span>{t("Atlet baru dari {event} ditambahkan", { event: d.mapping.hosted_event_name })}</li>
      <li class="flex gap-2.5"><span class="text-emerald-400">{@render icon(TONE.good.icon, "w-5 h-5", 2.5)}</span>{t("Atlet yang sudah ada disamakan dengan web")}</li>
      <li class="flex gap-2.5"><span class="text-emerald-400">{@render icon(TONE.good.icon, "w-5 h-5", 2.5)}</span>{t("Tidak ada atlet yang dihapus")}</li>
    </ul>
  </Dialog>
{:else if open === "bagan"}
  <Dialog title={t("Kirim bagan ke web")} submit={everyBagan ? t("Kirim semua bagan") : t("Kirim {n} bagan", { n: chosenBagans.length })} submitting={t("Mengirim…")} busy={busy === "bagan"} disabled={d.bagans.length === 0 || (!everyBagan && chosenBagans.length === 0)} error={dialogError} onclose={close} onsubmit={sendBagans}>
    {#if d.bagans.length === 0}
      <p class="text-sm text-amber-200">{t("Event ini belum punya bagan.")}</p>
    {:else}
      <Segmented label={t("Bagan yang dikirim")} options={[{ value: true, label: t("Semua"), count: d.bagans.length }, { value: false, label: t("Pilih sendiri") }]} value={everyBagan} onpick={(v) => (everyBagan = v)} />
      {#if !everyBagan}
        <div in:arrive={{ y: 8 }} class="mt-3">
          <input type="search" bind:value={baganSearch} placeholder={t("Cari bagan")} aria-label={t("Cari bagan")} class={FIELD} />
          <div class="mt-2 h-60 overflow-y-auto rounded-xl border border-white/[0.1] bg-[#111215] p-1 scrollbar-thin">
            {#each foundBagans as b (b.id)}
              {@const on = chosenBagans.includes(b.id)}
              <button type="button" role="checkbox" aria-checked={on} onclick={() => (chosenBagans = on ? chosenBagans.filter((id) => id !== b.id) : [...chosenBagans, b.id])} class="w-full min-h-10 px-3 py-2 rounded-lg flex items-center gap-3 text-sm text-left text-zinc-200 hover:bg-white/[0.06] transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-white/50">
                <Tick {on} />{baganName(b)}
              </button>
            {:else}
              <p class="p-3 text-sm text-zinc-400">{t("Tidak ada yang cocok")}</p>
            {/each}
          </div>
        </div>
      {/if}
    {/if}
  </Dialog>
{:else if open === "results" || open === "missed"}
  <Dialog title={open === "missed" ? t("Kirim yang tertinggal?") : t("Kirim semua hasil ke web?")} submit={t("Kirim sekarang")} submitting={t("Mengirim…")} cancelLabel={open === "missed" ? t("Nanti saja") : t("Batal")} busy={busy === "results"} error={dialogError} onclose={close} onsubmit={sendResults}>
    <ul class="space-y-2.5 text-sm">
      {#if open === "missed"}<li class="flex gap-2.5 text-white font-semibold"><span class="text-amber-300">{@render icon(ROW.stuck.icon)}</span>{t("{missed} belum ada di web", { missed: missedLabel(d.missed) })}</li>{/if}
      <li class="flex gap-2.5 text-zinc-200"><span class="text-emerald-400">{@render icon(TONE.good.icon, "w-5 h-5", 2.5)}</span>{t("Semua bagan dan hasil di web dibuat sama persis dengan laptop ini")}</li>
      <li class="flex gap-2.5 text-amber-200"><span class="text-amber-300">{@render icon(ROW.stuck.icon)}</span>{t("Jangan dikirim kalau hasil di web lebih baru")}</li>
    </ul>
  </Dialog>
{:else if open === "skip" && row}
  <Dialog title={t("Lewati {what} ini?", { what: rowTitle(row).toLowerCase() })} submit={t("Lewati")} submitting={t("Melewati…")} danger busy={busy === "skip"} error={dialogError} onclose={close} onsubmit={skip}>
    <ul class="space-y-2.5 text-sm">
      {#if rowDetail(row)}<li class="text-white font-semibold">{rowDetail(row)}</li>{/if}
      <li class="flex gap-2.5 text-rose-200"><span class="text-rose-400">{@render icon(TONE.bad.icon, "w-5 h-5", 2.5)}</span>{t("Data ini tidak dikirim ke web")}</li>
      <li class="flex gap-2.5 text-zinc-300"><span class="text-emerald-400">{@render icon(TONE.good.icon, "w-5 h-5", 2.5)}</span>{t("Hasil di laptop ini tetap ada, dan bisa disusulkan dengan \"Kirim semua hasil\"")}</li>
    </ul>
  </Dialog>
{:else if open === "row" && row}
  {@const item = row}
  {@const state = rowState(item.status, item.last_error)}
  <Dialog title={rowTitle(item)} width="max-w-lg" onclose={close}>
    <div class="space-y-4">
      {#if rowDetail(item)}<p class="text-[15px] text-white font-semibold">{rowDetail(item)}</p>{/if}
      <p class="flex items-center gap-2.5 text-sm {ROW[state.key].color}">{@render icon(ROW[state.key].icon)}{state.label}, {stamp(item.updated_at ?? item.created_at)}</p>
      {#if item.last_error && state.key !== "sent"}<p class="text-sm text-rose-200">{reasonText(item.last_error)}</p>{/if}
      <details class="text-sm text-zinc-300 rounded-xl border border-white/[0.1] bg-[#111215]">
        <summary class="px-3.5 py-3 cursor-pointer font-semibold hover:text-white rounded-xl focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/40">{t("Info untuk teknisi")}</summary>
        <div class="px-3.5 pb-3.5 space-y-2 font-mono text-xs select-text break-words">
          <p>{t("#{id} /{endpoint}, {times} percobaan", { id: item.id, endpoint: item.endpoint, times: item.retry_count })}</p>
          {#if item.kode_realtime}<p>{item.kode_realtime}</p>{/if}
          {#if item.last_error}<p class="text-rose-200">{item.last_error}</p>{/if}
          <pre class="max-h-52 overflow-auto whitespace-pre-wrap scrollbar-thin">{pretty(item.payload)}</pre>
          <button type="button" onclick={copyRow} class="{SECONDARY} font-sans">{t("Salin data")}</button>
        </div>
      </details>
      <div class="flex flex-wrap justify-end gap-2">
        {#if state.key !== "sent" && state.key !== "skipped"}<button type="button" onclick={() => show("skip")} class={SECONDARY}>{t("Lewati")}</button>{/if}
        <button type="button" data-cancel onclick={close} class={PRIMARY}>{t("Tutup")}</button>
      </div>
    </div>
  </Dialog>
{:else if open === "tech"}
  <Dialog title={t("Info untuk teknisi")} width="max-w-xl" error={dialogError} busy={busy === "target"} onclose={close} onsubmit={() => target === "custom" && address.trim() && setTarget("custom")}>
    <div class="space-y-5">
      <div>
        <p class={LABEL}>{t("Server tujuan")}</p>
        <Segmented label={t("Server tujuan")} options={[{ value: "production", label: WEB }, { value: "local", label: t("Percobaan di laptop ini") }, { value: "custom", label: t("Alamat lain") }]} value={target} onpick={pickTarget} />
        {#if target === "custom"}
          <div in:arrive={{ y: 8 }} class="mt-2 flex gap-2">
            <input type="text" bind:value={address} aria-label={t("Alamat server")} placeholder="http://192.168.1.100:8001" class="{FIELD} font-mono" />
            <button type="submit" disabled={!address.trim() || !!busy} class="{PRIMARY} !h-11">{t("Pakai")}</button>
          </div>
        {/if}
        <div class="mt-3 flex flex-wrap items-center gap-3">
          <button type="button" onclick={testWeb} disabled={!!busy} class={SECONDARY}>{busy === "ping" ? t("Mengetes…") : t("Tes koneksi")}</button>
          {#if ping}
            <p in:pop role="status" class="flex-1 min-w-0 text-sm break-words select-text {ping.success ? 'text-emerald-300' : 'text-rose-300'}">{ping.success ? t("Tersambung, {ms} ms", { ms: ping.latency_ms }) : hostWords(ping.message)}</p>
          {:else}
            <p class="flex-1 min-w-0 text-sm font-mono text-zinc-400 truncate select-text">{d.config.url}</p>
          {/if}
        </div>
      </div>

      <div class="flex flex-wrap items-center gap-2">
        <Switch label={t("Kirim otomatis")} on={d.auto} busy={busy === "auto"} onflip={flipAuto} />
        <button type="button" onclick={clearSent} disabled={!!busy || d.stats.synced_count === 0} class="{SECONDARY} !h-11">{t("Bersihkan {n} catatan terkirim", { n: number.format(d.stats.synced_count) })}</button>
      </div>

      <dl class="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1.5 text-sm">
        <dt class="text-zinc-400">{t("Event di web")}</dt>
        <dd class="select-text">{d.mapping.hosted_event_id ? `ID ${d.mapping.hosted_event_id}` : t("Belum dipilih")}</dd>
        <dt class="text-zinc-400">{t("Izin")}</dt>
        <dd class={d.auth.mode === "license" ? "" : "text-amber-200"}>{d.auth.mode === "license" ? t("Lisensi") : d.auth.mode === "legacy" ? t("Token lama, aktifkan lisensi sebelum token ini dimatikan") : hostWords(d.auth.message ?? "") || t("Belum ada lisensi")}</dd>
      </dl>
    </div>
  </Dialog>
{/if}
