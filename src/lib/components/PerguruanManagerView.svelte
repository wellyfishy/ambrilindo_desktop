<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import { onMount, tick } from "svelte";
  import { invoke } from "$lib/api_client";
  import { eventData, reason } from "$lib/eventData.svelte";
  import { onMasterData } from "$lib/masterData";
  import { PERGURUAN_LOGOS } from "$lib/perguruan_logos";
  import type { EnrichedPerguruanItem, ActiveChannel } from "$lib/types";
  import AthleteCount from "./AthleteCount.svelte";
  import DeleteDialog from "./DeleteDialog.svelte";
  import Dialog, { FIELD, LABEL } from "./Dialog.svelte";
  import ListPage, { PRIMARY, SECONDARY, type ListTab } from "./ListPage.svelte";
  import RowActions from "./RowActions.svelte";

  interface Props {
    eventId: number;
    onNavigate: (channel: ActiveChannel) => void;
    onShowToast: (msg: string) => void;
  }

  let { eventId, onNavigate, onShowToast }: Props = $props();

  const list = eventData<EnrichedPerguruanItem[]>(
    () => eventId,
    [],
    async (id) => (await invoke<EnrichedPerguruanItem[]>("get_enriched_perguruans", { eventId: id, event_id: id })) ?? [],
    (msg) => onShowToast(msg),
  );
  onMount(() => onMasterData("perguruan_updated", list.reload));

  type Tab = "all" | "has_athletes" | "no_athletes";
  type Sort = "name_asc" | "name_desc" | "athletes_desc" | "athletes_asc";
  let tab = $state<Tab>("all");
  let search = $state("");
  let sort = $state<Sort>("name_asc");
  let page = $state<{ reveal: (id: number) => void } | null>(null);

  const nameOf = (p: EnrichedPerguruanItem) => p.nama_perguruan ?? "";
  const normal = (name: string) => name.trim().toUpperCase();

  let withAthletes = $derived(list.value.filter((p) => p.athlete_count > 0).length);
  let tabs = $derived<ListTab<Tab>[]>([
    { key: "all", label: t("Semua"), count: list.value.length },
    { key: "has_athletes", label: t("Ada atlet"), count: withAthletes },
    { key: "no_athletes", label: t("Belum ada atlet"), count: list.value.length - withAthletes },
  ]);

  let rows = $derived.by(() => {
    const q = search.trim().toLowerCase();
    const found = list.value.filter((p) => (tab === "all" || p.athlete_count > 0 === (tab === "has_athletes")) && nameOf(p).toLowerCase().includes(q));
    const byName = (a: EnrichedPerguruanItem, b: EnrichedPerguruanItem) => nameOf(a).localeCompare(nameOf(b));
    if (sort === "name_asc") return found.sort(byName);
    if (sort === "name_desc") return found.sort((a, b) => byName(b, a));
    const way = sort === "athletes_desc" ? 1 : -1;
    return found.sort((a, b) => way * (b.athlete_count - a.athlete_count) || byName(a, b));
  });

  // Add and edit
  let form = $state<{ id: number | null; name: string; was: string } | null>(null);
  let formError = $state("");
  let isSaving = $state(false);
  let nameField = $state<HTMLInputElement | null>(null);

  function openForm(p?: EnrichedPerguruanItem) {
    formError = "";
    const name = p ? nameOf(p) : "";
    form = { id: p?.id ?? null, name, was: normal(name) };
  }

  async function save(again = false) {
    if (!form || isSaving) return;
    const { id } = form;
    const name = normal(form.name);
    formError = "";
    if (!name) formError = t("Isi nama perguruannya dulu.");
    else if (list.value.some((p) => normal(nameOf(p)) === name && p.id !== id) && name !== form.was) formError = t("{name} sudah ada di daftar.", { name });
    if (formError) {
      nameField?.focus();
      return;
    }
    isSaving = true;
    try {
      const saved = id
        ? await invoke<EnrichedPerguruanItem>("update_perguruan", { id, namaPerguruan: name, nama_perguruan: name })
        : await invoke<EnrichedPerguruanItem>("create_perguruan", { eventId, event_id: eventId, namaPerguruan: name, nama_perguruan: name });
      await list.reload();
      onShowToast(id ? `${name} disimpan.` : `${name} ditambahkan.`);
      if (again) {
        form = { id: null, name: "", was: "" };
        await tick();
        nameField?.focus();
      } else form = null;
      page?.reveal(saved?.id ?? id ?? 0);
    } catch (err) {
      formError = reason(err);
    } finally {
      isSaving = false;
    }
  }

  // The perguruan that are member of FORKI, in one go
  const FORKI = PERGURUAN_LOGOS.filter((p) => p.slug !== "forki").map((p) => normal(p.name));
  let missing = $derived.by(() => {
    const here = new Set(list.value.map((p) => normal(nameOf(p))));
    return list.loaded && !list.error ? FORKI.filter((name) => !here.has(name)) : [];
  });
  let isAddingForki = $state(false);

  async function addForki() {
    if (isAddingForki) return;
    isAddingForki = true;
    const names = missing;
    let added = 0;
    try {
      for (const name of names) {
        await invoke("create_perguruan", { eventId, event_id: eventId, namaPerguruan: name, nama_perguruan: name });
        added++;
      }
      onShowToast(t("{n} perguruan FORKI ditambahkan.", { n: added }));
    } catch (err) {
      onShowToast(t("Baru {a} dari {b} perguruan yang masuk: {err}", { a: added, b: names.length, err: reason(err) }));
    } finally {
      await list.reload();
      isAddingForki = false;
    }
  }

  // Delete
  let toDelete = $state<EnrichedPerguruanItem | null>(null);
  let deleteError = $state("");
  let isDeleting = $state(false);

  async function confirmDelete() {
    if (!toDelete) return;
    const { id } = toDelete;
    const name = nameOf(toDelete);
    isDeleting = true;
    deleteError = "";
    try {
      await invoke("delete_perguruan", { id });
      toDelete = null;
      onShowToast(`${name} dihapus.`);
      await list.reload();
    } catch (err) {
      deleteError = reason(err);
    } finally {
      isDeleting = false;
    }
  }
