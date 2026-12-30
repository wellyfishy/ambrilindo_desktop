<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import { onMount } from "svelte";
  import { invoke } from "$lib/api_client";
  import { canon } from "$lib/category_name";
  import { eventData, onePerRow, reason } from "$lib/eventData.svelte";
  import { subscribeBracketUpdates } from "$lib/liveSync";
  import { onMasterData } from "$lib/masterData";
  import { pop } from "$lib/motion";
  import type { ActiveChannel, EnrichedNomorTanding } from "$lib/types";
  import AthleteCount from "./AthleteCount.svelte";
  import DeleteDialog from "./DeleteDialog.svelte";
  import Dialog, { FIELD, LABEL } from "./Dialog.svelte";
  import ListPage, { PRIMARY, SECONDARY, type ListTab } from "./ListPage.svelte";
  import RowActions from "./RowActions.svelte";

  interface Props {
    eventId: number;
    onNavigate: (channel: ActiveChannel) => void;
    /** Opens the drawing dialog, with this category chosen. */
    onDraw: (kind: "bagan" | "festival" | "bob", categoryId?: number) => void;
    /** Brackets disappeared together with a category. */
    onBagansChanged: () => void;
    onShowToast: (msg: string) => void;
  }

  let { eventId, onNavigate, onDraw, onBagansChanged, onShowToast }: Props = $props();

  const list = eventData<EnrichedNomorTanding[]>(
    () => eventId,
    [],
    async (id) => (await invoke<EnrichedNomorTanding[]>("get_enriched_categories", { eventId: id })) ?? [],
    (msg) => onShowToast(msg),
  );
  onMount(() => {
    const stops = [subscribeBracketUpdates(list.reload), onMasterData(null, list.reload)];
    return () => stops.forEach((stop) => stop());
  });

  // What is shown
  type Tab = "all" | "undrawn" | "drawn" | "vr";
  type Kind = "all" | "kata" | "kumite" | "prestasi" | "festival" | "bob";
  type Gender = "all" | "putra" | "putri" | "campuran";
  let tab = $state<Tab>("all");
  let search = $state("");
  let kind = $state<Kind>("all");
  let gender = $state<Gender>("all");
  let page = $state<{ reveal: (id: number) => void } | null>(null);

  const upper = (c: EnrichedNomorTanding) => (c.nama_nomor_tanding ?? "").toUpperCase();
  const read = (c: EnrichedNomorTanding) => canon(c.nama_nomor_tanding);
  const nameOf = (c: EnrichedNomorTanding) => c.nama_nomor_tanding || t("Nomor tanding #{id}", { id: c.id });
  /** Video review exists only for kumite. */
  const isKata = (name: string) => name.toUpperCase().includes("KATA");
  const isFestival = (c: EnrichedNomorTanding) => upper(c).includes("FESTIVAL");
  const drawn = (c: EnrichedNomorTanding) => (c.bagan_count || 0) > 0;

  const inTab: Record<Tab, (c: EnrichedNomorTanding) => boolean> = {
    all: () => true,
    undrawn: (c) => !drawn(c),
    drawn,
    vr: (c) => c.has_vr && !isKata(upper(c)),
  };
  const ofKind: Record<Kind, (c: EnrichedNomorTanding) => boolean> = {
    all: () => true,
    kata: (c) => isKata(upper(c)),
    kumite: (c) => upper(c).includes("KUMITE"),
    prestasi: (c) => !isFestival(c) && !c.is_bob,
    festival: isFestival,
    bob: (c) => c.is_bob,
  };
  const ofGender: Record<Gender, (c: EnrichedNomorTanding) => boolean> = {
    all: () => true,
    putra: (c) => read(c).includes("PUTRA") && !read(c).includes("PUTRI"),
    putri: (c) => read(c).includes("PUTRI"),
    campuran: (c) => upper(c).includes("MIX") || read(c).includes("CAMPURAN"),
  };

  const count = (key: Tab) => list.value.filter(inTab[key]).length;
  let tabs = $derived<ListTab<Tab>[]>([
    { key: "all", label: t("Semua"), count: list.value.length },
    { key: "undrawn", label: t("Belum drawing"), count: count("undrawn"), warn: count("undrawn") > 0 },
    { key: "drawn", label: t("Sudah drawing"), count: count("drawn") },
    { key: "vr", label: t("Pakai video review"), count: count("vr") },
  ]);
  let rows = $derived.by(() => {
    const words = search.trim().toUpperCase().split(/\s+/);
    return list.value.filter((c) => inTab[tab](c) && ofKind[kind](c) && ofGender[gender](c) && words.every((w) => upper(c).includes(w)));
  });

  const perRow = onePerRow();
  /** The switch answers at once; it goes back when saving fails. */
  async function toggleVr(c: EnrichedNomorTanding) {
    const next = !c.has_vr;
    const set = (value: boolean) => (list.value = list.value.map((x) => (x.id === c.id ? { ...x, has_vr: value } : x)));
    set(next);
    try {
      await invoke("toggle_category_vr", { categoryId: c.id, hasVr: next });
    } catch (err) {
      set(!next);
      onShowToast(t("Video review belum tersimpan: {err}", { err: reason(err) }));
    }
  }

  // Add and edit
  const PARTS = $derived(["TOURNAMENT", "FESTIVAL", t("KATA PERORANGAN"), t("KATA BEREGU"), "KUMITE", t("PUTRA"), t("PUTRI"), "MIX"]);
  let form = $state<{ id: number | null; name: string; bob: boolean; vr: boolean } | null>(null);
  let formError = $state("");
  let isSaving = $state(false);
  let nameField = $state<HTMLInputElement | null>(null);

  function openForm(c?: EnrichedNomorTanding) {
    formError = "";
    form = { id: c?.id ?? null, name: c?.nama_nomor_tanding ?? "", bob: c?.is_bob ?? false, vr: c?.has_vr ?? false };
  }

  function addPart(part: string) {
    if (!form) return;
    const name = form.name.trim();
    if (!` ${name.toUpperCase()} `.includes(` ${part} `)) form.name = name ? `${name} - ${part}` : part;
    formError = "";
    nameField?.focus();
  }

  async function save() {
    if (!form || isSaving) return;
    const { id, bob, vr } = form;
    const name = form.name.trim().toUpperCase();
    if (!name) {
      formError = t("Isi nama nomor tandingnya dulu.");
      nameField?.focus();
      return;
    }
    isSaving = true;
    formError = "";
    try {
      const saved = await invoke<EnrichedNomorTanding>(id ? "update_category" : "create_category", {
        input: { id, event_id: eventId, nama_nomor_tanding: name, is_bob: bob, has_vr: vr && !isKata(name) },
      });
      await list.reload();
      onShowToast(id ? `${name} disimpan.` : `${name} ditambahkan.`);
      form = null;
      page?.reveal(saved?.id ?? id ?? 0);
    } catch (err) {
      formError = reason(err);
    } finally {
      isSaving = false;
    }
  }

  // Delete
  let toDelete = $state<EnrichedNomorTanding | null>(null);
  let deleteError = $state("");
  let isDeleting = $state(false);

  async function confirmDelete() {
    if (!toDelete) return;
    const gone = toDelete;
    isDeleting = true;
    deleteError = "";
    try {
      await invoke("delete_category", { categoryId: gone.id });
      toDelete = null;
      list.value = list.value.filter((c) => c.id !== gone.id);
      if (drawn(gone)) onBagansChanged();
      onShowToast(`${nameOf(gone)} dihapus.`);
    } catch (err) {
      deleteError = reason(err);
    } finally {
      isDeleting = false;
    }
  }
