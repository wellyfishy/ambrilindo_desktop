<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import { hostWords } from "$lib/host_words";
  import { onMount } from "svelte";
  import { invoke } from "$lib/api_client";
  import { eventData, onePerRow, reason } from "$lib/eventData.svelte";
  import { subscribeBracketUpdates } from "$lib/liveSync";
  import { onMasterData } from "$lib/masterData";
  import { mediaLogos } from "$lib/mediaLogos.svelte";
  import { pop } from "$lib/motion";
  import type { ActiveChannel, EnrichedAtletItem, UtusanItem, PerguruanItem, NomorTandingItem, PullResult } from "$lib/types";
  import DeleteDialog from "./DeleteDialog.svelte";
  import Dialog, { FIELD, LABEL } from "./Dialog.svelte";
  import FuzzySelect, { type SelectOption } from "./FuzzySelect.svelte";
  import ListPage, { PRIMARY, SECONDARY, type ListColumn, type ListTab } from "./ListPage.svelte";
  import RowActions from "./RowActions.svelte";

  interface Props {
    eventId: number;
    onShowToast: (msg: string) => void;
    /** Opened from one contingent, perguruan or category. */
    filter?: ActiveChannel["filter"];
  }

  let { eventId, onShowToast, filter }: Props = $props();

  type Data = { athletes: EnrichedAtletItem[]; categories: NomorTandingItem[]; contingents: UtusanItem[]; perguruans: PerguruanItem[] };

  const logos = mediaLogos();
  const data = eventData<Data>(
    () => eventId,
    { athletes: [], categories: [], contingents: [], perguruans: [] },
    async (id) => {
      const [athletes, categories, contingents, perguruans] = await Promise.all([
        invoke<EnrichedAtletItem[]>("get_enriched_athletes", { eventId: id }),
        invoke<NomorTandingItem[]>("get_categories", { eventId: id }),
        invoke<UtusanItem[]>("get_contingents", { eventId: id }),
        invoke<PerguruanItem[]>("get_perguruans", { eventId: id }),
      ]);
      logos.load((athletes ?? []).map((a) => a.utusan_logo));
      return { athletes: athletes ?? [], categories: categories ?? [], contingents: contingents ?? [], perguruans: perguruans ?? [] };
    },
    (msg) => onShowToast(msg),
  );
  let athletes = $derived(data.value.athletes);
  onMount(() => {
    const stops = [subscribeBracketUpdates(data.reload), onMasterData(null, data.reload)];
    return () => stops.forEach((stop) => stop());
  });

  // What is shown
  type Tab = "all" | "tournament" | "festival" | "bob" | "seed" | "no_nik";
  let tab = $state<Tab>("all");
  let search = $state("");
  let category = $state("all");
  let contingent = $state("all");
  let perguruan = $state("all");
  let page = $state<{ reveal: (id: number) => void } | null>(null);

  $effect.pre(() => {
    const only = (id: number | undefined) => (id == null ? "all" : String(id));
    category = only(filter?.categoryId);
    contingent = only(filter?.utusanId);
    perguruan = only(filter?.perguruanId);
  });

  const isFestival = (name: string | null, kind?: string | null) => `${name ?? ""} ${kind ?? ""}`.toLowerCase().includes("festival");
  const hasNik = (a: EnrichedAtletItem) => !!a.nik?.trim();
  const inTab: Record<Tab, (a: EnrichedAtletItem) => boolean> = {
    all: () => true,
    tournament: (a) => !a.is_bob && !isFestival(a.nomor_tanding_nama, a.nomor_tanding_tipe),
    festival: (a) => isFestival(a.nomor_tanding_nama, a.nomor_tanding_tipe),
    bob: (a) => !!a.is_bob,
    seed: (a) => a.is_priority,
    no_nik: (a) => !hasNik(a),
  };
  const count = (key: Tab) => athletes.filter(inTab[key]).length;

  // An event has no "uses NIK" setting: if nobody has one, it does not collect them.
  let usesNik = $derived(athletes.some(hasNik));
  let tabs = $derived.by<ListTab<Tab>[]>(() => {
    const bob = count("bob");
    const noNik = count("no_nik");
    return [
      { key: "all", label: t("Semua"), count: athletes.length },
      { key: "tournament", label: t("Prestasi"), count: count("tournament") },
      { key: "festival", label: t("Festival"), count: count("festival") },
      ...(bob > 0 ? [{ key: "bob" as const, label: t("Best of the Best"), count: bob }] : []),
      { key: "seed", label: t("Unggulan", { ctx: "daftar" }), count: count("seed"), star: true },
      ...(usesNik ? [{ key: "no_nik" as const, label: t("Belum ada NIK"), count: noNik, warn: noNik > 0 }] : []),
    ];
  });
  $effect(() => {
    if (!tabs.some((t) => t.key === tab)) tab = "all";
  });

  let rows = $derived.by(() => {
    const q = search.trim().toLowerCase();
    return athletes.filter(
      (a) =>
        inTab[tab](a) &&
        (category === "all" || String(a.nomor_tanding_id) === category) &&
        (contingent === "all" || String(a.utusan_id) === contingent) &&
        (perguruan === "all" || String(a.perguruan_id) === perguruan) &&
        (!q || [a.nama_atlet, a.nik, a.kode_atlet, a.additional_code, a.utusan_nama, a.perguruan_nama, a.nomor_tanding_nama].some((text) => text?.toLowerCase().includes(q))),
    );
  });

  const kindOf = (c: NomorTandingItem) => (c.is_bob ? t("Best of the Best") : isFestival(c.nama_nomor_tanding, c.tipe) ? t("Festival") : t("Prestasi"));
  let categoryOptions = $derived<SelectOption[]>(data.value.categories.map((c) => ({ value: String(c.id), label: c.nama_nomor_tanding || t("Nomor tanding #{id}", { id: c.id }), badge: kindOf(c) })));
  let contingentOptions = $derived<SelectOption[]>(data.value.contingents.map((c) => ({ value: String(c.id), label: c.nama_utusan || t("Kontingen #{id}", { id: c.id }) })));
  let perguruanOptions = $derived<SelectOption[]>(data.value.perguruans.map((p) => ({ value: String(p.id), label: p.nama_perguruan || t("Perguruan #{id}", { id: p.id }) })));

  /** "Kata" or "Kumite", as in the name of the category. */
  function disciplineOf(a: EnrichedAtletItem): string {
    const name = (a.nomor_tanding_nama ?? "").toLowerCase();
    return name.includes("kata") ? t("Kata") : name.includes("kumite") ? t("Kumite") : "";
  }

  let columns = $derived<ListColumn[]>([
    { label: t("Atlet", { ctx: "satu" }), width: "w-[24%]", second: usesNik },
    { label: t("Kontingen", { ctx: "satu" }), width: "w-[22%]", second: true },
    { label: t("Nomor tanding", { ctx: "satu" }), second: true },
    { label: t("Unggulan"), width: "w-24", center: true, button: true },
    { label: t("Tombol"), width: "w-28", silent: true },
  ]);

  // Registrations from the web
  let isPulling = $state(false);
  async function pull() {
    if (isPulling) return;
    isPulling = true;
    try {
      const res = await invoke<PullResult>("pull_athletes_from_hosted", { localEventId: eventId });
      onShowToast(hostWords(res.message));
      await data.reload();
    } catch (err) {
      onShowToast(t("Atlet belum bisa diambil: {err}", { err: reason(err) }));
    } finally {
      isPulling = false;
    }
  }

  // Add and edit
  type Form = { id: number | null; name: string; nik: string; code: string; kta: string; seed: boolean; perguruan: string | null; contingent: string | null; category: string | null };
  let form = $state<Form | null>(null);
  let formError = $state("");
  let isSaving = $state(false);
  let nameField = $state<HTMLInputElement | null>(null);

  const idText = (id: number | null | undefined) => (id == null ? null : String(id));

  function openForm(a?: EnrichedAtletItem) {
    formError = "";
    const chosen = (value: string) => (value === "all" ? null : value);
    form = {
      id: a?.id ?? null,
      name: a?.nama_atlet ?? "",
      nik: a?.nik ?? "",
      code: a?.kode_atlet ?? "",
      kta: a?.additional_code ?? "",
      seed: a?.is_priority ?? false,
      // A new athlete starts with what is filtered now.
      perguruan: a ? idText(a.perguruan_id) : chosen(perguruan),
      contingent: a ? idText(a.utusan_id) : chosen(contingent),
      category: a ? idText(a.nomor_tanding_id) : chosen(category),
    };
  }

  async function save() {
    if (!form || isSaving) return;
    const name = form.name.trim().toUpperCase();
    if (!name) {
      formError = t("Isi nama atletnya dulu.");
      nameField?.focus();
      return;
    }
    const input = {
      id: form.id,
      event_id: eventId,
      nama_atlet: name,
      nik: form.nik.trim() || null,
      kode_atlet: form.code.trim() || null,
      additional_code: form.kta.trim() || null,
      is_priority: form.seed,
      perguruan_id: form.perguruan ? Number(form.perguruan) : null,
      utusan_id: form.contingent ? Number(form.contingent) : null,
      nomor_tanding_id: form.category ? Number(form.category) : null,
    };
    isSaving = true;
    formError = "";
    try {
      const saved = input.id
        ? await invoke<EnrichedAtletItem>("update_athlete", { id: input.id, input })
        : await invoke<EnrichedAtletItem>("create_athlete", { input });
      await data.reload();
      onShowToast(input.id ? `${name} disimpan.` : `${name} ditambahkan.`);
      form = null;
      page?.reveal(saved?.id ?? input.id ?? 0);
    } catch (err) {
      formError = reason(err);
    } finally {
      isSaving = false;
    }
  }

  function setAthletes(next: EnrichedAtletItem[]) {
    data.value = { ...data.value, athletes: next };
  }

  const perRow = onePerRow();
  /** The star answers at once; it goes back when saving fails. */
  async function toggleSeed(a: EnrichedAtletItem) {
    const next = !a.is_priority;
    const set = (value: boolean) => setAthletes(athletes.map((x) => (x.id === a.id ? { ...x, is_priority: value } : x)));
    set(next);
    try {
      await invoke("toggle_athlete_priority", { id: a.id, isPriority: next });
    } catch (err) {
      set(!next);
      onShowToast(t("Unggulan belum tersimpan: {err}", { err: reason(err) }));
    }
  }

  // Delete
  let toDelete = $state<EnrichedAtletItem | null>(null);
  let deleteError = $state("");
  let isDeleting = $state(false);

  async function confirmDelete() {
    if (!toDelete) return;
    const { id, nama_atlet } = toDelete;
    isDeleting = true;
    deleteError = "";
    try {
      await invoke("delete_athlete", { id });
      toDelete = null;
      setAthletes(athletes.filter((a) => a.id !== id));
      onShowToast(`${nama_atlet} dihapus.`);
    } catch (err) {
      deleteError = reason(err);
    } finally {
      isDeleting = false;
    }
  }
