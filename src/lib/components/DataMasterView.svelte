<script lang="ts">
  import { locale, t } from "$lib/i18n.svelte";
  import { untrack } from "svelte";
  import { revealItemInDir } from "@tauri-apps/plugin-opener";
  import { invoke, isClientMode } from "$lib/api_client";
  import { backup, backupNow, fileName, makeBackup } from "$lib/backup.svelte";
  import { eventData, reason } from "$lib/eventData.svelte";
  import { bonesOut, dealChildren, pop } from "$lib/motion";
  import type { BaganItem, EventMapping, SyncConfig } from "$lib/types";
  import DeleteDialog from "./DeleteDialog.svelte";
  import { FIELD, LABEL } from "./Dialog.svelte";
  import { PRIMARY, SECONDARY } from "./ListPage.svelte";
  import PageNote from "./PageNote.svelte";
  import Tick from "./Tick.svelte";

  interface Props {
    eventId: number;
    eventName: string;
    /** Scores of this event go to the web. */
    live: boolean;
    onRefreshEvent: () => void;
    onShowToast: (msg: string) => void;
    /** Called after this event was deleted; the shell switches to another event. */
    onEventDeleted?: (eventId: number) => void;
  }

  let { eventId, eventName, live, onRefreshEvent, onShowToast, onEventDeleted }: Props = $props();

  // These commands only run on the main computer.
  const client = isClientMode();
  const number = { format: (n: number) => n.toLocaleString(locale()) };
  const many = (n: number, what: string) => `${number.format(n)} ${what}`;

  const nothing = { bagans: 0, festival: 0, athletes: 0, categories: 0, contingents: 0, perguruans: 0, tatamis: 0, wasits: 0, days: 0 };

  const isFestival = (b: BaganItem) =>
    b.id !== 0 && b.kode !== "000" && ((b.nama_bagan || "").toUpperCase().includes("FESTIVAL") || (b.kode || "").toUpperCase().startsWith("F"));

  const data = eventData(
    () => eventId,
    nothing,
    async (id) => {
      if (client) return nothing;
      const list = <T,>(command: string) => invoke<T[]>(command, { eventId: id });
      // One that fails fails all: a silent 0 would say there is nothing to delete.
      const [bagans, athletes, categories, contingents, perguruans, tatamis, wasits, timetable] = await Promise.all([
        list<BaganItem>("get_bagans"),
        list<{ additional_code?: string | null }>("get_athletes"),
        list("get_categories"),
        list("get_contingents"),
        list("get_perguruans"),
        list("get_tatamis"),
        list("get_wasits"),
        invoke<{ days?: unknown[] }>("get_timetable_editor_data", { eventId: id }),
      ]);
      return {
        bagans: bagans.length,
        festival: bagans.filter(isFestival).length,
        // the members of a team (MEMBER_…) belong to its entry
        athletes: athletes.filter((a) => !String(a.additional_code || "").startsWith("MEMBER_")).length,
        categories: categories.length,
        contingents: contingents.length,
        perguruans: perguruans.length,
        tatamis: tatamis.length,
        wasits: wasits.length,
        days: timetable.days?.length ?? 0,
      };
    },
    (message) => onShowToast(message),
  );
  const n = $derived(data.value);
  const empty = $derived(Object.values(n).every((count) => count === 0));

  // ---- What can be deleted ----------------------------------------------------------------
  interface Removal {
    command: string;
    name: string;
    verb?: [string, string];
    lost: string[];
    kept: string[];
    agree: string;
    done: string;
  }

  const WEB_STAYS = "Yang sudah ada di web tetap ada";
  // only deleted brackets are taken off the web, and only while scores are sent
  const webBagans = $derived(live ? { lost: ["Bagan itu juga hilang dari web"], kept: [] } : { lost: [], kept: [WEB_STAYS] });

  const parts = $derived<{ label: string; count: number; removal: Removal }[]>([
    {
      label: "Atlet",
      count: n.athletes,
      removal: {
        command: "delete_all_athletes",
        name: "semua atlet",
        lost: [many(n.athletes, "atlet"), "Nama atlet dan juara di semua bagan"],
        kept: ["Nomor tanding, kontingen, dan perguruan tetap ada", WEB_STAYS],
        agree: "Ya, hapus semua atlet",
        done: "Semua atlet dihapus",
      },
    },
    {
      label: "Nomor tanding",
      count: n.categories,
      removal: {
        command: "delete_all_categories",
        name: "semua nomor tanding",
        lost: [many(n.categories, "nomor tanding"), `${many(n.bagans, "bagan")} beserta skor dan juaranya`, "Isi jadwal", ...webBagans.lost],
        kept: ["Atlet tetap ada, tetapi tanpa nomor tanding", ...webBagans.kept],
        agree: "Ya, hapus semua nomor tanding",
        done: "Semua nomor tanding dihapus",
      },
    },
    {
      label: "Semua bagan",
      count: n.bagans,
      removal: {
        command: "delete_all_bagans",
        name: "semua bagan",
        lost: [`${many(n.bagans, "bagan")} beserta skor dan juaranya`, ...webBagans.lost],
        kept: ["Atlet, nomor tanding, dan jadwal tetap ada", ...webBagans.kept],
        agree: "Ya, hapus semua bagan",
        done: "Semua bagan dihapus",
      },
    },
    {
      label: "Bagan festival",
      count: n.festival,
      removal: {
        command: "delete_all_festival_bagans",
        name: "semua bagan festival",
        lost: [`${many(n.festival, "bagan festival")} beserta skor dan juaranya`, ...webBagans.lost],
        kept: [n.bagans > n.festival ? `${many(n.bagans - n.festival, "bagan prestasi")} tetap ada` : "Atlet dan nomor tanding tetap ada", ...webBagans.kept],
        agree: "Ya, hapus semua bagan festival",
        done: "Semua bagan festival dihapus",
      },
    },
    {
      label: "Kontingen",
      count: n.contingents,
      removal: {
        command: "delete_all_contingents",
        name: "semua kontingen",
        lost: [many(n.contingents, "kontingen"), "Kontingen di data setiap atlet"],
        kept: ["Atlet dan bagan tetap ada", WEB_STAYS],
        agree: "Ya, hapus semua kontingen",
        done: "Semua kontingen dihapus",
      },
    },
    {
      label: "Perguruan",
      count: n.perguruans,
      removal: {
        command: "delete_all_perguruans",
        name: "semua perguruan",
        lost: [many(n.perguruans, "perguruan"), "Perguruan di data setiap atlet dan wasit"],
        kept: ["Atlet, wasit, dan bagan tetap ada", WEB_STAYS],
        agree: "Ya, hapus semua perguruan",
        done: "Semua perguruan dihapus",
      },
    },
  ]);

  const everything = $derived([
    `${many(n.bagans, "bagan")} beserta skor dan juaranya`,
    `${many(n.athletes, "atlet")} dan ${many(n.categories, "nomor tanding")}`,
    `${many(n.contingents, "kontingen")} dan ${many(n.perguruans, "perguruan")}`,
    `${many(n.tatamis, "tatami")}, ${many(n.wasits, "wasit")}, dan jadwal ${many(n.days, "hari")}`,
    "Kop surat, dan hasil yang belum terkirim ke web",
  ]);

  const reset = $derived<Removal>({
    command: "reset_total_tournament",
    name: "event ini",
    verb: ["Reset", "Mereset…"],
    lost: [...everything, ...webBagans.lost],
    kept: [`${eventName} tetap ada, tetapi kosong`, "Desain cetak tetap ada", ...webBagans.kept],
    agree: "Ya, kosongkan event ini",
    done: `${eventName} sudah kosong`,
  });

  // ---- The open dialog --------------------------------------------------------------------
  // It keeps the event and the numbers it was opened with.
  let asked = $state.raw<(Removal & { eventId: number }) | null>(null);
  let doomed = $state.raw<{ id: number; name: string; lost: string[]; web: string | null } | null>(null);
  let typed = $state("");
  let backupFirst = $state(true);
  let alsoWeb = $state(false);
  let busy = $state(false);
  let failure = $state("");

  const same = (a: string, b: string) => a.trim().toUpperCase() === b.trim().toUpperCase();
  const nameTyped = $derived(!!doomed && typed.trim() !== "" && same(typed, doomed.name));

  function close() {
    asked = null;
    doomed = null;
    failure = "";
  }
  // a question about one event must never be answered for another
  $effect(() => {
    void eventId;
    untrack(close);
  });

  function ask(removal: Removal) {
    failure = "";
    asked = { ...removal, eventId };
  }

  /** The web event this one is linked to, by name; null when there is none. */
  async function linkedTo(id: number) {
    const config = await invoke<SyncConfig>("get_sync_config");
    const mapping = await invoke<EventMapping>("get_event_mapping", { localEventId: id, localEventName: null, targetMode: config.mode });
    return mapping.hosted_event_id ? mapping.hosted_event_name || "event yang terhubung" : null;
  }

  async function askEvent() {
    const event = { id: eventId, name: eventName, lost: [...everything, "Desain cetak dan hubungan ke event di web", "Event ini dari daftar"] };
    let web: string | null;
    try {
      web = await linkedTo(event.id);
    } catch (err) {
      onShowToast(`Hubungan ke web gagal dibaca: ${reason(err)}`);
      return;
    }
    if (event.id !== eventId) return;
    failure = "";
    typed = "";
    backupFirst = true;
    alsoWeb = false;
    doomed = { ...event, web };
  }

  async function remove() {
    const what = asked;
    if (!what || busy) return;
    busy = true;
    failure = "";
    try {
      await invoke(what.command, { eventId: what.eventId });
      close();
      onShowToast(what.done);
      onRefreshEvent();
      void data.reload();
    } catch (err) {
      failure = reason(err);
    } finally {
      busy = false;
    }
  }

  async function removeEvent() {
    const event = doomed;
    if (!event || !nameTyped || busy) return;
    busy = true;
    failure = "";
    let safe = !backupFirst;
    try {
      if (!safe) {
        await backupNow();
        safe = true;
      }
      const gone = await invoke<{ deleted_web_bagans: number | null }>("delete_event", { eventId: event.id, alsoWeb: !!event.web && alsoWeb });
      close();
      const web = gone.deleted_web_bagans;
      onShowToast(`${event.name} dihapus${web == null ? "" : web > 0 ? `, juga ${many(web, "bagan")} di web` : ". Di web tidak ada bagannya"}`);
      onEventDeleted?.(event.id);
    } catch (err) {
      failure = safe ? reason(err) : `Cadangan gagal dibuat, jadi event tidak dihapus. ${reason(err)}`;
    } finally {
      busy = false;
    }
  }

  async function save(where: "here" | "elsewhere") {
    try {
      if (await makeBackup(where)) onShowToast(`Cadangan tersimpan: ${fileName(backup.path)}`);
    } catch (err) {
      onShowToast(`Cadangan gagal dibuat: ${reason(err)}`);
    }
  }

  async function showFile() {
    try {
      await revealItemInDir(backup.path);
    } catch (err) {
      onShowToast(`Folder gagal dibuka: ${reason(err)}`);
    }
  }

  const SHIELD = "M9 12l2 2 4-4m6 1c0 5-3.6 8.7-9 10-5.4-1.3-9-5-9-10V6l9-3 9 3v5z";
  const TRASH = "M5 7l1 12a2 2 0 002 2h8a2 2 0 002-2l1-12M10 11v6m4-6v6M4 7h16M9 7V4h6v3";
  const REMOVE =
    "h-10 px-3.5 rounded-xl border border-rose-500/40 text-rose-200 hover:bg-rose-500/15 hover:text-white font-semibold text-sm transition-colors flex items-center gap-2 whitespace-nowrap cursor-pointer disabled:opacity-35 disabled:cursor-not-allowed focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/50";