</script>

{#snippet forkiButton(style: string)}
  <button type="button" onclick={addForki} disabled={isAddingForki} class="{style} {isAddingForki ? 'working !opacity-100' : ''}">
    <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M4 6h9M4 12h9M4 18h5M17 11v8m-4-4h8" /></svg>
    <span class="relative">{isAddingForki ? t("Menambahkan…") : t("Tambah {n} perguruan FORKI", { n: missing.length })}</span>
  </button>
{/snippet}

<ListPage
  bind:this={page}
  noun={t("perguruan", { ctx: "daftar" })}
  total={list.value.length}
  {rows}
  loaded={list.loaded}
  error={list.error}
  onretry={list.start}
  {tabs}
  bind:tab
  bind:search
  searchHint={t("Cari nama perguruan")}
  view={sort}
  columns={[
    { label: t("Perguruan", { ctx: "satu" }) },
    { label: t("Atlet"), width: "w-56" },
    { label: t("Tombol"), width: "w-28", silent: true },
  ]}
  icon="M3 21h18M5 21V8l7-5 7 5v13M9 21v-6h6v6"
>
  {#snippet actions()}
    {#if missing.length > 0 && list.value.length > 0}{@render forkiButton(SECONDARY)}{/if}
    <button type="button" onclick={() => openForm()} class={PRIMARY}>
      <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M12 5v14M5 12h14" /></svg>
      {t("Tambah perguruan")}
    </button>
  {/snippet}

  {#snippet filters()}
    <select bind:value={sort} aria-label={t("Urutkan")} class="h-10 bg-[#181a20] border border-white/[0.1] text-sm text-zinc-200 rounded-xl px-3 outline-none focus:border-white transition-colors cursor-pointer">
      <option value="name_asc">{t("Nama A–Z")}</option>
      <option value="name_desc">{t("Nama Z–A")}</option>
      <option value="athletes_desc">{t("Atlet terbanyak")}</option>
      <option value="athletes_asc">{t("Atlet paling sedikit")}</option>
    </select>
  {/snippet}

  {#snippet row(p)}
    <td class="px-4 py-2 font-semibold text-white break-words">{nameOf(p)}</td>
    <td class="px-4 py-2">
      <AthleteCount count={p.athlete_count} onclick={() => onNavigate({ type: "roster", id: "athletes", name: t("Atlet"), filter: { perguruanId: p.id } })} />
    </td>
    <td class="px-4 py-2"><RowActions name={nameOf(p)} onedit={() => openForm(p)} ondelete={() => ((deleteError = ""), (toDelete = p))} /></td>
  {/snippet}

  {#snippet empty()}
    {@render forkiButton(PRIMARY)}
    <button type="button" onclick={() => openForm()} class={SECONDARY}>{t("Tulis sendiri")}</button>
  {/snippet}
</ListPage>

{#if form}
  <Dialog title={form.id ? t("Ubah perguruan") : t("Tambah perguruan")} submit={t("Simpan")} busy={isSaving} error={formError} onclose={() => (form = null)} onsubmit={() => save()}>
    <label for="perguruan-name" class={LABEL}>{t("Nama perguruan")}</label>
    <input data-first bind:this={nameField} id="perguruan-name" type="text" bind:value={form.name} oninput={() => (formError = "")} placeholder={t("Contoh: INKAI")} autocomplete="off" class="{FIELD} font-semibold uppercase placeholder:normal-case placeholder:font-normal" />
    {#snippet extra()}
      {#if !form?.id}
        <button type="button" onclick={() => save(true)} disabled={isSaving} class={SECONDARY}>{t("Simpan, tambah lagi")}</button>
      {/if}
    {/snippet}
  </Dialog>
{/if}

{#if toDelete}
  <DeleteDialog
    name={nameOf(toDelete)}
    kept={toDelete.athlete_count > 0 ? [t("{n} atletnya tetap ada, tapi tanpa perguruan", { n: toDelete.athlete_count })] : []}
    busy={isDeleting}
    error={deleteError}
    onclose={() => (toDelete = null)}
    onconfirm={confirmDelete}
  />
{/if}