</script>

{#snippet pullButton(style: string)}
  <button type="button" onclick={pull} disabled={isPulling} class="{style} {isPulling ? 'working !opacity-100' : ''}">
    <svg class="w-4 h-4 {style === SECONDARY ? 'text-sky-300' : ''}" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M12 13v8m0 0l-3-3m3 3l3-3M20 16.6A5 5 0 0018 7h-1.3A8 8 0 104 15.3" /></svg>
    <span class="relative">{isPulling ? t("Mengambil…") : t("Ambil dari web")}</span>
  </button>
{/snippet}

<ListPage
  bind:this={page}
  noun={t("atlet")}
  total={athletes.length}
  {rows}
  loaded={data.loaded}
  error={data.error}
  onretry={data.start}
  {tabs}
  bind:tab
  bind:search
  searchHint={usesNik ? t("Cari nama, NIK, kontingen, atau nomor tanding") : t("Cari nama, kontingen, atau nomor tanding")}
  view="{category}|{contingent}|{perguruan}"
  filtered={category !== "all" || contingent !== "all" || perguruan !== "all"}
  onreset={() => (category = contingent = perguruan = "all")}
  {columns}
  icon="M16 7a4 4 0 11-8 0 4 4 0 018 0zM12 14a7 7 0 00-7 7h14a7 7 0 00-7-7z"
>
  {#snippet actions()}
    {@render pullButton(SECONDARY)}
    <button type="button" onclick={() => openForm()} class={PRIMARY}>
      <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M12 5v14M5 12h14" /></svg>
      {t("Tambah atlet")}
    </button>
  {/snippet}

  {#snippet filters()}
    <FuzzySelect items={categoryOptions} bind:value={category} placeholder={t("Nomor tanding", { ctx: "satu" })} allowClear clearLabel={t("Semua nomor tanding")} clearValue="all" class="w-52" />
    <FuzzySelect items={perguruanOptions} bind:value={perguruan} placeholder={t("Perguruan", { ctx: "satu" })} allowClear clearLabel={t("Semua perguruan")} clearValue="all" class="w-44" />
    <FuzzySelect items={contingentOptions} bind:value={contingent} placeholder={t("Kontingen", { ctx: "satu" })} allowClear clearLabel={t("Semua kontingen")} clearValue="all" class="w-44" />
  {/snippet}

  {#snippet row(a)}
    <td class="px-4 py-2">
      <p class="font-semibold text-white leading-snug break-words">{a.nama_atlet}</p>
      {#if usesNik || a.kode_atlet || a.additional_code}
        <p class="text-[13px] text-zinc-400 flex flex-wrap items-center gap-x-2 tabular-nums">
          {#if hasNik(a)}<span>{t("NIK {nik}", { nik: a.nik })}</span>{:else if usesNik}<span class="text-amber-300">{t("Belum ada NIK")}</span>{/if}
          {#if a.kode_atlet}<span>#{a.kode_atlet}</span>{/if}
          {#if a.additional_code}<span>{t("KTA {code}", { code: a.additional_code })}</span>{/if}
        </p>
      {/if}
    </td>
    <td class="px-4 py-2">
      <div class="flex items-center gap-2.5 min-w-0">
        <div class="w-8 h-8 shrink-0 flex items-center justify-center">
          {#if logos.url(a.utusan_logo)}<img src={logos.url(a.utusan_logo)} alt="" loading="lazy" class="max-w-full max-h-full object-contain" />{/if}
        </div>
        <div class="min-w-0">
          <p class="truncate {a.utusan_nama ? 'text-zinc-100' : 'text-amber-300'}" title={a.utusan_nama}>{a.utusan_nama || t("Belum ada kontingen")}</p>
          <p class="text-[13px] text-zinc-400 truncate" title={a.perguruan_nama}>{a.perguruan_nama || t("Tanpa perguruan")}</p>
        </div>
      </div>
    </td>
    <td class="px-4 py-2">
      {#if a.nomor_tanding_id}
        <p class="text-[13px] text-zinc-100 leading-snug break-words">{a.nomor_tanding_nama || t("Nomor tanding #{id}", { id: a.nomor_tanding_id })}</p>
        <p class="text-[13px] text-zinc-400">
          {disciplineOf(a)}{disciplineOf(a) ? " · " : ""}<span class={inTab.festival(a) ? "text-amber-300" : a.is_bob ? "text-purple-300" : ""}>{inTab.festival(a) ? t("Festival") : a.is_bob ? t("Best of the Best") : t("Prestasi")}</span>
        </p>
      {:else}
        <p class="text-amber-300">{t("Belum pilih nomor tanding")}</p>
      {/if}
    </td>
    <td class="px-4 py-2 text-center">
      <button
        type="button"
        onclick={() => perRow(a.id, () => toggleSeed(a))}
        aria-pressed={a.is_priority}
        aria-label={t("{name} unggulan", { name: a.nama_atlet })}
        title={a.is_priority ? t("Unggulan. Klik untuk membatalkan") : t("Jadikan unggulan")}
        class="w-10 h-10 rounded-lg inline-flex items-center justify-center transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-amber-300/60 {a.is_priority ? 'text-amber-300 hover:bg-amber-500/15' : 'text-zinc-400 hover:text-amber-200 hover:bg-white/[0.08]'}"
      >
        {#key a.is_priority}
          <svg in:pop class="w-5 h-5" viewBox="0 0 24 24" fill={a.is_priority ? "currentColor" : "none"} stroke="currentColor" stroke-width="1.8" stroke-linejoin="round" aria-hidden="true"><path d="M12 2l3.1 6.3 6.9 1-5 4.9 1.2 6.8L12 17.8 5.8 21l1.2-6.8-5-4.9 6.9-1z" /></svg>
        {/key}
      </button>
    </td>
    <td class="px-4 py-2"><RowActions name={a.nama_atlet ?? t("atlet")} onedit={() => openForm(a)} ondelete={() => ((deleteError = ""), (toDelete = a))} /></td>
  {/snippet}

  {#snippet empty()}
    {@render pullButton(PRIMARY)}
    <button type="button" onclick={() => openForm()} class={SECONDARY}>{t("Tulis sendiri")}</button>
  {/snippet}
</ListPage>

{#if form}
  <Dialog title={form.id ? t("Ubah atlet") : t("Tambah atlet")} submit={t("Simpan")} busy={isSaving} error={formError} width="max-w-xl" onclose={() => (form = null)} onsubmit={save}>
    <div class="space-y-4">
      <div>
        <label for="athlete-name" class={LABEL}>{t("Nama lengkap")}</label>
        <input data-first bind:this={nameField} id="athlete-name" type="text" bind:value={form.name} oninput={() => (formError = "")} placeholder={t("Contoh: AHMAD FADILLAH")} autocomplete="off" class="{FIELD} font-semibold uppercase placeholder:normal-case placeholder:font-normal" />
      </div>
      <div>
        <label for="athlete-category" class={LABEL}>{t("Nomor tanding", { ctx: "satu" })}</label>
        <FuzzySelect id="athlete-category" items={categoryOptions} bind:value={form.category} placeholder={t("Belum pilih nomor tanding")} allowClear clearLabel={t("Belum pilih nomor tanding")} clearValue={null} class="w-full" />
      </div>
      <div class="grid grid-cols-2 gap-3">
        <div>
          <label for="athlete-perguruan" class={LABEL}>{t("Perguruan", { ctx: "satu" })}</label>
          <FuzzySelect id="athlete-perguruan" items={perguruanOptions} bind:value={form.perguruan} placeholder={t("Tanpa perguruan")} allowClear clearLabel={t("Tanpa perguruan")} clearValue={null} class="w-full" />
        </div>
        <div>
          <label for="athlete-contingent" class={LABEL}>{t("Kontingen", { ctx: "satu" })}</label>
          <FuzzySelect id="athlete-contingent" items={contingentOptions} bind:value={form.contingent} placeholder={t("Belum ada kontingen")} allowClear clearLabel={t("Belum ada kontingen")} clearValue={null} class="w-full" />
        </div>
        <div>
          <label for="athlete-nik" class={LABEL}>{t("NIK")}</label>
          <input id="athlete-nik" type="text" inputmode="numeric" bind:value={form.nik} placeholder={t("Boleh kosong")} autocomplete="off" class="{FIELD} tabular-nums" />
        </div>
        <div>
          <label for="athlete-kta" class={LABEL}>{t("Nomor KTA")}</label>
          <input id="athlete-kta" type="text" bind:value={form.kta} placeholder={t("Boleh kosong")} autocomplete="off" class={FIELD} />
        </div>
      </div>
      <button
        type="button"
        role="switch"
        aria-checked={form.seed}
        onclick={() => form && (form.seed = !form.seed)}
        class="w-full h-12 px-3.5 rounded-xl border flex items-center gap-3 text-sm text-left transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/50 {form.seed ? 'bg-amber-500/10 border-amber-400/50 text-amber-100' : 'bg-[#111215] border-white/[0.1] text-zinc-300 hover:border-white/30'}"
      >
        <svg class="w-5 h-5 shrink-0 {form.seed ? 'text-amber-300' : 'text-zinc-400'}" viewBox="0 0 24 24" fill={form.seed ? "currentColor" : "none"} stroke="currentColor" stroke-width="1.8" stroke-linejoin="round" aria-hidden="true"><path d="M12 2l3.1 6.3 6.9 1-5 4.9 1.2 6.8L12 17.8 5.8 21l1.2-6.8-5-4.9 6.9-1z" /></svg>
        <span class="flex-1"><b class="font-semibold">{t("Unggulan")}</b>{t(", tidak langsung bertemu unggulan lain di bagan")}</span>
      </button>
    </div>
  </Dialog>
{/if}

{#if toDelete}
  <DeleteDialog
    name={toDelete.nama_atlet ?? t("atlet")}
    lost={toDelete.nomor_tanding_nama ? [t("Pendaftarannya di {name}", { name: toDelete.nomor_tanding_nama })] : []}
    busy={isDeleting}
    error={deleteError}
    onclose={() => (toDelete = null)}
    onconfirm={confirmDelete}
  />
{/if}
