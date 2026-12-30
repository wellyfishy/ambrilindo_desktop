<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import { onDestroy, tick, untrack } from "svelte";
  import { invoke } from "$lib/api_client";
  import { reason } from "$lib/eventData.svelte";
  import { fullName, joinUnits, mixName, mixUnits, shortName, suggestMixes, takeOut, type FestivalMixGroupData, type MixClass, type MixUnit } from "$lib/festival_mix_helper";
  import { forcedClashes, moveInTatami, moveToTatami, rosterState, shownSections, swapAthletes, type Corner, type Place, type RosterFilter } from "$lib/festival_roster";
  import { bonesOut, dealChildren, flyCards, keepCards, pop, popOut, spotlight } from "$lib/motion";
  import type { FestivalSlot } from "$lib/roster_adapter";
  import { followSchedule } from "$lib/roster_data";
  import { registerUnsavedGuard } from "$lib/unsavedGuard.svelte";
  import type { FestivalAthlete, FestivalCategory, FestivalMatch, FestivalRosterData } from "$lib/types";
  import Dialog, { FIELD, LABEL } from "./Dialog.svelte";
  import FestivalPickPartner from "./FestivalPickPartner.svelte";
  import FestivalRosterPrint from "./FestivalRosterPrint.svelte";
  import FestivalSuggestions from "./FestivalSuggestions.svelte";
  import { PRIMARY, SECONDARY } from "./ListPage.svelte";
  import MoreMenu from "./MoreMenu.svelte";
  import Segmented from "./Segmented.svelte";

  interface Props {
    eventId: number;
    onShowToast?: (message: string, action?: { label: string; run: () => void }) => void;
    /** To the list of categories, when there is no festival class yet. */
    onOpenCategories?: () => void;
    /** Tatami, day and time are arranged there. */
    onOpenSchedule?: () => void;
  }
  let { eventId, onShowToast = () => {}, onOpenCategories, onOpenSchedule }: Props = $props();

  let data = $state<FestivalRosterData | null>(null);
  let mixGroups = $state.raw<FestivalMixGroupData[]>([]);
  /** When the classes play; as long as Jadwal has none of them, the tatami is chosen here. */
  let slots = $state.raw<Map<number, FestivalSlot>>(new Map());
  let scheduled = $derived(slots.size > 0);
  let loadError = $state("");
  /** The classes stand in the order somebody chose, not kata first and by age. */
  let manual = $state(false);
  let dirty = $state(false);
  let saving = $state(false);
  /** Something is being paired or read again: nothing else starts meanwhile. */
  let working = $state(false);

  let filter = $state<RosterFilter>({ tatami: "all", discipline: "all", search: "" });
  let pick = $state.raw<Place | null>(null);
  let printing = $state<number | "all" | null>(null);
  /** The class whose partner is being chosen from the whole list. */
  let pickFor = $state.raw<MixUnit | null>(null);
  let suggesting = $state(false);
  let renaming = $state<{ id: number; name: string } | null>(null);
  let renameError = $state("");
  let askPairAll = $state(false);
  let pairError = $state("");
  let list = $state<HTMLElement>();

  onDestroy(registerUnsavedGuard({ label: t("Roster festival"), isDirty: () => dirty, save }));

  // ---- Reading and saving ----
  let turn = 0;
  async function load(): Promise<void> {
    const mine = ++turn;
    try {
      const [roster, groups] = await Promise.all([
        invoke<FestivalRosterData>("get_festival_roster_data", { eventId }),
        invoke<FestivalMixGroupData[]>("get_festival_mix_groups", { eventId }),
      ]);
      const now = await followSchedule(eventId, roster).catch(() => ({ roster, slots }));
      if (mine !== turn) return;
      slots = now.slots;
      show(now.roster);
      mixGroups = groups ?? [];
      loadError = "";
    } catch (err) {
      if (mine !== turn) return;
      if (data) onShowToast(t("Roster terbaru belum bisa dimuat: {err}", { err: reason(err) }));
      else loadError = reason(err);
    }
  }
  /** What the host has now. */
  function show(roster: FestivalRosterData) {
    data = roster;
    manual = roster.manual_order === true;
    dirty = false;
    pick = null;
    if (filter.tatami !== "all" && !roster.sections.some((s) => s.tatami_id === filter.tatami)) filter.tatami = "all";
  }
  /** Jadwal was changed, here or on another laptop, while something here is not saved yet. */
  let behind = false;
  $effect(() => {
    const again = () => {
      if (dirty || working || saving) behind = true;
      else if (data) void onHost(load, "class-");
    };
    window.addEventListener("ambrilindo:timetable_updated", again);
    return () => window.removeEventListener("ambrilindo:timetable_updated", again);
  });
  $effect(() => {
    if (dirty || working || saving || !behind) return;
    behind = false;
    untrack(() => void onHost(load, "class-"));
  });
  $effect(() => {
    void eventId;
    untrack(() => {
      data = null;
      slots = new Map();
      loadError = "";
      pickFor = renaming = null;
      suggesting = false;
      filter = { tatami: "all", discipline: "all", search: "" };
      void load();
    });
    return () => {
      turn++;
    };
  });

  async function save(): Promise<boolean> {
    if (!data || !dirty) return true;
    if (saving) return false;
    saving = true;
    const sent = JSON.stringify(rosterState(data, manual));
    try {
      await invoke("save_festival_roster_state", { eventId, rosterState: JSON.parse(sent) });
      // Something may have been changed while it was being saved.
      dirty = sent !== JSON.stringify(rosterState(data, manual));
      return !dirty;
    } catch (err) {
      onShowToast(t("Roster belum tersimpan. {err}", { err: reason(err) }));
      return false;
    } finally {
      saving = false;
    }
  }

  // ---- What is shown ----
  let sections = $derived(data ? shownSections(data, filter) : []);
  let classes = $derived(data?.sections.flatMap((s) => s.categories) ?? []);
  let clashes = $derived(classes.filter((c) => c.matches.some((m) => m.is_clash)));
  let lonely = $derived(classes.filter((c) => c.atlet_count === 1));
  /** As they are registered: a merge is given back as its classes. */
  let rawClasses = $derived<MixClass[]>(
    classes.flatMap((c) => (c.mixed_from.length > 0 ? c.mixed_from.map((m) => ({ id: m.id, nama: m.nama, athletes: m.atlet_count })) : [{ id: c.id, nama: c.nama, athletes: c.atlet_count }])),
  );

  let units = $derived(mixUnits(rawClasses, mixGroups));
  let suggested = $derived(suggestMixes(units).mixes);
  const unitOf = (id: number) => units.find((u) => u.id === id);

  /** To the first class with two athletes of one contingent; the filters may be hiding it. */
  async function showClash() {
    const c = clashes[0];
    if (!sections.some((s) => s.categories.includes(c))) filter = { tatami: "all", discipline: "all", search: "" };
    await tick();
    const row = list?.querySelector<HTMLElement>("[data-clash]");
    row?.scrollIntoView({ block: "center", behavior: "smooth" });
    row?.querySelector("button")?.focus({ preventScroll: true });
  }

  // ---- Changes: seen at once, saved with "Simpan" ----
  /** Runs a change of the page; the cards that moved travel to their new place. */
  async function move(kind: "class-" | "athlete-", change: () => boolean | void) {
    const before = list ? keepCards(list, kind) : null;
    if (change() === false) return;
    await tick();
    if (before && list) flyCards(list, before, list, kind);
  }

  function choose(p: Place) {
    if (!data || working) return;
    if (pick && pick.category === p.category) {
      const first = pick;
      pick = null;
      if (first.match === p.match && first.corner === p.corner) return;
      void move("athlete-", () => swapAthletes(data!, first, p) && ((dirty = true), true));
    } else pick = p;
  }
  let picked = $derived.by(() => {
    if (!pick) return null;
    const m = classes.find((c) => c.id === pick!.category)?.matches.find((m) => m.match_num === pick!.match);
    return m?.[pick.corner] ?? null;
  });

  function corners(c: FestivalCategory, m: FestivalMatch) {
    pick = null;
    void move("athlete-", () => swapAthletes(data!, { category: c.id, match: m.match_num, corner: "aka" }, { category: c.id, match: m.match_num, corner: "ao" }) && ((dirty = true), true));
  }

  function toTatami(c: FestivalCategory, tatamiId: number) {
    const to = data?.sections.find((s) => s.tatami_id === tatamiId);
    if (!to) return;
    void move("class-", () => moveToTatami(data!, c.id, tatamiId, manual) && ((dirty = true), true));
    onShowToast(t("{name} sekarang di Tatami {number}", { name: c.display_name, number: to.tatami_number }));
  }

  function step(c: FestivalCategory, by: -1 | 1) {
    const s = sections.find((s) => s.categories.some((x) => x.id === c.id));
    if (!s) return;
    void move("class-", () => moveInTatami(s.section, c.id, by, s.categories.map((x) => x.id)) && ((dirty = manual = true), true));
  }

  // ---- Work on the host: whatever is not saved yet is saved first ----
  async function onHost(work: () => Promise<void>, kind: "class-" | "athlete-" = "athlete-"): Promise<string> {
    if (working) return "";
    working = true;
    pick = null;
    try {
      if (!(await save())) return t("Perubahan sebelumnya belum bisa disimpan.");
      const before = list ? keepCards(list, kind) : null;
      await work();
      await tick();
      if (before && list) flyCards(list, before, list, kind);
      return "";
    } catch (err) {
      return reason(err);
    } finally {
      working = false;
    }
  }

  async function pairAgain(c: FestivalCategory) {
    const failed = await onHost(async () => show(await invoke<FestivalRosterData>("auto_pair_festival_category", { eventId, nomorTandingId: c.id })));
    if (failed) return onShowToast(t("Belum dipasangkan ulang. {failed}", { failed }));
    onShowToast(t("{name} dipasangkan ulang", { name: c.display_name }));
  }
  async function pairAll() {
    pairError = "";
    const failed = await onHost(async () => show(await invoke<FestivalRosterData>("auto_pair_festival_category", { eventId, nomorTandingId: null })));
    if (failed) return void (pairError = failed);
    askPairAll = false;
    onShowToast(t("Semua nomor tanding dipasangkan ulang"));
  }
  async function usualOrder() {
    manual = false;
    dirty = true;
    const failed = await onHost(load, "class-");
    onShowToast(failed ? t("Urutan belum diubah. {failed}", { failed }) : t("Nomor tanding diurutkan lagi: kata dulu, dari umur termuda"));
  }
  async function discard() {
    dirty = false;
    await onHost(load, "class-");
  }

  // ---- Merging and splitting: done at once, "Batalkan" puts everything back ----
  let mixTurn = 0;
  /** Gives back what went wrong, or nothing. */
  async function changeMix(next: FestivalMixGroupData[], said: () => string): Promise<string> {
    if (!data || working) return t("Tunggu sebentar, perubahan sebelumnya masih diproses.");
    const [event, groups, state] = [eventId, mixGroups, rosterState(data, manual)];
    const write = async (g: FestivalMixGroupData[]) => {
      await invoke("save_festival_mix_groups", { eventId: event, mixGroups: g });
      if (event === eventId) mixGroups = g;
      // Classes that come free stay on their tatami, and "Batalkan" gives the same pairs back. The
      // merge itself is done without it, so a failure here does not count as one.
      await invoke("save_festival_roster_state", { eventId: event, rosterState: state }).catch(() => {});
      if (event === eventId) await load();
    };
    const failed = await onHost(() => write(next));
    if (failed) return failed;
    const mine = ++mixTurn;
    const after = JSON.stringify(rosterState(data, manual));
    onShowToast(said(), {
      label: t("Batalkan"),
      run: async () => {
        if (!data || mine !== mixTurn || after !== JSON.stringify(rosterState(data, manual))) return onShowToast(t("Sudah ada perubahan lain, jadi tidak bisa dibatalkan. Pakai tombol Pisahkan."));
        const wrong = await onHost(() => write(groups));
        onShowToast(wrong ? t("Belum dibatalkan. {wrong}", { wrong }) : t("Penggabungan dibatalkan"));
      },
    });
    return "";
  }
  const tatamiOf = (id: number) => {
    const s = data?.sections.find((s) => s.categories.some((c) => c.id === id || c.mixed_from.some((m) => m.id === id)));
    return s && data!.sections.length > 1 ? t(", Tatami {number}", { number: s.tatami_number }) : "";
  };
  async function merge(unit: MixUnit, others: MixUnit[]) {
    const all = [unit, ...others];
    const failed = await changeMix(joinUnits(mixGroups, all, mixName(all)), () => t("{a} digabung dengan {b}{where}", { a: shortName(unit.nama), b: others.map((u) => shortName(u.nama)).join(" + "), where: tatamiOf(unit.id) }));
    if (!failed && filter.alone && lonely.length === 0) {
      filter.alone = false;
      await tick();
    }
    // It plays in the place of the biggest class, which can be on another tatami.
    const card = units.find((u) => u.classes.some((c) => c.id === unit.id));
    if (!failed && card) spotlight(list?.querySelector<HTMLElement>(`[data-card="class-${card.id}"]`));
    return failed;
  }
  const mergeAll = (mixes: MixUnit[][]) =>
    changeMix(mixes.reduce((all, m) => joinUnits(all, m, mixName(m)), mixGroups), () => t("{n} saran digabungkan", { n: mixes.length }));
  async function split(c: FestivalCategory, id: number, name: string) {
    const unit = unitOf(c.id);
    if (!unit) return;
    const failed = await changeMix(takeOut(mixGroups, unit, id), () => (c.mixed_from.length > 2 ? `${shortName(name)} dipisah` : t("{name} dipisah lagi", { name: c.display_name })));
    if (failed) onShowToast(t("Belum dipisah. {failed}", { failed }));
  }
  async function rename() {
    if (!renaming) return;
    const { id, name } = renaming;
    renameError = await onHost(async () => {
      await invoke("save_festival_mix_groups", { eventId, mixGroups: mixGroups.map((g) => (g.primary_category_id === id ? { ...g, bagan_name: fullName(name) } : g)) });
      await load();
    });
    if (!renameError) renaming = null;
  }

  async function openBout(m: FestivalMatch, tatami: number, c: FestivalCategory) {
    try {
      await invoke("open_festival_control_panel", {
        tatami,
        akaNama: m.aka.nama,
        akaUtusan: m.aka.utusan,
        aoNama: m.ao ? m.ao.nama : null,
        aoUtusan: m.ao ? m.ao.utusan : null,
        catName: c.display_name,
        discipline: c.discipline,
      });
      onShowToast(t("Dibuka di Tatami {number}: {name}{note}", { number: tatami, name: m.aka.nama, note: m.ao ? ` lawan ${m.ao.nama}` : "" }));
    } catch (err) {
      onShowToast(t("Partai belum bisa dibuka. {err}", { err: reason(err) }));
    }
  }