</script>

{#snippet option(label: string, on: boolean, toggle: () => void, off = "")}
  <button
    type="button"
    role="switch"
    aria-checked={on && !off}
    disabled={!!off}
    onclick={toggle}
    class="h-12 px-3.5 rounded-xl border flex items-center gap-3 text-sm font-semibold text-left transition-colors cursor-pointer disabled:cursor-not-allowed disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/50 {on && !off
      ? 'bg-white/[0.1] border-white/70 text-white'
      : 'bg-[#111215] border-white/[0.1] text-zinc-300 enabled:hover:border-white/30'}"
  >
    <span class="w-5 h-5 shrink-0 rounded-md border flex items-center justify-center {on && !off ? 'bg-white border-white text-black' : 'border-white/30'}">
      {#if on && !off}<svg in:pop class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="3.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M5 13l4 4L19 7" /></svg>{/if}
    </span>
    {off || label}
  </button>
{/snippet}

<ListPage
  bind:this={page}
  noun={t("nomor tanding")}
  total={list.value.length}
  {rows}
  loaded={list.loaded}
  error={list.error}
  onretry={list.start}
  {tabs}
  bind:tab
  bind:search
  searchHint={t("Cari umur, berat, atau jenis")}
  view="{kind}|{gender}"
  filtered={kind !== "all" || gender !== "all"}
  onreset={() => {
    kind = "all";
    gender = "all";
  }}
  columns={[
    { label: t("Nomor tanding", { ctx: "satu" }), second: true },
    { label: t("Peserta"), width: "w-28 xl:w-36" },
    { label: t("Bagan"), width: "w-36 xl:w-60" },
    { label: t("Video review"), width: "w-28 xl:w-32", center: true, button: true },
    { label: t("Tombol"), width: "w-28", silent: true },
  ]}
  icon="M10 6h11M10 12h11M10 18h11M4 6h1M4 12h1M4 18h1"
>
  {#snippet actions()}
    <button type="button" onclick={() => onDraw("bagan")} class={SECONDARY}>
      <svg class="w-4 h-4 text-amber-300" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M4 5h5v5h5M4 15h5v-5M14 10h6M4 19h5" /></svg>
      {t("Drawing")}
    </button>
    <button type="button" onclick={() => openForm()} class={PRIMARY}>
      <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M12 5v14M5 12h14" /></svg>
      {t("Tambah nomor tanding")}
    </button>
  {/snippet}

  {#snippet filters()}
    <select bind:value={kind} aria-label={t("Jenis")} class="h-10 bg-[#181a20] border border-white/[0.1] text-sm text-zinc-200 rounded-xl px-3 outline-none focus:border-white transition-colors cursor-pointer">
      <option value="all">{t("Semua jenis")}</option>
      <option value="kata">{t("Kata")}</option>
      <option value="kumite">{t("Kumite")}</option>
      <option value="prestasi">{t("Prestasi")}</option>
      <option value="festival">{t("Festival")}</option>
      <option value="bob">{t("Best of the Best")}</option>
    </select>
    <select bind:value={gender} aria-label={t("Putra atau putri")} class="h-10 bg-[#181a20] border border-white/[0.1] text-sm text-zinc-200 rounded-xl px-3 outline-none focus:border-white transition-colors cursor-pointer">
      <option value="all">{t("Putra dan putri")}</option>
      <option value="putra">{t("Putra")}</option>
      <option value="putri">{t("Putri")}</option>
      <option value="campuran">{t("Campuran")}</option>
    </select>
  {/snippet}

  {#snippet row(c)}
    <td class="px-4 py-2">
      <p class="font-semibold text-white leading-snug break-words">{nameOf(c)}</p>
      <p class="text-[13px] text-zinc-400">
        {isKata(upper(c)) ? `${t("Kata ·")} ` : upper(c).includes("KUMITE") ? `${t("Kumite ·")} ` : ""}<span class={isFestival(c) ? "text-amber-300" : c.is_bob ? "text-purple-300" : ""}>{isFestival(c) ? t("Festival") : c.is_bob ? t("Best of the Best") : t("Prestasi")}</span>
      </p>
    </td>
    <td class="px-4 py-2">
      <AthleteCount count={c.athlete_count} onclick={() => onNavigate({ type: "roster", id: "athletes", name: t("Atlet"), filter: { categoryId: c.id } })} />
    </td>
    <td class="px-4 py-2">
      {#if drawn(c)}
        <button
          type="button"
          onclick={() => c.first_bagan_id && onNavigate({ type: "bagan", id: c.first_bagan_id, name: nameOf(c), subtitle: `Bagan #${c.first_bagan_id}` })}
          aria-label={t("Buka bagan {name}", { name: nameOf(c) })}
          class="inline-flex items-center gap-1.5 h-9 px-2.5 -ml-2.5 rounded-lg text-zinc-200 hover:text-white hover:bg-white/[0.08] transition-colors cursor-pointer select-none focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/50"
        >
          <svg class="w-4 h-4 text-emerald-400" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M5 13l4 4L19 7" /></svg>
          <span><b class="tabular-nums font-bold">{c.bagan_count}</b> {t("bagan", { n: c.bagan_count })}</span>
          <svg class="w-3.5 h-3.5 text-zinc-400" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M9 5l7 7-7 7" /></svg>
        </button>
      {:else if c.athlete_count > 0}
        <button
          type="button"
          onclick={() => onDraw(isFestival(c) ? "festival" : c.is_bob ? "bob" : "bagan", c.id)}
          aria-label={t("Drawing {name}", { name: nameOf(c) })}
          class="h-9 px-3.5 rounded-lg text-sm font-bold text-amber-200 bg-amber-500/10 border border-amber-400/40 hover:bg-amber-500/20 hover:text-amber-100 transition-colors cursor-pointer select-none focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-amber-300/60"
        >
          {t("Drawing")}
        </button>
      {:else}
        <span class="text-zinc-400">{t("Belum drawing")}</span>
      {/if}
    </td>
    <td class="px-4 py-2 text-center">
      {#if isKata(upper(c))}
        <span class="text-zinc-400" title={t("Video review hanya untuk kumite")}><span aria-hidden="true">–</span><span class="sr-only">{t("Hanya untuk kumite")}</span></span>
      {:else}
        <button
          type="button"
          role="switch"
          aria-checked={c.has_vr}
          aria-label={t("Video review {name}", { name: nameOf(c) })}
          onclick={() => perRow(c.id, () => toggleVr(c))}
          class="h-9 min-w-[72px] px-3 rounded-lg text-[13px] font-semibold border transition-colors cursor-pointer select-none focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-purple-300/60 {c.has_vr
            ? 'bg-purple-500/20 text-purple-100 border-purple-400/50 hover:bg-purple-500/30'
            : 'text-zinc-400 border-white/[0.1] hover:text-white hover:bg-white/[0.06]'}"
        >
          {#key c.has_vr}<span in:pop class="inline-block">{c.has_vr ? t("Aktif") : t("Mati")}</span>{/key}
        </button>
      {/if}
    </td>
    <td class="px-4 py-2"><RowActions name={nameOf(c)} onedit={() => openForm(c)} ondelete={() => ((deleteError = ""), (toDelete = c))} /></td>
  {/snippet}

  {#snippet empty()}
    <button type="button" onclick={() => openForm()} class={PRIMARY}>{t("Tambah nomor tanding")}</button>
  {/snippet}
</ListPage>

{#if form}
  <Dialog title={form.id ? t("Ubah nomor tanding") : t("Tambah nomor tanding")} submit={t("Simpan")} busy={isSaving} error={formError} width="max-w-xl" onclose={() => (form = null)} onsubmit={save}>
    <label for="category-name" class={LABEL}>{t("Nama")}</label>
    <input data-first bind:this={nameField} id="category-name" type="text" bind:value={form.name} oninput={() => (formError = "")} placeholder={t("Contoh: TOURNAMENT KADET - KUMITE -47 KG PUTRI")} autocomplete="off" class="{FIELD} font-semibold uppercase placeholder:normal-case placeholder:font-normal" />
    <div class="mt-2.5 flex flex-wrap gap-1.5" role="group" aria-label={t("Tambahkan ke nama")}>
      {#each PARTS as part (part)}
        <button type="button" onclick={() => addPart(part)} disabled={form.name.toUpperCase().includes(part)} class="h-9 px-3 rounded-lg bg-white/[0.05] hover:bg-white/[0.1] text-zinc-200 hover:text-white border border-white/[0.1] text-[13px] font-semibold transition-colors cursor-pointer disabled:opacity-35 disabled:cursor-default">
          {part}
        </button>
      {/each}
    </div>
    <div class="mt-5 grid grid-cols-2 gap-3">
      {@render option(t("Video review"), form.vr, () => form && (form.vr = !form.vr), isKata(form.name) ? t("Kata tanpa video review") : "")}
      {@render option(t("Best of the Best"), form.bob, () => form && (form.bob = !form.bob))}
    </div>
  </Dialog>
{/if}

{#if toDelete}
  <DeleteDialog
    name={nameOf(toDelete)}
    lost={drawn(toDelete) ? [t("{n} bagan dan semua hasil pertandingannya", { n: toDelete.bagan_count }), t("Tempatnya di Jadwal")] : [t("Tempatnya di Jadwal, kalau sudah ada")]}
    kept={toDelete.athlete_count > 0 ? [t("{n} atletnya tetap ada, tapi belum punya nomor tanding", { n: toDelete.athlete_count })] : []}
    busy={isDeleting}
    error={deleteError}
    onclose={() => (toDelete = null)}
    onconfirm={confirmDelete}
  />
{/if}
