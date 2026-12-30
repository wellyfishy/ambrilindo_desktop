<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import { onMount } from "svelte";
  import { slide } from "svelte/transition";
  import { apiCall } from "$lib/api_client";
  import { detectCandidateGender } from "$lib/bagan_helpers";
  import { reason } from "$lib/eventData.svelte";
  import { bonesOut, dealChildren, isCalm, pop } from "$lib/motion";
  import type { BobBaganResult, BobSourceCategory, CreateBobBaganPayload, EnrichedNomorTanding } from "$lib/types";
  import Dialog, { FIELD, LABEL } from "./Dialog.svelte";
  import Fold from "./Fold.svelte";
  import { PRIMARY, SECONDARY } from "./ListPage.svelte";
  import Segmented from "./Segmented.svelte";
  import Tick from "./Tick.svelte";

  interface Props {
    eventId: number;
    onClose: () => void;
    onSuccess: (result: BobBaganResult) => void;
  }
  let { eventId, onClose, onSuccess }: Props = $props();

  type Discipline = "1" | "2"; // "1" = kata, "2" = kumite
  type Gender = "all" | "putra" | "putri";
  /** The knock-out bracket has 16 places. */
  const MAX_CHAMPIONS = 16;

  let candidates = $state.raw<BobSourceCategory[]>([]);
  let categories = $state.raw<EnrichedNomorTanding[]>([]);
  let loaded = $state(false);
  let loadError = $state("");
  let error = $state("");
  let busy = $state(false);

  let discipline = $state<Discipline>("2");
  let gender = $state<Gender>("all");
  let search = $state("");
  // Nothing is chosen at first: the ages and the sexes are easily mixed up.
  let chosen = $state.raw<number[]>([]);
  let format = $state<"elimination" | "round_robin">("elimination");
  let apart = $state<"kontingen" | "perguruan">("kontingen");
  let hasVr = $state(false);

  const defaultName = (d: Discipline, g: Gender) => `BEST OF THE BEST ${d === "1" ? "KATA" : "KUMITE"} SENIOR ${g === "putri" ? t("PUTRI") : t("PUTRA")}`;
  const DEFAULT_NAMES = new Set((["1", "2"] as const).flatMap((d) => (["putra", "putri"] as const).map((g) => defaultName(d, g))));
  let name = $state(defaultName("2", "all"));
  /** The suggested name follows the filters until somebody types their own. */
  function suggestName() {
    if (DEFAULT_NAMES.has(name.trim().toUpperCase())) name = defaultName(discipline, gender);
  }

  const disciplineOf = (c: BobSourceCategory): Discipline =>
    c.tipe_tanding === "1" || c.tipe_tanding === "2" ? c.tipe_tanding : c.nama_bagan.toUpperCase().includes("KATA") ? "1" : "2";

  let inDiscipline = $derived(candidates.filter((c) => disciplineOf(c) === discipline));
  let shown = $derived.by(() => {
    const q = search.trim().toLowerCase();
    return inDiscipline.filter(
      (c) =>
        (gender === "all" || detectCandidateGender(c.nama_bagan) === gender) &&
        (!q || [c.nama_bagan, c.juara_1_nama, c.juara_1_kontingen].some((t) => t?.toLowerCase().includes(q))),
    );
  });
  let ready = $derived(shown.filter((c) => c.is_completed));
  let waiting = $derived(shown.filter((c) => !c.is_completed));
  let readyChosen = $derived(ready.filter((c) => chosen.includes(c.bagan_id)).length);
  let picked = $derived(inDiscipline.filter((c) => c.is_completed && chosen.includes(c.bagan_id)));
  /** Somebody who won two categories takes part once. */
  let champions = $derived(new Set(picked.map((c) => c.juara_1_id ?? `bagan-${c.bagan_id}`)).size);
  let mixed = $derived(["putra", "putri"].every((g) => picked.some((c) => detectCandidateGender(c.nama_bagan) === g)));
  /**
   * The host puts the bracket in the category with this name, and empties that category first. Good
   * for an earlier BOB; in a normal category it would throw away the athletes.
   */
  let sameName = $derived(categories.find((c) => (c.nama_nomor_tanding ?? "").trim().toUpperCase() === name.trim().toUpperCase()));
  let nameTaken = $derived(!!sameName && !sameName.is_bob);
  let tooMany = $derived(format === "elimination" && champions > MAX_CHAMPIONS);

  function setDiscipline(d: Discipline) {
    if (d === discipline) return;
    discipline = d;
    if (d === "1") hasVr = false;
    chosen = [];
    suggestName();
  }
  function setGender(g: Gender) {
    gender = g;
    suggestName();
  }
  const toggle = (id: number) => (chosen = chosen.includes(id) ? chosen.filter((x) => x !== id) : [...chosen, id]);
  function toggleShown() {
    const ids = ready.map((c) => c.bagan_id);
    chosen = readyChosen === ready.length ? chosen.filter((id) => !ids.includes(id)) : [...new Set([...chosen, ...ids])];
  }

  async function load() {
    loaded = false;
    loadError = "";
    try {
      const [found, all] = await Promise.all([
        apiCall<BobSourceCategory[]>("get_bob_candidates", { eventId, event_id: eventId }),
        apiCall<EnrichedNomorTanding[]>("get_enriched_categories", { eventId }),
      ]);
      candidates = found;
      categories = all;
      const done = (d: Discipline) => found.some((c) => c.is_completed && disciplineOf(c) === d);
      if (!done("2") && done("1")) setDiscipline("1");
    } catch (err) {
      loadError = reason(err);
    }
    loaded = true;
  }
  onMount(load);

  async function create() {
    busy = true;
    error = "";
    try {
      const payload: CreateBobBaganPayload = {
        event_id: eventId,
        nama_bob: name.trim().toUpperCase(),
        source_bagan_ids: picked.map((c) => c.bagan_id),
        shuffle_type: apart,
        format_type: format,
        tipe_tanding: discipline,
        has_vr: discipline === "2" && hasVr,
      };
      onSuccess(await apiCall<BobBaganResult>("create_bob_bagan", { input: payload, ...payload }));
    } catch (err) {
      error = reason(err);
    } finally {
      busy = false;
    }
  }

  let nowSet = $derived([
    format === "elimination" ? t("Sistem gugur") : t("Round robin"),
    ...(format === "elimination" ? [t("Dipisah menurut {by}", { by: apart === "kontingen" ? t("kontingen") : t("perguruan") })] : []),
    ...(discipline === "2" ? [hasVr ? t("Video review") : t("Tanpa video review")] : []),
  ]);