</script>

<svelte:window
  onkeydown={(e) => {
    if (e.key === "Escape" && pick && !e.defaultPrevented) pick = null;
  }}
/>

{#snippet warning()}
  <svg class="w-4 h-4 shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M12 9v4m0 4h.01M10.3 3.9L1.8 18a2 2 0 001.7 3h17a2 2 0 001.7-3L13.7 3.9a2 2 0 00-3.4 0z" /></svg>
{/snippet}

{#snippet athlete(a: FestivalAthlete, p: Place, alone: boolean)}
  {@const chosen = pick?.category === p.category && pick.match === p.match && pick.corner === p.corner}
  {@const target = !!pick && pick.category === p.category && !chosen}
  {@const red = p.corner === "aka"}
  <button
    type="button"
    data-card="athlete-{a.id}"
    disabled={alone}
    aria-pressed={chosen}
    aria-label="{a.nama}, {a.utusan}, {red ? t("merah") : t("biru")}{target ? t(". Tukar dengan yang dipilih") : ''}"
    onclick={() => choose(p)}
    class="relative w-full min-w-0 min-h-[52px] pl-4 pr-3 py-1.5 rounded-lg border text-left transition-colors enabled:cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/70 {chosen
      ? 'bg-amber-400/25 border-amber-300'
      : target
        ? 'bg-[#1b1e25] border-amber-300/50 border-dashed enabled:hover:bg-amber-400/15'
        : 'bg-[#1b1e25] border-transparent enabled:hover:bg-[#23262f]'}"
  >
    <span class="absolute left-0 inset-y-2 w-1 rounded-full {red ? 'bg-rose-500' : 'bg-sky-500'}" aria-hidden="true"></span>
    <span class="block truncate text-sm font-bold text-white" title={a.nama}>{a.nama}</span>
    <span class="block truncate text-[13px] text-zinc-400" title="{a.utusan}, {a.perguruan}"><span class="text-zinc-300">{a.utusan}</span>{a.perguruan && a.perguruan !== "-" ? ` · ${a.perguruan}` : ""}</span>
  </button>
{/snippet}

{#snippet card(c: FestivalCategory, tatami: number, first: boolean, last: boolean)}
  {@const clash = c.matches.filter((m) => m.is_clash).length}
  {@const forced = forcedClashes(c)}
  <article data-card="class-{c.id}" data-from="" aria-label={c.display_name} class="relative rounded-2xl bg-[#14161b] border border-white/[0.09] p-3.5">
    <div class="flex flex-wrap items-center gap-x-3 gap-y-2">
      <div class="flex-1 min-w-64">
        <div class="flex flex-wrap items-center gap-x-3 gap-y-1.5">
          <h4 class="text-[15px] font-bold text-white leading-snug">{c.display_name}</h4>
          {#if c.atlet_count === 1}
            <button type="button" disabled={working} onclick={() => (pickFor = unitOf(c.id) ?? null)} aria-label={t("Gabungkan {name}", { name: c.display_name })} class="h-8 px-3 rounded-lg text-[13px] font-bold bg-amber-500/15 enabled:hover:bg-amber-500/30 text-amber-200 border border-amber-500/40 whitespace-nowrap transition-colors enabled:cursor-pointer disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-amber-300/60">{t("Gabungkan")}</button>
          {/if}
        </div>
        <p class="pt-0.5 text-sm text-zinc-400 tabular-nums">
          <span class={c.discipline === "kata" ? "text-purple-300" : "text-sky-300"}>{c.discipline === "kata" ? t("Kata") : t("Kumite")}</span>
          · {t("{n} atlet", { n: c.atlet_count })} · {t("{n} partai", { n: c.match_count })}
        </p>
        {#if clash > 0 && clash <= forced.bouts}
          <p class="pt-1 text-sm text-rose-200">{t("{a} dari {b} atlet dari {team}, jadi {n} partai tetap sekontingen", { a: forced.athletes, b: c.atlet_count, team: forced.contingent, n: clash })}</p>
        {/if}
      </div>
      <div class="flex items-center gap-1.5 shrink-0" inert={working}>
        {#if clash > forced.bouts}
          <button type="button" onclick={() => pairAgain(c)} class="h-9 px-3.5 rounded-xl text-sm font-bold bg-rose-500/15 hover:bg-rose-500/25 text-rose-200 border border-rose-500/40 transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-rose-300/60">{t("Pasangkan ulang")}</button>
        {/if}
        {#if scheduled}
          {@const slot = slots.get(c.id)}
          <button type="button" onclick={() => onOpenSchedule?.()} title={t("Atur di Jadwal")} aria-label={t("{name}: {when}. Atur di Jadwal", { name: c.display_name, when: slot ? `${slot.day}, ${slot.time}` : t("belum dijadwalkan") })} class="h-9 px-3 rounded-xl text-sm font-semibold tabular-nums flex items-center gap-2 border transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/50 {slot ? 'text-zinc-200 bg-white/[0.04] hover:bg-white/[0.1] hover:text-white border-white/[0.1]' : 'text-amber-200 bg-amber-500/10 hover:bg-amber-500/20 border-amber-500/40'}">
            <svg class="w-4 h-4 shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M8 3v3m8-3v3M4 9h16M6 5h12a2 2 0 012 2v11a2 2 0 01-2 2H6a2 2 0 01-2-2V7a2 2 0 012-2z" /></svg>
            {slot ? `${slot.day} · ${slot.time}` : t("Belum dijadwalkan")}
          </button>
        {:else if data && data.sections.length > 1}
          <select
            aria-label={t("Tatami untuk {name}", { name: c.display_name })}
            value={c.tatami_id}
            onchange={(e) => toTatami(c, Number(e.currentTarget.value))}
            class="h-9 pl-3 pr-2 rounded-xl bg-white/[0.04] hover:bg-white/[0.08] border border-white/[0.1] text-sm font-semibold text-zinc-200 outline-none focus-visible:border-white transition-colors cursor-pointer [&>option]:bg-[#1b1e25]"
          >
            {#each data.sections as s (s.tatami_id)}<option value={s.tatami_id}>{t("Tatami {number}", { number: s.tatami_number })}</option>{/each}
          </select>
        {/if}
        {#if !scheduled}{#each [[-1, t("Naikkan"), "M5 15l7-7 7 7", first], [1, t("Turunkan"), "M19 9l-7 7-7-7", last]] as const as [by, label, d, off] (by)}
          <button type="button" disabled={off} onclick={() => step(c, by)} aria-label="{label} {c.display_name}" title={label} class="w-9 h-9 rounded-xl flex items-center justify-center text-zinc-300 enabled:hover:text-white enabled:hover:bg-white/[0.08] border border-white/[0.1] transition-colors enabled:cursor-pointer disabled:opacity-30 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/50">
            <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" {d} /></svg>
          </button>
        {/each}{/if}
        <MoreMenu
          small
          label={t("Pilihan lain untuk {name}", { name: c.display_name })}
          items={[
            { label: t("Pasangkan ulang"), run: () => void pairAgain(c), off: c.atlet_count < 3 ? t("Atletnya kurang dari tiga") : undefined },
            { label: t("Gabungkan dengan nomor tanding lain"), run: () => (pickFor = unitOf(c.id) ?? null) },
            ...(c.mixed_from.length > 0 ? [{ label: t("Ganti nama gabungan"), run: () => ((renameError = ""), (renaming = { id: c.id, name: c.display_name })) }] : []),
          ]}
        />
      </div>
    </div>

    {#if c.mixed_from.length > 0}
      <ul class="mt-3 rounded-xl border border-white/[0.09] divide-y divide-white/[0.07]" aria-label={t("Gabungan dari")}>
        {#each c.mixed_from as m, i (m.id)}
          <li class="min-h-11 pl-4 pr-1.5 py-1 flex items-center gap-4 text-sm">
            <span class="flex-1 min-w-0 text-zinc-200">{shortName(m.nama)}</span>
            <span class="tabular-nums text-zinc-400">{t("{n} atlet", { n: m.atlet_count })}</span>
            <span class="w-[86px] flex justify-end">
              {#if c.mixed_from.length > 2 || i === 0}
                <button type="button" disabled={working} onclick={() => split(c, m.id, m.nama)} aria-label={t("Pisahkan {name}", { name: c.mixed_from.length > 2 ? shortName(m.nama) : c.display_name })} class="h-9 px-3 rounded-lg text-sm font-semibold text-zinc-200 bg-[#1b1e25] enabled:hover:text-white enabled:hover:bg-[#2b2f39] border border-white/[0.12] transition-colors enabled:cursor-pointer {c.mixed_from.length === 2 ? 'translate-y-1/2' : ''} focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/50">{t("Pisahkan")}</button>
              {/if}
            </span>
          </li>
        {/each}
      </ul>
    {/if}

    {#if c.matches.length > 0}
      <ol class="pt-3 space-y-1.5">
        {#each c.matches as m (m.match_num)}
          <li data-clash={m.is_clash ? "" : undefined} class="grid grid-cols-[2rem_minmax(0,1fr)_2.25rem_minmax(0,1fr)_7.5rem_2.25rem] items-center gap-2 rounded-xl {m.is_clash ? 'bg-rose-500/10' : ''}">
            <span class="text-center text-sm font-semibold text-zinc-400 tabular-nums">{m.match_num}</span>
            {@render athlete(m.aka, { category: c.id, match: m.match_num, corner: "aka" }, c.atlet_count < 2)}
            {#if m.ao}
              <button type="button" onclick={() => corners(c, m)} aria-label={t("Tukar merah dan biru di partai {no}", { no: m.match_num })} title={t("Tukar merah dan biru")} class="w-9 h-9 rounded-lg flex items-center justify-center text-zinc-400 hover:text-white hover:bg-white/[0.08] transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/50">
                <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M8 7h12m0 0l-4-4m4 4l-4 4M16 17H4m0 0l4 4m-4-4l4-4" /></svg>
              </button>
              {@render athlete(m.ao, { category: c.id, match: m.match_num, corner: "ao" }, false)}
            {:else}
              <span></span>
              <span class="min-h-[52px] flex items-center pl-4 rounded-lg border border-dashed border-white/[0.12] text-sm text-zinc-400">{t("Tanpa lawan")}</span>
            {/if}
            <span class="flex justify-center text-center">
              {#if m.is_clash}<span in:pop class="text-[13px] font-semibold text-rose-300 leading-tight">{t("Sekontingen")}</span>{/if}
            </span>
            <button type="button" onclick={() => openBout(m, tatami, c)} aria-label={t("Mulai partai {no}", { no: m.match_num })} title={t("Mulai partai ini")} class="w-9 h-9 rounded-lg flex items-center justify-center text-zinc-300 hover:text-black hover:bg-white transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/60">
              <svg class="w-4 h-4" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M8 5.5v13a1 1 0 001.5.86l10.5-6.5a1 1 0 000-1.72L9.5 4.64A1 1 0 008 5.5z" /></svg>
            </button>
          </li>
        {/each}
      </ol>
    {/if}
  </article>
{/snippet}

<div class="h-full flex flex-col px-6 pt-5 pb-0 select-none bg-[#14161b] text-zinc-200 overflow-hidden relative {printing !== null ? 'hidden' : ''} print:hidden">
  <div class="flex flex-wrap items-center justify-between gap-x-4 gap-y-3 pb-3 shrink-0">
    <div class="flex flex-wrap items-center gap-x-4 gap-y-1 text-sm min-h-10">
      {#if data && classes.length > 0}
        <span class="text-zinc-300 tabular-nums"><strong class="text-white">{classes.length}</strong> {t("nomor tanding")}</span>
        <span class="text-zinc-300 tabular-nums"><strong class="text-white">{data.total_athletes}</strong> {t("atlet")}</span>
        <span class="text-zinc-300 tabular-nums"><strong class="text-white">{data.total_matches}</strong> {t("partai")}</span>
        {#if lonely.length > 0}
          <button type="button" in:pop aria-pressed={!!filter.alone} title={filter.alone ? t("Tampilkan semua nomor tanding") : t("Tampilkan yang ini saja")} onclick={() => (filter = { tatami: "all", discipline: "all", search: "", alone: !filter.alone })} class="inline-flex items-center gap-1.5 h-9 px-2.5 -mx-1 rounded-lg {filter.alone ? 'bg-amber-400 text-black' : 'text-amber-300 hover:bg-amber-500/10'} transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-amber-300/60">
            {@render warning()}<strong class="tabular-nums">{lonely.length}</strong> {t("nomor tanding tanpa lawan", { n: lonely.length })}
          </button>
        {/if}
        {#if data.total_clashes > 0}
          <button type="button" in:pop onclick={showClash} class="inline-flex items-center gap-1.5 h-9 px-2.5 -mx-1 rounded-lg text-rose-300 hover:bg-rose-500/10 transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-rose-300/60">
            {@render warning()}<strong class="tabular-nums">{data.total_clashes}</strong> {t("partai sekontingen", { n: data.total_clashes })}
          </button>
        {/if}
      {/if}
    </div>

    <div class="ml-auto flex items-center gap-2 shrink-0 transition-opacity {data ? '' : 'opacity-40'} {loadError || (data && classes.length === 0) ? 'invisible' : ''}" inert={!data || classes.length === 0 || working}>
      <button type="button" onclick={() => (printing = "all")} class="reveal bg-white/[0.04] hover:bg-white/[0.12] text-zinc-200 hover:text-white border-white/[0.1]" aria-label={t("Cetak roster")}>
        <svg class="w-[18px] h-[18px] shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M7 8V3h10v5M7 17H4v-7a2 2 0 012-2h12a2 2 0 012 2v7h-3M7 14h10v7H7z" /></svg>
        <span class="reveal-label"><span>{t("Cetak roster")}</span></span>
      </button>
      <MoreMenu
        items={[
          { label: t("Pasangkan ulang semuanya"), run: () => ((pairError = ""), (askPairAll = true)) },
          { label: t("Urutkan otomatis"), run: () => void usualOrder(), off: scheduled ? t("Urutannya ikut Jadwal") : manual ? undefined : t("Urutannya masih otomatis") },
          ...(onOpenSchedule ? [{ label: t("Atur tatami di Jadwal"), run: onOpenSchedule }] : []),
          { label: t("Buang perubahan"), run: () => void discard(), danger: true, off: dirty ? undefined : t("Semua sudah tersimpan") },
        ]}
      />
      {#if suggested.length > 0}
        <button type="button" in:pop onclick={() => (suggesting = true)} class="h-10 px-4 rounded-xl border border-amber-500/40 bg-amber-500/15 hover:bg-amber-500/25 text-amber-200 text-sm font-bold flex items-center gap-2 transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-amber-300/60">
          {t("Gabungkan saran")}
          <span class="min-w-5 h-5 px-1.5 rounded-full bg-amber-400 text-black text-xs font-black tabular-nums flex items-center justify-center">{suggested.length}</span>
        </button>
      {/if}
      <button
        type="button"
        onclick={async () => (await save()) && onShowToast(t("Roster festival tersimpan"))}
        disabled={saving || !dirty}
        class="h-10 min-w-[154px] px-3.5 rounded-xl text-sm font-bold flex items-center justify-center transition-colors cursor-pointer disabled:cursor-default focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/60 {dirty || saving ? 'bg-white text-black hover:bg-zinc-200 shadow-md' : 'bg-emerald-500/10 text-emerald-300'} {saving ? 'working' : ''}"
      >
        {#key saving ? "saving" : dirty}
          <span in:pop class="flex items-center gap-1.5 whitespace-nowrap">
            {#if saving}
              {t("Menyimpan…")}
            {:else if dirty}
              {t("Simpan perubahan")}
            {:else}
              <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M5 13l4 4L19 7" /></svg>
              {t("Tersimpan")}
            {/if}
          </span>
        {/key}
      </button>
    </div>
  </div>

  {#if data && classes.length > 0}
    <div class="flex flex-wrap items-center gap-2.5 pb-4 shrink-0">
      {#if data.sections.length > 1}
        <Segmented
          label={t("Tatami")}
          value={filter.tatami}
          onpick={(v) => (filter.tatami = v)}
          options={[{ value: "all", label: t("Semua tatami") }, ...data.sections.map((s) => ({ value: s.tatami_id, label: String(s.tatami_number), count: undefined }))]}
        />
      {/if}
      <Segmented label={t("Jenis")} value={filter.discipline} onpick={(v) => (filter.discipline = v)} options={[{ value: "all", label: t("Semua") }, { value: "kata", label: t("Kata") }, { value: "kumite", label: t("Kumite") }]} />
      <div class="relative flex-1 min-w-52">
        <svg class="w-4 h-4 absolute left-3.5 top-1/2 -translate-y-1/2 text-zinc-400 pointer-events-none" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M21 21l-4.35-4.35M17 11a6 6 0 11-12 0 6 6 0 0112 0z" /></svg>
        <input type="search" bind:value={filter.search} placeholder={t("Cari nomor tanding, atlet, atau kontingen")} aria-label={t("Cari nomor tanding, atlet, atau kontingen")} class="{FIELD} pl-10" />
      </div>
    </div>
  {/if}

  <div class="flex-1 min-h-0 relative">
    {#if loadError}
      <div class="h-full flex flex-col items-center justify-center gap-4 text-center" role="alert">
        <p class="text-lg font-bold text-white">{t("Roster festival belum bisa dibuka")}</p>
        <p class="text-sm text-rose-200 max-w-md select-text">{loadError}</p>
        <button type="button" onclick={() => ((loadError = ""), load())} class={PRIMARY}>{t("Coba lagi")}</button>
      </div>
    {:else if !data}
      <div out:bonesOut class="bones absolute inset-0 z-10" role="status">
        <span class="sr-only">{t("Memuat roster festival")}</span>
        <div class="space-y-3" aria-hidden="true">
          <div class="flex gap-3 pb-1"><div class="bone h-11 w-72 rounded-xl"></div><div class="bone h-11 w-56 rounded-xl"></div><div class="bone h-11 flex-1 rounded-xl"></div></div>
          <div class="bone h-7 w-28"></div>
          {#each [3, 2] as rows, i (i)}
            <div class="rounded-2xl border border-white/[0.09] p-3.5 space-y-2">
              <div class="flex justify-between pb-2"><div class="bone h-10 w-80"></div><div class="bone h-9 w-56 rounded-xl"></div></div>
              {#each { length: rows } as _, k (k)}<div class="grid grid-cols-2 gap-14 pl-10 pr-40"><div class="bone h-[52px] rounded-lg"></div><div class="bone h-[52px] rounded-lg"></div></div>{/each}
            </div>
          {/each}
        </div>
      </div>
    {:else if classes.length === 0}
      <div class="h-full flex flex-col items-center justify-center gap-4 text-center">
        <p class="text-lg font-bold text-white max-w-md">{t("Belum ada nomor tanding yang namanya memuat kata FESTIVAL")}</p>
        {#if onOpenCategories}<button type="button" onclick={onOpenCategories} class={PRIMARY}>{t("Buka nomor tanding")}</button>{/if}
      </div>
    {:else if sections.length === 0}
      <div class="h-full flex flex-col items-center justify-center gap-4 text-center">
        <p class="text-lg font-bold text-white">{filter.search.trim() ? t("Tidak ada \"{query}\" di sini", { query: filter.search.trim() }) : filter.alone ? t("Semua nomor tanding sudah punya lawan") : t("Belum ada nomor tanding di sini")}</p>
        <button type="button" onclick={() => (filter = { tatami: "all", discipline: "all", search: "" })} class={SECONDARY}>{t("Tampilkan semua")}</button>
      </div>
    {:else}
      <div bind:this={list} class="h-full overflow-y-auto -mx-6 px-6 pb-24" aria-busy={working}>
        <div class="space-y-8" use:dealChildren={`${filter.tatami}|${filter.discipline}|${!!filter.alone}`}>
          {#each sections as s (s.section.tatami_id)}
            <section aria-labelledby="fest-tatami-{s.section.tatami_id}">
              <div class="flex items-center gap-4 pb-3">
                <h3 id="fest-tatami-{s.section.tatami_id}" class="text-xl font-black text-white tracking-tight">{t("Tatami {number}", { number: s.section.tatami_number })}</h3>
                <span class="text-sm text-zinc-400 tabular-nums">{t("{n} nomor tanding", { n: s.categories.length })} · {t("{n} atlet", { n: s.categories.reduce((x, c) => x + c.atlet_count, 0) })} · {t("{n} partai", { n: s.categories.reduce((x, c) => x + c.match_count, 0) })}</span>
              </div>
              <div class="space-y-3">
                {#each s.categories as c, i (c.id)}{@render card(c, s.section.tatami_number, i === 0, i === s.categories.length - 1)}{/each}
              </div>
            </section>
          {/each}
        </div>
      </div>
      {#if picked}
        <div in:pop out:popOut class="absolute bottom-5 inset-x-0 z-20 mx-auto w-fit max-w-full pl-5 pr-2 py-2 rounded-2xl bg-amber-300 text-black shadow-2xl flex items-center gap-4 text-sm" role="status">
          <span class="min-w-0"><b>{picked.nama}</b> {t("dipilih. Klik atlet lain di nomor tanding ini untuk menukar.")}</span>
          <button type="button" onclick={() => (pick = null)} class="h-9 px-3.5 rounded-xl bg-black/15 hover:bg-black/25 font-bold transition-colors cursor-pointer shrink-0 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-black/60">{t("Batal")}</button>
        </div>
      {/if}
    {/if}
  </div>
</div>

{#if printing !== null && data}
  <FestivalRosterPrint {data} bind:tatamiId={() => printing ?? "all", (v) => (printing = v)} onclose={() => (printing = null)} />
{/if}

{#if pickFor}
  {@const unit = pickFor}
  <FestivalPickPartner {unit} {units} {suggested} merge={(others) => merge(unit, others)} onclose={() => (pickFor = null)} />
{/if}

{#if suggesting}
  <FestivalSuggestions {suggested} merge={mergeAll} onclose={() => (suggesting = false)} />
{/if}

{#if renaming}
  <Dialog title={t("Ganti nama gabungan")} submit={t("Simpan")} busy={working} error={renameError} disabled={!renaming.name.trim()} onclose={() => (renaming = null)} onsubmit={rename}>
    <label class="block">
      <span class={LABEL}>{t("Nama")}</span>
      <input data-first type="text" bind:value={renaming.name} maxlength="180" class="{FIELD} uppercase" />
    </label>
  </Dialog>
{/if}

{#if askPairAll}
  <Dialog title={t("Pasangkan ulang semua nomor tanding?")} submit={t("Pasangkan ulang")} submitting={t("Memasangkan…")} busy={working} error={pairError} onclose={() => (askPairAll = false)} onsubmit={pairAll}>
    <p class="text-sm text-zinc-200 leading-relaxed">{t("Pasangan di {n} nomor tanding disusun ulang supaya atlet satu kontingen sebisa mungkin tidak bertemu. Pasangan yang kamu tukar sendiri ikut berubah.", { n: classes.length })}</p>
  </Dialog>
{/if}
