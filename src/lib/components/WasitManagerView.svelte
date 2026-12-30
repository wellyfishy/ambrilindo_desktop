<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  // The referees of the event (add, edit, import, photos). Who sits at which tatami is chosen in
  // the Tatami channel.
  import { onMount } from "svelte";
  import { apiCall } from "$lib/api_client";
  import { eventData, onePerRow, reason } from "$lib/eventData.svelte";
  import { subscribeRefereeUpdates } from "$lib/liveSync";
  import { pop } from "$lib/motion";
  import { matchPhoto, photoToWebp } from "$lib/refereeSeats";
  import type { WasitItem, SaveWasitPayload, PerguruanItem } from "$lib/types";
  import BulkPictureModal from "./BulkPictureModal.svelte";
  import DeleteDialog from "./DeleteDialog.svelte";
  import Dialog, { FIELD, LABEL } from "./Dialog.svelte";
  import FuzzySelect, { type SelectOption } from "./FuzzySelect.svelte";
  import ListPage, { PRIMARY, SECONDARY, type ListTab } from "./ListPage.svelte";
  import RefereeAvatar from "./RefereeAvatar.svelte";
  import RowActions from "./RowActions.svelte";
  import WasitImportModal from "./WasitImportModal.svelte";

  interface Props {
    eventId: number;
    onShowToast: (msg: string) => void;
  }
  let { eventId, onShowToast }: Props = $props();

  type Data = { wasits: WasitItem[]; perguruans: PerguruanItem[]; approval: boolean };
  const data = eventData<Data>(
    () => eventId,
    { wasits: [], perguruans: [], approval: false },
    async (id) => {
      const [wasits, perguruans, settings] = await Promise.all([
        apiCall<WasitItem[]>("get_wasits", { eventId: id, event_id: id }),
        apiCall<PerguruanItem[]>("get_perguruans", { eventId: id, event_id: id }),
        apiCall<{ require_chief_approval: boolean }>("get_event_referee_settings", { eventId: id }),
      ]);
      // One row per tatami assignment comes in, one per referee is shown.
      const once = [...new Map((wasits ?? []).map((w) => [w.id, w])).values()];
      return { wasits: once.sort((a, b) => a.nama_wasit.localeCompare(b.nama_wasit)), perguruans: perguruans ?? [], approval: !!settings?.require_chief_approval };
    },
    (msg) => onShowToast(msg),
  );
  let wasits = $derived(data.value.wasits);
  const perRow = onePerRow();
  onMount(() => subscribeRefereeUpdates(data.reload));

  // What is shown
  type Tab = "all" | "active" | "inactive" | "no_photo";
  let tab = $state<Tab>("all");
  let search = $state("");
  let perguruan = $state("all");
  let page = $state<{ reveal: (id: number) => void } | null>(null);

  const inTab: Record<Tab, (w: WasitItem) => boolean> = { all: () => true, active: (w) => w.is_active, inactive: (w) => !w.is_active, no_photo: (w) => !w.foto };
  const count = (key: Tab) => wasits.filter(inTab[key]).length;
  let tabs = $derived<ListTab<Tab>[]>([
    { key: "all", label: t("Semua"), count: wasits.length },
    { key: "active", label: t("Aktif"), count: count("active") },
    { key: "inactive", label: t("Tidak aktif"), count: count("inactive") },
    { key: "no_photo", label: t("Belum ada foto"), count: count("no_photo"), warn: count("no_photo") > 0 },
  ]);
  let rows = $derived.by(() => {
    const q = search.trim().toLowerCase();
    return wasits.filter(
      (w) =>
        inTab[tab](w) &&
        (perguruan === "all" || String(w.perguruan_id) === perguruan) &&
        (!q || [w.nama_wasit, w.nama_perguruan, w.kab_kota, w.lisensi, w.no_lisensi, w.keterangan].join(" ").toLowerCase().includes(q)),
    );
  });
  let perguruanOptions = $derived<SelectOption[]>(data.value.perguruans.map((p) => ({ value: String(p.id), label: p.nama_perguruan || t("Perguruan #{id}", { id: p.id }) })));
  let usedPerguruans = $derived.by(() => {
    const used = new Set(wasits.map((w) => String(w.perguruan_id)));
    return perguruanOptions.filter((p) => used.has(p.value));
  });

  // Bouts wait for the chief referee before they start
  let isSavingApproval = $state(false);
  async function toggleApproval() {
    if (isSavingApproval) return;
    const next = !data.value.approval;
    const set = (approval: boolean) => (data.value = { ...data.value, approval });
    isSavingApproval = true;
    set(next);
    try {
      await apiCall("set_event_referee_settings", { eventId, requireChiefApproval: next });
      onShowToast(next ? t("Partai baru bisa mulai setelah wasitnya disetujui chief referee.") : t("Partai bisa mulai tanpa persetujuan chief referee."));
    } catch (err) {
      set(!next);
      onShowToast(t("Belum tersimpan: {err}", { err: reason(err) }));
    } finally {
      isSavingApproval = false;
    }
  }

  // Add and edit
  const LICENSES = ["Wasit WKF / AKF", "Wasit Nasional A", "Wasit Nasional B", "Juri Nasional A", "Juri Nasional B", "Wasit Daerah", "Juri Daerah"];
  type Form = { id: number | null; name: string; perguruan: string | null; city: string; license: string; licenseNo: string; note: string; active: boolean; photo: string | null; newPhoto: string | null };
  let form = $state<Form | null>(null);
  let formError = $state("");
  let isSaving = $state(false);
  let isReadingPhoto = $state(false);
  let nameField = $state<HTMLInputElement | null>(null);

  function openForm(w?: WasitItem) {
    formError = "";
    form = {
      id: w?.id ?? null,
      name: w?.nama_wasit ?? "",
      perguruan: w?.perguruan_id ? String(w.perguruan_id) : null,
      city: w?.kab_kota ?? "",
      license: w?.lisensi ?? "",
      licenseNo: w?.no_lisensi ?? "",
      note: w?.keterangan ?? "",
      active: w?.is_active ?? true,
      photo: w?.foto ?? null,
      newPhoto: null,
    };
  }

  async function choosePhoto(e: Event & { currentTarget: HTMLInputElement }) {
    const file = e.currentTarget.files?.[0];
    e.currentTarget.value = "";
    if (!file || !form) return;
    isReadingPhoto = true;
    formError = "";
    try {
      const { dataUrl } = await photoToWebp(file);
      if (form) form.newPhoto = dataUrl;
    } catch {
      formError = t("Gambar itu tidak bisa dibaca. Coba foto lain.");
    } finally {
      isReadingPhoto = false;
    }
  }

  async function save() {
    if (!form || isSaving) return;
    const { id, newPhoto } = form;
    const name = form.name.trim().toUpperCase();
    if (!name) {
      formError = t("Isi nama wasitnya dulu.");
      nameField?.focus();
      return;
    }
    const input: SaveWasitPayload = {
      id,
      event_id: eventId,
      nama_wasit: name,
      perguruan_id: form.perguruan ? Number(form.perguruan) : null,
      kab_kota: form.city.trim().toUpperCase() || null,
      lisensi: form.license.trim() || null,
      no_lisensi: form.licenseNo.trim() || null,
      is_active: form.active,
      keterangan: form.note.trim().toUpperCase() || null,
    };
    isSaving = true;
    formError = "";
    try {
      const saved = (await apiCall<number>("save_wasit", { input })) || id || 0;
      // The referee exists from here on: trying again must not add a second one.
      if (form) form.id = saved;
      if (newPhoto) {
        try {
          await apiCall<string>("save_wasit_photo", { wasitId: saved, base64Data: newPhoto });
        } catch (err) {
          await data.reload();
          formError = t("{name} sudah tersimpan, tapi fotonya belum: {err}", { name, err: reason(err) });
          return;
        }
      }
      await data.reload();
      onShowToast(id ? `${name} disimpan.` : `${name} ditambahkan.`);
      form = null;
      page?.reveal(saved);
    } catch (err) {
      formError = reason(err);
    } finally {
      isSaving = false;
    }
  }

  /** The switch answers at once; it goes back when saving fails. */
  async function toggleActive(w: WasitItem) {
    const next = !w.is_active;
    const set = (value: boolean) => (data.value = { ...data.value, wasits: wasits.map((x) => (x.id === w.id ? { ...x, is_active: value } : x)) });
    set(next);
    try {
      await apiCall("save_wasit", {
        input: {
          id: w.id,
          event_id: eventId,
          nama_wasit: w.nama_wasit,
          perguruan_id: w.perguruan_id,
          kab_kota: w.kab_kota || null,
          lisensi: w.lisensi || null,
          no_lisensi: w.no_lisensi || null,
          is_active: next,
          keterangan: w.keterangan || null,
        } satisfies SaveWasitPayload,
      });
    } catch (err) {
      set(!next);
      onShowToast(t("Status {name} belum tersimpan: {err}", { name: w.nama_wasit, err: reason(err) }));
    }
  }

  // Delete
  let toDelete = $state<WasitItem | null>(null);
  let deleteError = $state("");
  let isDeleting = $state(false);

  async function confirmDelete() {
    if (!toDelete) return;
    const { id, nama_wasit } = toDelete;
    isDeleting = true;
    deleteError = "";
    try {
      await apiCall("delete_wasit", { wasitId: id, wasit_id: id, id });
      toDelete = null;
      onShowToast(`${nama_wasit} dihapus.`);
      await data.reload();
    } catch (err) {
      deleteError = reason(err);
    } finally {
      isDeleting = false;
    }
  }

  let isImportOpen = $state(false);
  let isBulkOpen = $state(false);