</script>

<Dialog
  title={t("Best of the Best")}
  width="max-w-3xl"
  outside={false}
  submit={champions > 0 ? t("Buat bagan {n} juara", { n: champions }) : t("Buat bagan")}
  submitting={t("Membuat bagan…")}
  {busy}
  {error}
  disabled={champions < 2 || tooMany || nameTaken || !name.trim()}
  onclose={onClose}
  onsubmit={create}
>
  <div role="presentation" onkeydown={(e) => e.key === "Enter" && e.target instanceof HTMLInputElement && e.preventDefault()}>
    <div class="flex flex-wrap items-center gap-2.5 pb-3">
      <Segmented label={t("Jenis")} value={discipline} onpick={setDiscipline} options={[{ value: "2", label: t("Kumite") }, { value: "1", label: t("Kata") }]} />
      <Segmented label={t("Putra atau putri")} value={gender} onpick={setGender} options={[{ value: "all", label: t("Semua") }, { value: "putra", label: t("Putra") }, { value: "putri", label: t("Putri") }]} />
      <div class="relative flex-1 min-w-48">
        <svg class="w-4 h-4 absolute left-3.5 top-1/2 -translate-y-1/2 text-zinc-400 pointer-events-none" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M21 21l-4.35-4.35M17 11a6 6 0 11-12 0 6 6 0 0112 0z" /></svg>
        <input data-first type="text" bind:value={search} placeholder={t("Cari juara atau nomor tanding")} aria-label={t("Cari juara atau nomor tanding")} class="{FIELD} pl-10" />
      </div>
    </div>

    <div class="relative h-[min(38vh,330px)] flex flex-col min-h-0">
      {#if !loaded}
        <div out:bonesOut class="bones absolute inset-0 space-y-2 z-10" aria-hidden="true">
          {#each Array.from({ length: 5 }) as _, i (i)}<div class="bone h-14" style="opacity: {1 - i * 0.14}"></div>{/each}
        </div>
        <p class="sr-only" role="status">{t("Memuat juara")}</p>
      {:else if loadError}
        <div class="m-auto text-center space-y-4">
          <p class="text-sm text-rose-200 max-w-md select-text" role="alert">{loadError}</p>
          <button type="button" onclick={load} class="{PRIMARY} mx-auto">{t("Coba lagi")}</button>
        </div>
      {:else if shown.length === 0}
        <div class="m-auto text-center space-y-4">
          <p class="text-base font-semibold text-zinc-200">{search.trim() ? t("Tidak ada \"{query}\" di sini", { query: search.trim() }) : t("Belum ada bagan {kind} di sini", { kind: discipline === "1" ? "kata" : "kumite" })}</p>
          {#if search || gender !== "all"}<button type="button" onclick={() => ((search = ""), setGender("all"))} class="{SECONDARY} mx-auto">{t("Tampilkan semua")}</button>{/if}
        </div>
      {:else}
        {#if ready.length > 0}
          <div class="flex items-center justify-between gap-3 pb-2 shrink-0">
            <button type="button" role="checkbox" aria-checked={readyChosen === ready.length ? true : readyChosen > 0 ? "mixed" : false} onclick={toggleShown} class="h-10 px-3.5 rounded-xl flex items-center gap-3 text-sm font-semibold text-zinc-200 hover:text-white cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/60">
              <Tick on={readyChosen === ready.length} some={readyChosen > 0} />
              {t("Pilih semua yang tampil")}
            </button>
            {#if chosen.length > 0}
              <button type="button" in:pop onclick={() => (chosen = [])} class="h-10 px-3 rounded-xl text-sm font-semibold text-zinc-400 hover:text-white cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/60">{t("Kosongkan pilihan ({n})", { n: chosen.length })}</button>
            {/if}
          </div>
        {/if}
        <div class="flex-1 min-h-0 overflow-y-auto -mr-3 pr-3">
          <div class="space-y-1.5" use:dealChildren={`${discipline}-${gender}`}>
            {#each ready as c (c.bagan_id)}
              {@const on = chosen.includes(c.bagan_id)}
              <button type="button" role="checkbox" aria-checked={on} onclick={() => toggle(c.bagan_id)} class="w-full px-3.5 py-2.5 rounded-xl border flex items-center gap-3 text-left transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/60 {on ? 'bg-white/[0.07] border-white/40' : 'bg-[#111215] border-white/[0.07]'}">
                <Tick {on} />
                <span class="flex-1 min-w-0">
                  <span class="block text-sm font-bold text-white truncate">{c.juara_1_nama || t("Juara 1")}</span>
                  <span class="block text-[13px] text-zinc-400 truncate">{c.juara_1_kontingen || "-"}{c.juara_1_perguruan ? `, ${c.juara_1_perguruan}` : ""}</span>
                </span>
                <span class="max-w-[50%] text-[13px] text-zinc-300 text-right">{c.nama_bagan}</span>
              </button>
            {/each}
            {#if waiting.length > 0}
              <h4 class="text-[13px] font-semibold text-zinc-400 {ready.length > 0 ? 'pt-3' : ''} pb-0.5">{t("Belum ada juaranya ({n})", { n: waiting.length })}</h4>
              {#each waiting as c (c.bagan_id)}
                <div class="px-3.5 min-h-10 py-2 rounded-xl border border-white/[0.05] flex items-center gap-3 text-[13px] text-zinc-400">
                  <svg class="w-5 h-5 text-zinc-400 shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><rect x="5" y="11" width="14" height="9" rx="2" /><path d="M8 11V8a4 4 0 018 0v3" /></svg>
                  {c.nama_bagan}
                </div>
              {/each}
            {/if}
          </div>
        </div>
      {/if}
    </div>

    {#each [
      tooMany && t("Sistem gugur paling banyak {max} juara, sekarang {n}. Kurangi atau pakai round robin.", { max: MAX_CHAMPIONS, n: champions }),
      mixed && t("Juara putra dan putri tercampur"),
      picked.length > champions && t("{n} juara menang di lebih dari satu nomor tanding, tetap ikut sekali", { n: picked.length - champions }),
    ].filter((t) => typeof t === "string") as text (text)}
      <p transition:slide={{ duration: isCalm() ? 0 : 180 }} class="pt-3 text-sm font-semibold text-amber-300" role="status">{text}</p>
    {/each}

    <div class="pt-4">
      <label class={LABEL} for="bob-name">{t("Nama bagan")}</label>
      <input id="bob-name" type="text" bind:value={name} class="{FIELD} uppercase" />
      {#if sameName}
        <p transition:slide={{ duration: isCalm() ? 0 : 180 }} class="pt-2 text-sm font-semibold {nameTaken ? 'text-rose-300' : 'text-amber-300'}" role="status">{nameTaken ? t("Nama ini dipakai nomor tanding biasa, pilih nama lain") : t("Bagan dengan nama ini diganti")}</p>
      {/if}
    </div>

    <div class="pt-3">
      <Fold title={t("Pengaturan")} now={nowSet}>
        <Segmented label={t("Sistem")} value={format} onpick={(v) => (format = v)} options={[{ value: "elimination", label: t("Sistem gugur") }, { value: "round_robin", label: t("Round robin, semua saling bertemu") }]} />
        {#if format === "elimination"}
          <div class="space-y-2" transition:slide={{ duration: isCalm() ? 0 : 180 }}>
            <h4 class="text-sm font-semibold text-zinc-300">{t("Juara dipisah menurut")}</h4>
            <Segmented label={t("Juara dipisah menurut")} value={apart} onpick={(v) => (apart = v)} options={[{ value: "kontingen", label: t("Kontingen", { ctx: "satu" }) }, { value: "perguruan", label: t("Perguruan", { ctx: "satu" }) }]} />
          </div>
        {/if}
        {#if discipline === "2"}
          <button type="button" role="checkbox" aria-checked={hasVr} onclick={() => (hasVr = !hasVr)} class="{SECONDARY} !gap-2.5"><Tick on={hasVr} />{t("Video review")}</button>
        {/if}
      </Fold>
    </div>
  </div>
</Dialog>
