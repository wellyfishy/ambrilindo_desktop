<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import { onMount, tick } from "svelte";
  import { invoke } from "$lib/api_client";
  import { eventData, reason } from "$lib/eventData.svelte";
  import { onMasterData } from "$lib/masterData";
  import { mediaLogos } from "$lib/mediaLogos.svelte";
  import { pop } from "$lib/motion";
  import { matchContingentLogo, nameKey, photoToWebp } from "$lib/refereeSeats";
  import type { EnrichedUtusanItem, ActiveChannel } from "$lib/types";
  import AthleteCount from "./AthleteCount.svelte";
  import BulkPictureModal, { type PictureOwner } from "./BulkPictureModal.svelte";
  import DeleteDialog from "./DeleteDialog.svelte";
  import Dialog, { FIELD, LABEL } from "./Dialog.svelte";
  import ListPage, { PRIMARY, SECONDARY, type ListTab } from "./ListPage.svelte";
  import PerguruanLogoPickerModal from "./PerguruanLogoPickerModal.svelte";
  import RowActions from "./RowActions.svelte";

  interface Props {
    eventId: number;
    onNavigate: (channel: ActiveChannel) => void;
    onShowToast: (msg: string) => void;
  }

  let { eventId, onNavigate, onShowToast }: Props = $props();

  const logos = mediaLogos();
  const list = eventData<EnrichedUtusanItem[]>(
    () => eventId,
    [],
    async (id) => {
      const rows = (await invoke<EnrichedUtusanItem[]>("get_enriched_contingents", { eventId: id, event_id: id })) ?? [];
      logos.load(rows.map((c) => c.logo));
      return rows;
    },
    (msg) => onShowToast(msg),
  );
  onMount(() => onMasterData("contingent_updated", list.reload));

  type Tab = "all" | "has_athletes" | "no_athletes" | "no_logo";
  type Sort = "name_asc" | "name_desc" | "athletes_desc" | "athletes_asc";
  let tab = $state<Tab>("all");
  let search = $state("");
  let sort = $state<Sort>("name_asc");
  let page = $state<{ reveal: (id: number) => void } | null>(null);

  const nameOf = (c: EnrichedUtusanItem) => c.nama_utusan ?? "";
  const athletesOf = (c: EnrichedUtusanItem) => c.athlete_count || 0;
  const inTab: Record<Tab, (c: EnrichedUtusanItem) => boolean> = {
    all: () => true,
    has_athletes: (c) => athletesOf(c) > 0,
    no_athletes: (c) => athletesOf(c) === 0,
    no_logo: (c) => !c.logo,
  };
  const count = (key: Tab) => list.value.filter(inTab[key]).length;
  let tabs = $derived<ListTab<Tab>[]>([
    { key: "all", label: t("Semua"), count: list.value.length },
    { key: "has_athletes", label: t("Ada atlet"), count: count("has_athletes") },
    { key: "no_athletes", label: t("Belum ada atlet"), count: count("no_athletes") },
    { key: "no_logo", label: t("Belum ada logo"), count: count("no_logo"), warn: count("no_logo") > 0 },
  ]);

  let rows = $derived.by(() => {
    const q = search.trim().toLowerCase();
    const found = list.value.filter((c) => inTab[tab](c) && nameOf(c).toLowerCase().includes(q));
    const byName = (a: EnrichedUtusanItem, b: EnrichedUtusanItem) => nameOf(a).localeCompare(nameOf(b));
    if (sort === "name_asc") return found.sort(byName);
    if (sort === "name_desc") return found.sort((a, b) => byName(b, a));
    const way = sort === "athletes_desc" ? 1 : -1;
    return found.sort((a, b) => way * (athletesOf(b) - athletesOf(a)) || byName(a, b));
  });

  // Add and edit
  type Form = { id: number | null; name: string; logo: string | null; file: { name: string; data: string } | null };
  let form = $state<Form | null>(null);
  let formError = $state("");
  let isSaving = $state(false);
  let nameField = $state<HTMLInputElement | null>(null);
  let pickingLogo = $state(false);
  let isBulkOpen = $state(false);
  let preview = $derived(form?.file?.data ?? logos.url(form?.logo));

  function openForm(c?: EnrichedUtusanItem) {
    formError = "";
    form = { id: c?.id ?? null, name: c ? nameOf(c) : "", logo: c?.logo ?? null, file: null };
  }

  function chooseFile(e: Event & { currentTarget: HTMLInputElement }) {
    const file = e.currentTarget.files?.[0];
    e.currentTarget.value = "";
    if (!file) return;
    const reader = new FileReader();
    reader.onload = () => {
      if (form) form.file = { name: file.name, data: String(reader.result) };
    };
    reader.onerror = () => (formError = t("Gambar itu tidak bisa dibaca. Coba gambar lain."));
    reader.readAsDataURL(file);
  }

  async function save(again = false) {
    if (!form || isSaving) return;
    const { id, file } = form;
    const name = form.name.trim().toUpperCase();
    if (!name) {
      formError = t("Isi nama kontingennya dulu.");
      nameField?.focus();
      return;
    }
    isSaving = true;
    formError = "";
    try {
      let logo = form.logo;
      if (file) {
        const base64 = file.data.split(",")[1] || file.data;
        logo = await invoke<string>("save_contingent_logo", { fileName: file.name, file_name: file.name, base64Data: base64, base64_data: base64 });
      }
      const saved = id
        ? await invoke<EnrichedUtusanItem>("update_contingent", { id, namaUtusan: name, nama_utusan: name, logo })
        : await invoke<EnrichedUtusanItem>("create_contingent", { eventId, event_id: eventId, namaUtusan: name, nama_utusan: name, logo });
      await list.reload();
      onShowToast(id ? `${name} disimpan.` : `${name} ditambahkan.`);
      if (again) {
        form = { id: null, name: "", logo: null, file: null };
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

  /** One logo of many: smaller, but still transparent. */
  async function saveLogo(owner: PictureOwner, file: File) {
    const { dataUrl } = await photoToWebp(file, 800, 0.9);
    const fileName = `${owner.id}_${nameKey(owner.name).replace(/ /g, "_")}_${Date.now()}.webp`;
    const logo = await invoke<string>("save_contingent_logo", { fileName, file_name: fileName, base64Data: dataUrl, base64_data: dataUrl });
    const nama = list.value.find((c) => c.id === owner.id)?.nama_utusan;
    await invoke("update_contingent", { id: owner.id, namaUtusan: nama, nama_utusan: nama, logo });
  }

  // Delete
  let toDelete = $state<EnrichedUtusanItem | null>(null);
  let deleteError = $state("");
  let isDeleting = $state(false);

  async function confirmDelete() {
    if (!toDelete) return;
    const { id } = toDelete;
    const name = nameOf(toDelete);
    isDeleting = true;
    deleteError = "";
    try {
      await invoke("delete_contingent", { id });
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

<ListPage
  bind:this={page}
  noun={t("kontingen", { ctx: "daftar" })}
  total={list.value.length}
  {rows}
  loaded={list.loaded}
  error={list.error}
  onretry={list.start}
  {tabs}
  bind:tab
  bind:search
  searchHint={t("Cari nama kontingen")}
  view={sort}
  columns={[
    { label: t("Kontingen", { ctx: "satu" }), picture: true },
    { label: t("Atlet"), width: "w-56" },
    { label: t("Tombol"), width: "w-28", silent: true },
  ]}
  icon="M4 22V4M4 4h13l-2 4 2 4H4"
>
  {#snippet actions()}
    <button type="button" onclick={() => (isBulkOpen = true)} disabled={list.value.length === 0} class={SECONDARY}>
      <svg class="w-4 h-4 text-sky-300" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M4 16l4.6-4.6a2 2 0 012.8 0L16 16m-2-2l1.6-1.6a2 2 0 012.8 0L20 14m-6-6h.01M6 20h12a2 2 0 002-2V6a2 2 0 00-2-2H6a2 2 0 00-2 2v12a2 2 0 002 2z" /></svg>
      {t("Isi banyak logo")}
    </button>
    <button type="button" onclick={() => openForm()} class={PRIMARY}>
      <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M12 5v14M5 12h14" /></svg>
      {t("Tambah kontingen")}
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

  {#snippet row(c)}
    <td class="px-4 py-2">
      <div class="flex items-center gap-3 min-w-0">
        <div class="w-9 h-9 shrink-0 flex items-center justify-center">
          {#if logos.url(c.logo)}
            <img src={logos.url(c.logo)} alt="" loading="lazy" class="max-w-full max-h-full object-contain" />
          {:else}
            <span class="w-9 h-9 rounded-lg bg-white/[0.05] flex items-center justify-center text-xs font-bold text-zinc-400 uppercase" aria-hidden="true">{nameOf(c).slice(0, 2)}</span>
          {/if}
        </div>
        <div class="min-w-0">
          <p class="font-semibold text-white break-words">{nameOf(c)}</p>
          {#if !c.logo}<p class="text-[13px] text-amber-300">{t("Belum ada logo")}</p>{/if}
        </div>
      </div>
    </td>
    <td class="px-4 py-2">
      <AthleteCount count={athletesOf(c)} onclick={() => onNavigate({ type: "roster", id: "athletes", name: t("Atlet"), filter: { utusanId: c.id } })} />
    </td>
    <td class="px-4 py-2"><RowActions name={nameOf(c)} onedit={() => openForm(c)} ondelete={() => ((deleteError = ""), (toDelete = c))} /></td>
  {/snippet}

  {#snippet empty()}
    <button type="button" onclick={() => openForm()} class={PRIMARY}>{t("Tambah kontingen")}</button>
  {/snippet}
</ListPage>

{#if form}
  <Dialog title={form.id ? t("Ubah kontingen") : t("Tambah kontingen")} submit={t("Simpan")} busy={isSaving} error={formError} width="max-w-lg" onclose={() => (form = null)} onsubmit={() => save()}>
    <label for="contingent-name" class={LABEL}>{t("Nama kontingen")}</label>
    <input data-first bind:this={nameField} id="contingent-name" type="text" bind:value={form.name} oninput={() => (formError = "")} placeholder={t("Contoh: KOTA SAMARINDA")} autocomplete="off" class="{FIELD} font-semibold uppercase placeholder:normal-case placeholder:font-normal" />

    <p class="{LABEL} mt-4">{t("Logo")}</p>
    <div class="flex items-center gap-4">
      <div class="w-20 h-20 shrink-0 rounded-xl flex items-center justify-center p-2 {preview ? 'bg-white/[0.05]' : 'border-2 border-dashed border-white/20'}">
        {#key preview}
          {#if preview}
            <img in:pop src={preview} alt={t("Logo {name}", { name: form.name })} class="max-w-full max-h-full object-contain" />
          {:else}
            <svg in:pop class="w-7 h-7 text-zinc-400" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="1.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M4 16l4.6-4.6a2 2 0 012.8 0L16 16m-2-2l1.6-1.6a2 2 0 012.8 0L20 14m-6-6h.01M6 20h12a2 2 0 002-2V6a2 2 0 00-2-2H6a2 2 0 00-2 2v12a2 2 0 002 2z" /></svg>
          {/if}
        {/key}
      </div>
      <div class="flex flex-wrap items-center gap-2">
        <label class="{SECONDARY} focus-within:ring-2 focus-within:ring-white/40">
          {t("Pilih gambar")}
          <input type="file" accept="image/png,image/jpeg,image/webp" onchange={chooseFile} class="sr-only" />
        </label>
        <button type="button" onclick={() => (pickingLogo = true)} class={SECONDARY}>{t("Pakai logo perguruan")}</button>
        {#if preview}
          <button type="button" onclick={() => form && ((form.logo = null), (form.file = null))} class="h-10 px-3 rounded-xl text-sm font-semibold text-rose-300 hover:text-rose-200 hover:bg-rose-500/10 transition-colors cursor-pointer">{t("Hapus logo")}</button>
        {/if}
      </div>
    </div>
    {#snippet extra()}
      {#if !form?.id}
        <button type="button" onclick={() => save(true)} disabled={isSaving} class={SECONDARY}>{t("Simpan, tambah lagi")}</button>
      {/if}
    {/snippet}
  </Dialog>
{/if}

{#if pickingLogo}
  <PerguruanLogoPickerModal
    selectedPath={form?.logo}
    onSelect={(item) => {
      if (form) {
        logos.load([item.path]);
        form.logo = item.path;
        form.file = null;
      }
      pickingLogo = false;
    }}
    onClose={() => (pickingLogo = false)}
  />
{/if}

{#if isBulkOpen}
  <BulkPictureModal
    title={t("Isi banyak logo kontingen")}
    picture={t("logo")}
    owner={t("kontingen")}
    example={t("kota samarinda.png")}
    owners={list.value.map((c) => ({ id: c.id, name: nameOf(c), hasPicture: !!c.logo }))}
    match={(fileName) => matchContingentLogo(fileName, list.value)}
    save={saveLogo}
    onClose={() => {
      isBulkOpen = false;
      void list.reload();
    }}
    onDone={(n) => {
      isBulkOpen = false;
      onShowToast(t("{n} logo kontingen tersimpan.", { n }));
      void list.reload();
    }}
  />
{/if}

{#if toDelete}
  <DeleteDialog
    name={nameOf(toDelete)}
    kept={athletesOf(toDelete) > 0 ? [t("{n} atletnya tetap ada, tapi tanpa kontingen", { n: athletesOf(toDelete) })] : []}
    busy={isDeleting}
    error={deleteError}
    onclose={() => (toDelete = null)}
    onconfirm={confirmDelete}
  />
{/if}