</script>

{#snippet icon(d: string, size = "w-[18px] h-[18px]")}
  <svg class="{size} shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" {d} /></svg>
{/snippet}

<div class="h-full flex flex-col px-6 py-5 select-none bg-[#14161b] text-zinc-200 font-sans gap-5 overflow-y-auto">
  {#if client}
    <PageNote icon={SHIELD} title="Cadangan dan reset dibuka dari laptop utama" />
  {:else}
    <section class="rounded-2xl border border-emerald-500/30 bg-[#181a20] shadow-lg px-5 py-4 flex flex-wrap items-center gap-x-4 gap-y-3 shrink-0" aria-labelledby="backup-title">
      <span class="w-14 h-14 rounded-2xl border border-emerald-500/40 bg-emerald-500/15 text-emerald-300 flex items-center justify-center shrink-0">{@render icon(SHIELD, "w-7 h-7")}</span>
      <div class="flex-1 min-w-[240px]">
        <h2 id="backup-title" class="text-xl font-black text-white tracking-tight">Cadangan semua event</h2>
        {#if backup.path}
          {#key backup.path}
            <p in:pop role="status" class="mt-1 flex items-center gap-2 text-sm text-emerald-300 origin-left min-w-0">
              {@render icon("M5 13l4 4L19 7")}
              <span class="truncate select-text" title={backup.path}>{fileName(backup.path)}</span>
              <button type="button" onclick={showFile} class="shrink-0 rounded font-semibold text-zinc-200 hover:text-white underline underline-offset-4 decoration-white/30 cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/50">Buka foldernya</button>
            </p>
          {/key}
        {/if}
      </div>
      <button type="button" onclick={() => save("elsewhere")} disabled={!!backup.busy || busy} class="{SECONDARY} !h-12">{backup.busy === "elsewhere" ? "Menyimpan…" : "Simpan ke flashdisk"}</button>
      <button type="button" onclick={() => save("here")} disabled={!!backup.busy || busy} aria-busy={backup.busy === "here"} class="{PRIMARY} !h-12 !px-6 !text-base {backup.busy === 'here' ? 'working' : ''}">
        <span class="relative">{backup.busy === "here" ? "Mencadangkan…" : "Cadangkan"}</span>
      </button>
    </section>

    <section class="flex-1 flex flex-col gap-3" aria-labelledby="clean-title">
      <h2 id="clean-title" class="text-lg font-black text-white tracking-tight truncate">Hapus data {eventName}</h2>
      {#if data.error}
        <PageNote failed title="Data event gagal dibaca" text={data.error}>
          <button type="button" onclick={() => data.start()} class={PRIMARY}>Coba lagi</button>
        </PageNote>
      {:else}
        <div class="relative">
          {#if !data.loaded}
            <div out:bonesOut class="bones absolute inset-0 space-y-3" aria-busy="true" aria-label="Menghitung data event">
              <div class="grid grid-cols-2 xl:grid-cols-3 gap-3">{#each parts as p (p.label)}<div class="bone h-20 rounded-2xl"></div>{/each}</div>
              <div class="bone h-[137px] rounded-2xl"></div>
            </div>
          {/if}
          <div class="space-y-3 {data.loaded ? '' : 'invisible'}" inert={!data.loaded}>
            <ul class="grid grid-cols-2 xl:grid-cols-3 gap-3" use:dealChildren={data.loaded}>
              {#each parts as part (part.label)}
                <li class="h-20 rounded-2xl border border-white/[0.08] bg-[#181a20] shadow-lg pl-5 pr-4 flex items-center gap-3">
                  <p class="flex-1 min-w-0">
                    <span class="block text-2xl font-black text-white tabular-nums leading-tight">{number.format(part.count)}</span>
                    <span class="block text-sm text-zinc-300 truncate">{part.label}</span>
                  </p>
                  <button type="button" onclick={() => ask(part.removal)} disabled={part.count === 0} aria-label="Hapus {part.removal.name}" class={REMOVE}>{@render icon(TRASH)}Hapus</button>
                </li>
              {/each}
            </ul>
            <div class="rounded-2xl border border-rose-500/35 bg-rose-500/[0.05] divide-y divide-rose-500/20">
              <div class="pl-5 pr-4 py-3.5 flex items-center justify-between gap-3">
                <p class="text-[15px] font-bold text-white">Kosongkan semua isi event ini</p>
                <button type="button" onclick={() => ask(reset)} disabled={empty} class="{REMOVE} min-w-36 justify-center">Reset event</button>
              </div>
              <div class="pl-5 pr-4 py-3.5 flex items-center justify-between gap-3">
                <p class="text-[15px] font-bold text-white">Hapus event ini dari daftar</p>
                <button type="button" onclick={askEvent} class="{REMOVE} min-w-36 justify-center">Hapus event</button>
              </div>
            </div>
          </div>
        </div>
      {/if}
    </section>
  {/if}
</div>

{#if asked}
  <DeleteDialog name={asked.name} verb={asked.verb} lost={asked.lost} kept={asked.kept} agree={asked.agree} {busy} error={failure} onclose={close} onconfirm={remove} />
{:else if doomed}
  {@const web = !!doomed.web && alsoWeb}
  <DeleteDialog
    name={doomed.name}
    lost={web ? [...doomed.lost, "Bagan, jadwal, dan hasilnya di web"] : doomed.lost}
    kept={web ? ["Event lain, juga event dan pendaftaran di web, tetap ada"] : ["Event lain tidak ikut terhapus", WEB_STAYS]}
    locked={!nameTyped}
    {busy}
    error={failure}
    onclose={close}
    onconfirm={removeEvent}
  >
    <div class="mt-5 space-y-2">
      {@render choice("Buat cadangan dulu", backupFirst, "bg-emerald-500/10 border-emerald-500/40 text-emerald-100", () => (backupFirst = !backupFirst))}
      {#if doomed.web}
        {@render choice(`Hapus juga di web: ${doomed.web}`, alsoWeb, "bg-rose-500/15 border-rose-400/60 text-rose-100", () => (alsoWeb = !alsoWeb))}
      {/if}
    </div>
    <label for="doomed-name" class="{LABEL} mt-4">Ketik nama event: <span class="text-white select-text">{doomed.name}</span></label>
    <input id="doomed-name" type="text" bind:value={typed} autocomplete="off" spellcheck="false" disabled={busy} class="{FIELD} {nameTyped ? '!border-rose-400' : ''}" />
  </DeleteDialog>
{/if}

{#snippet choice(label: string, on: boolean, tone: string, toggle: () => void)}
  <button type="button" role="checkbox" aria-checked={on} disabled={busy} onclick={toggle} class="w-full min-h-12 px-3.5 py-2.5 rounded-xl border flex items-center gap-3 text-sm font-semibold text-left transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/50 {on ? tone : 'bg-[#111215] border-white/[0.14] text-zinc-200 hover:border-white/30'}">
    <Tick {on} />
    <span class="min-w-0 break-words">{label}</span>
  </button>
{/snippet}