</script>

<ListPage
  bind:this={page}
  noun={t("wasit", { ctx: "daftar" })}
  total={wasits.length}
  {rows}
  loaded={data.loaded}
  error={data.error}
  onretry={data.start}
  {tabs}
  bind:tab
  bind:search
  searchHint={t("Cari nama, kota, atau lisensi")}
  view={perguruan}
  filtered={perguruan !== "all"}
  onreset={() => (perguruan = "all")}
  columns={[
    { label: t("Nama"), width: "w-[28%] xl:w-[32%]", picture: true, second: true },
    { label: t("Asal"), second: true },
    { label: t("Lisensi"), second: true },
    { label: t("Status"), width: "w-28 xl:w-36", button: true, center: true },
    { label: t("Tombol"), width: "w-28", silent: true },
  ]}
  icon="M16 7a4 4 0 11-8 0 4 4 0 018 0zM12 14a7 7 0 00-7 7h14a7 7 0 00-7-7z"
>
  {#snippet actions()}
    <button type="button" onclick={() => (isImportOpen = true)} class={SECONDARY}>
      <svg class="w-4 h-4 text-emerald-300" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M4 5h16v14H4zM4 10h16M4 15h16M10 5v14" /></svg>
      {t("Ambil dari Excel")}
    </button>
    <button type="button" onclick={() => (isBulkOpen = true)} disabled={wasits.length === 0} class={SECONDARY}>
      <svg class="w-4 h-4 text-sky-300" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M4 16l4.6-4.6a2 2 0 012.8 0L16 16m-2-2l1.6-1.6a2 2 0 012.8 0L20 14m-6-6h.01M6 20h12a2 2 0 002-2V6a2 2 0 00-2-2H6a2 2 0 00-2 2v12a2 2 0 002 2z" /></svg>
      {t("Isi banyak foto")}
    </button>
    <button type="button" onclick={() => openForm()} class={PRIMARY}>
      <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M12 5v14M5 12h14" /></svg>
      {t("Tambah wasit")}
    </button>
  {/snippet}

  {#snippet filters()}
    <FuzzySelect items={usedPerguruans} bind:value={perguruan} placeholder={t("Perguruan", { ctx: "satu" })} allowClear clearLabel={t("Semua perguruan")} clearValue="all" class="w-44" />
    <button
      type="button"
      role="switch"
      aria-checked={data.value.approval}
      disabled={!data.loaded || !!data.error}
      onclick={toggleApproval}
      title={t("Partai baru bisa mulai setelah wasitnya disetujui chief referee")}
      class="h-10 px-3.5 font-semibold text-sm rounded-xl border transition-colors flex items-center gap-2.5 whitespace-nowrap cursor-pointer disabled:opacity-40 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-violet-300/60 {data.value.approval
        ? 'bg-violet-500/20 text-violet-100 border-violet-400/60'
        : 'bg-[#181a20] text-zinc-300 border-white/[0.1] hover:text-white'}"
    >
      <span class="w-8 h-[18px] rounded-full p-0.5 transition-colors {data.value.approval ? 'bg-violet-400' : 'bg-zinc-600'}" aria-hidden="true">
        <span class="block w-3.5 h-3.5 rounded-full bg-white transition-transform {data.value.approval ? 'translate-x-3.5' : ''}"></span>
      </span>
      {t("Wajib disetujui chief referee")}
    </button>
  {/snippet}

  {#snippet row(w)}
    <td class="px-4 py-2">
      <div class="flex items-center gap-3 min-w-0">
        <RefereeAvatar foto={w.foto} nama={w.nama_wasit} size={40} />
        <div class="min-w-0">
          <p class="font-semibold leading-snug break-words {w.is_active ? 'text-white' : 'text-zinc-400'}">{w.nama_wasit}</p>
          {#if w.keterangan}<p class="text-[13px] text-zinc-400 break-words">{w.keterangan}</p>{/if}
        </div>
      </div>
    </td>
    <td class="px-4 py-2">
      <p class={w.kab_kota ? "text-zinc-100" : "text-zinc-400"}>{w.kab_kota || t("Kota belum diisi")}</p>
      <p class="text-[13px] text-zinc-400 truncate" title={w.nama_perguruan}>{w.nama_perguruan || t("Tanpa perguruan")}</p>
    </td>
    <td class="px-4 py-2">
      <p class={w.lisensi ? "text-zinc-100" : "text-zinc-400"}>{w.lisensi || t("Belum diisi")}</p>
      {#if w.no_lisensi}<p class="text-[13px] text-zinc-400 tabular-nums break-all">{w.no_lisensi}</p>{/if}
    </td>
    <td class="px-4 py-2 text-center">
      <button
        type="button"
        role="switch"
        aria-checked={w.is_active}
        aria-label={t("{name} aktif", { name: w.nama_wasit })}
        onclick={() => perRow(w.id, () => toggleActive(w))}
        class="h-9 min-w-[96px] px-3 rounded-lg text-[13px] font-semibold border transition-colors cursor-pointer select-none focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-emerald-300/60 {w.is_active
          ? 'text-emerald-200 bg-emerald-500/10 border-emerald-400/35 hover:bg-emerald-500/20'
          : 'text-zinc-400 border-white/[0.1] hover:text-white hover:bg-white/[0.06]'}"
      >
        {#key w.is_active}<span in:pop class="inline-block">{w.is_active ? t("Aktif") : t("Tidak aktif")}</span>{/key}
      </button>
    </td>
    <td class="px-4 py-2"><RowActions name={w.nama_wasit} onedit={() => openForm(w)} ondelete={() => ((deleteError = ""), (toDelete = w))} /></td>
  {/snippet}

  {#snippet empty()}
    <button type="button" onclick={() => (isImportOpen = true)} class={PRIMARY}>{t("Ambil dari Excel")}</button>
    <button type="button" onclick={() => openForm()} class={SECONDARY}>{t("Tulis sendiri")}</button>
  {/snippet}
</ListPage>

{#if form}
  <Dialog title={form.id ? t("Ubah wasit") : t("Tambah wasit")} submit={t("Simpan")} busy={isSaving} disabled={isReadingPhoto} error={formError} width="max-w-xl" onclose={() => (form = null)} onsubmit={save}>
    <div class="space-y-4">
      <div class="flex items-end gap-4">
        <div class="shrink-0">
          {#key form.newPhoto}
            <div in:pop>
              {#if form.newPhoto}
                <img src={form.newPhoto} alt={t("Foto baru")} class="w-20 h-20 rounded-xl object-cover object-top" />
              {:else}
                <RefereeAvatar foto={form.photo} nama={form.name || "?"} size={80} rounded="rounded-xl" />
              {/if}
            </div>
          {/key}
        </div>
        <div class="flex-1 min-w-0">
          <label for="wasit-name" class={LABEL}>{t("Nama lengkap")}</label>
          <div class="flex gap-2">
            <input data-first bind:this={nameField} id="wasit-name" type="text" bind:value={form.name} oninput={() => (formError = "")} placeholder={t("Contoh: SURYA DHARMA")} autocomplete="off" class="{FIELD} font-semibold uppercase placeholder:normal-case placeholder:font-normal" />
            <label class="{SECONDARY} !h-11 focus-within:ring-2 focus-within:ring-white/40 {isReadingPhoto ? 'working' : ''}">
              <span class="relative">{form.newPhoto || form.photo ? t("Ganti foto") : t("Pilih foto")}</span>
              <input type="file" accept="image/*" disabled={isReadingPhoto || isSaving} onchange={choosePhoto} class="sr-only" />
            </label>
          </div>
        </div>
      </div>
      <div class="grid grid-cols-2 gap-x-3 gap-y-4">
        <div>
          <label for="wasit-perguruan" class={LABEL}>{t("Perguruan", { ctx: "satu" })}</label>
          <FuzzySelect id="wasit-perguruan" items={perguruanOptions} bind:value={form.perguruan} placeholder={t("Tanpa perguruan")} allowClear clearLabel={t("Tanpa perguruan")} clearValue={null} class="w-full" />
        </div>
        <div>
          <label for="wasit-city" class={LABEL}>{t("Kota atau kabupaten")}</label>
          <input id="wasit-city" type="text" bind:value={form.city} placeholder={t("Contoh: SAMARINDA")} autocomplete="off" class="{FIELD} !h-10 uppercase placeholder:normal-case" />
        </div>
        <div>
          <label for="wasit-license" class={LABEL}>{t("Lisensi")}</label>
          <select id="wasit-license" bind:value={form.license} class="{FIELD} cursor-pointer">
            <option value="">{t("Belum diisi")}</option>
            {#each LICENSES as license (license)}<option value={license}>{license}</option>{/each}
            {#if form.license && !LICENSES.includes(form.license)}<option value={form.license}>{form.license}</option>{/if}
          </select>
        </div>
        <div>
          <label for="wasit-license-no" class={LABEL}>{t("Nomor lisensi")}</label>
          <input id="wasit-license-no" type="text" bind:value={form.licenseNo} placeholder={t("Boleh kosong")} autocomplete="off" class={FIELD} />
        </div>
      </div>
      <div>
        <label for="wasit-note" class={LABEL}>{t("Keterangan")}</label>
        <input id="wasit-note" type="text" bind:value={form.note} placeholder={t("Contoh: CHIEF REFEREE")} autocomplete="off" class="{FIELD} uppercase placeholder:normal-case" />
      </div>
      <button
        type="button"
        role="switch"
        aria-checked={form.active}
        onclick={() => form && (form.active = !form.active)}
        class="w-full h-12 px-3.5 rounded-xl border flex items-center gap-3 text-sm text-left transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/50 {form.active ? 'bg-emerald-500/10 border-emerald-400/45 text-emerald-100' : 'bg-[#111215] border-white/[0.1] text-zinc-300 hover:border-white/30'}"
      >
        <span class="w-8 h-[18px] rounded-full p-0.5 transition-colors {form.active ? 'bg-emerald-500' : 'bg-zinc-600'}" aria-hidden="true">
          <span class="block w-3.5 h-3.5 rounded-full bg-white transition-transform {form.active ? 'translate-x-3.5' : ''}"></span>
        </span>
        <span><b class="font-semibold">{form.active ? t("Aktif") : t("Tidak aktif")}</b>, {form.active ? t("bisa dipilih di Tatami") : t("tidak muncul di pilihan Tatami")}</span>
      </button>
    </div>
  </Dialog>
{/if}

{#if toDelete}
  <DeleteDialog name={toDelete.nama_wasit} lost={[t("Tugasnya di tatami dan di partai")]} busy={isDeleting} error={deleteError} onclose={() => (toDelete = null)} onconfirm={confirmDelete} />
{/if}

{#if isImportOpen}
  <WasitImportModal
    {eventId}
    onClose={() => (isImportOpen = false)}
    onDone={(sum) => {
      isImportOpen = false;
      onShowToast(t("{a} wasit baru, {b} diperbarui.", { a: sum.created, b: sum.updated }));
      void data.reload();
    }}
  />
{/if}

{#if isBulkOpen}
  <BulkPictureModal
    title={t("Isi banyak foto wasit")}
    picture={"foto"}
    owner={t("wasit")}
    example={t("surya dharma.jpg")}
    owners={wasits.map((w) => ({ id: w.id, name: w.nama_wasit, hasPicture: !!w.foto }))}
    match={(fileName) => matchPhoto(fileName, wasits)}
    save={async (person, file) => {
      const { dataUrl } = await photoToWebp(file);
      await apiCall("save_wasit_photo", { wasitId: person.id, base64Data: dataUrl });
    }}
    onClose={() => {
      isBulkOpen = false;
      void data.reload();
    }}
    onDone={(n) => {
      isBulkOpen = false;
      onShowToast(t("{n} foto wasit tersimpan.", { n }));
      void data.reload();
    }}
  />
{/if}
