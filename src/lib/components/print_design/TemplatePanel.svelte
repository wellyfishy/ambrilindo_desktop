<!-- Designs for the whole document, shown with the data of this event. -->
<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import DeleteDialog from "$lib/components/DeleteDialog.svelte";
  import Dialog, { FIELD, LABEL } from "$lib/components/Dialog.svelte";
  import DesignPreview from "$lib/components/print_design/DesignPreview.svelte";
  import Icon from "$lib/components/print_design/Icon.svelte";
  import SheetThumb from "$lib/components/print_design/SheetThumb.svelte";
  import { invoke } from "$lib/api_client";
  import { reason } from "$lib/eventData.svelte";
  import { inkOn } from "$lib/print_design/colors";
  import type { SheetFields } from "$lib/print_design/fields";
  import { readDesign, type DesignStore } from "$lib/print_design/store.svelte";
  import { TEMPLATES, designOf, paletteOf, useDesign } from "$lib/print_design/templates";
  import type { DesignPage, PrintDesign } from "$lib/print_design/types";

  interface Props { store: DesignStore; fields: SheetFields; logo?: string[]; ontoast?: (m: string) => void; onreset: () => void; onused: () => void }
  let { store, fields, logo = [], ontoast, onreset, onused }: Props = $props();

  const BASE = ["#b91c1c", "#1d4ed8", "#15803d", "#7c3aed", "#ea580c", "#0f766e", "#be185d", "#1f2937"];
  let colors = $derived([...logo.slice(0, 4), ...BASE.filter((c) => !logo.includes(c))].slice(0, 12));
  let picked = $state<string | null>(null);
  let main = $derived(picked ?? logo[0] ?? BASE[0]);
  let palette = $derived(paletteOf(main, logo.find((c) => c !== main)));
  let designs = $derived(TEMPLATES.filter((t) => t.make).map((t) => ({ t, design: designOf(t, store.doc, palette) })));
  const small = (d: PrintDesign) => ["klasemen-kontingen", "roster", "bracket"].flatMap((k) => d.pages.find((p) => p.kind === k && p.elements) ?? []);
  const look = (d: PrintDesign) => JSON.stringify(d.pages.filter((p) => p.kind !== "custom").map((p) => [p.kind, p.fill, p.elements]).sort((a, b) => (String(a[0]) < String(b[0]) ? -1 : 1)));
  let nowLook = $derived(look(store.design));
  let isPlain = $derived(store.design.pages.every((p) => !p.elements && !p.fill));

  function apply(design: PrintDesign, name: string, wholly = false) {
    useDesign(store, design, wholly);
    onused();
    ontoast?.(t("Desain \"{name}\" dipakai", { name }));
  }

  // Own templates
  interface Own { id: string; name: string; design: PrintDesign }
  let own = $state.raw<Own[] | null>(null);
  let failed = $state("");
  let mine = 0;
  async function load() {
    const turn = ++mine, doc = store.doc;
    failed = "";
    try {
      const got = await invoke<{ id: string; name: string; design: unknown }[]>("get_print_templates", { doc });
      if (turn !== mine) return;
      own = got.flatMap((t) => { const design = readDesign(t.design, doc); return design ? [{ id: t.id, name: t.name, design }] : []; });
      void store.fetchPictures(own.map((t) => t.design));
    } catch (err) {
      if (turn === mine) failed = reason(err);
    }
  }
  $effect(() => {
    void store;
    void load();
  });
  let naming = $state(false), name = $state(""), busy = $state(false), error = $state("");
  async function save() {
    busy = true;
    error = "";
    try {
      // The pictures get their files first
      if (!(await store.flush())) throw new Error(t("Desain ini belum tersimpan. Coba lagi."));
      await invoke("save_print_template", { doc: store.doc, name, design: store.design });
      naming = false;
      ontoast?.(t("Templat disimpan"));
      await load();
    } catch (err) {
      error = err instanceof Error ? err.message : reason(err);
    } finally {
      busy = false;
    }
  }
  let deleting = $state.raw<Own | null>(null), removing = $state(false), removeError = $state("");
  async function remove() {
    removing = true;
    removeError = "";
    try {
      await invoke("delete_print_template", { id: deleting?.id });
      deleting = null;
      await load();
    } catch (err) {
      removeError = reason(err);
    } finally {
      removing = false;
    }
  }

  // As a file, for another computer: with its pictures in it
  let input = $state<HTMLInputElement>();
  async function toFile() {
    try {
      const pictures: Record<string, string> = {};
      const paths = new Set(store.design.pages.flatMap((p) => (p.elements ?? []).flatMap((e) => (e.type === "image" && !/^(field:|img:|data:|https?:|\/img\/)/.test(e.src) ? [e.src] : []))));
      await store.fetchPictures();
      for (const path of paths) {
        const url = store.pictures[path];
        if (!url) continue;
        if (url.startsWith("data:")) pictures[path] = url;
        else {
          const blob = await (await fetch(url)).blob();
          pictures[path] = await new Promise((done, no) => Object.assign(new FileReader(), { onload(this: FileReader) { done(String(this.result)); }, onerror: no }).readAsDataURL(blob));
        }
      }
      const text = JSON.stringify({ ambrilindo: "desain-cetak", doc: store.doc, design: store.design, pictures });
      const suggestedFilename = t("Desain_{name}.json", { name: (fields.text.nama_event || "cetak").replace(/[^a-z0-9]+/gi, "_") });
      if ("__TAURI_INTERNALS__" in window) {
        const path = await invoke<string | null>("save_design_file", { suggestedFilename, text });
        if (path) ontoast?.(t("Desain tersimpan: {path}", { path }));
        return;
      }
      const a = Object.assign(document.createElement("a"), { href: URL.createObjectURL(new Blob([text], { type: "application/json" })), download: suggestedFilename });
      a.click();
      setTimeout(() => URL.revokeObjectURL(a.href), 5000);
      ontoast?.(t("Desain disimpan ke folder Unduhan"));
    } catch {
      ontoast?.(t("File desain belum bisa dibuat. Coba lagi."));
    }
  }
  async function fromFile(e: Event) {
    const el = e.currentTarget as HTMLInputElement;
    const file = el.files?.[0];
    el.value = "";
    if (!file) return;
    try {
      const got = JSON.parse(await file.text());
      const design = got?.ambrilindo === "desain-cetak" ? readDesign(got.design, store.doc) : null;
      if (!design) throw new Error(t("Ini bukan file desain cetak."));
      if (got.doc !== store.doc) throw new Error(got.doc === "hasil" ? t("File ini untuk Buku hasil.") : t("File ini untuk Roster bagan."));
      const place = new Map<string, string>();
      for (const [path, url] of Object.entries((got.pictures ?? {}) as Record<string, string>)) place.set(path, await store.storePicture(url));
      const pages: DesignPage[] = design.pages.map((p) => ({ ...p, elements: p.elements?.map((x) => (x.type === "image" && place.has(x.src) ? { ...x, src: place.get(x.src)! } : x)) ?? null }));
      apply({ version: 1, pages }, file.name.replace(/\.json$/i, ""), true);
    } catch (err) {
      ontoast?.(err instanceof SyntaxError ? t("Ini bukan file desain cetak.") : err instanceof Error ? err.message : reason(err));
    }
  }
</script>

<div class="flex flex-wrap gap-2" role="group" aria-label={t("Warna templat")}>
  {#each colors as c (c)}
    <button type="button" onclick={() => (picked = c)} aria-label={t("Warna {color}", { color: c })} aria-pressed={main === c} class="swatch" style="background: {c}; color: {inkOn(c)};">{#if main === c}<Icon name="check" size={16} />{/if}</button>
  {/each}
</div>

<div class="mt-4 space-y-3">
  <button type="button" onclick={onreset} class="card" aria-label={t("Pakai templat bawaan")}>
    {#if isPlain}<SheetThumb sheet="cover:0" w={297} h={167.0625} box={[224, 126]} key={store.design} />{:else}<img src="/img/cover/cover_clean_template.png" alt="" class="w-[224px] h-[126px] object-cover rounded-[3px]" />{/if}
    <span class="name">{t("Bawaan")}{#if isPlain}<span class="text-violet-300"><Icon name="check" size={16} /></span>{/if}</span>
  </button>
  {#each designs as { t: it, design } (it.id)}
    <button type="button" onclick={() => apply(design, it.name)} class="card" aria-label={t("Pakai templat {name}", { name: it.name })}>
      <DesignPreview page={design.pages[0]} {fields} width={224} />
      <span class="mt-1.5 flex gap-1.5 items-end">{#each small(design) as p (p.id)}<DesignPreview page={p} {fields} width={p.w < p.h ? 48 : 81} />{/each}</span>
      <span class="name">{it.name}{#if look(design) === nowLook}<span class="text-violet-300"><Icon name="check" size={16} /></span>{/if}</span>
    </button>
  {/each}
</div>

<h3 class="panel-title">{t("Templat kamu")}</h3>
{#if failed}<button type="button" onclick={load} class="chip w-full">{t("Belum bisa dibuka. Coba lagi")}</button>{/if}
<div class="space-y-3">
  {#each own ?? [] as it (it.id)}
    {@const first = it.design.pages.find((p) => p.elements)}
    <div class="relative group">
      <button type="button" onclick={() => apply(it.design, it.name, true)} class="card" aria-label={t("Pakai templat {name}", { name: it.name })}>
        {#if first}<DesignPreview page={first} {fields} stored={store.pictures} width={first.w < first.h ? 110 : 224} />{:else}<img src="/img/cover/cover_clean_template.png" alt="" class="w-[224px] h-[126px] object-cover rounded-[3px]" />{/if}
        <span class="name pr-9">{it.name}</span>
      </button>
      <button type="button" onclick={() => (deleting = it)} aria-label={t("Hapus templat {name}", { name: it.name })} title={t("Hapus", { ctx: "buang" })} class="absolute right-1.5 bottom-1.5 w-9 h-9 rounded-lg text-rose-300 hover:bg-rose-500/20 flex items-center justify-center cursor-pointer"><Icon name="trash" /></button>
    </div>
  {/each}
  <button type="button" onclick={() => ((name = ""), (error = ""), (naming = true))} class="row-btn"><Icon name="plus" />{t("Simpan desain ini")}</button>
  <button type="button" onclick={toFile} class="row-btn"><Icon name="save" />{t("Simpan sebagai file")}</button>
  <button type="button" onclick={() => input?.click()} class="row-btn"><Icon name="open" />{t("Buka file desain")}</button>
  <input bind:this={input} type="file" accept=".json,application/json" class="sr-only" tabindex="-1" aria-label={t("Buka file desain")} onchange={fromFile} />
</div>

{#if naming}
  <Dialog title={t("Simpan desain ini")} submit={t("Simpan")} {busy} {error} disabled={!name.trim()} onclose={() => (naming = false)} onsubmit={save}>
    <label class="block"><span class={LABEL}>{t("Nama templat")}</span><input data-first type="text" bind:value={name} maxlength="60" placeholder={t("Contoh: Kejurda")} class={FIELD} /></label>
  </Dialog>
{/if}
{#if deleting}
  <DeleteDialog name="templat {deleting.name}" kept={[t("Dokumen yang sudah memakainya tidak berubah")]} busy={removing} error={removeError} onclose={() => (deleting = null)} onconfirm={remove} />
{/if}

<style>
  .swatch {
    width: 32px;
    height: 32px;
    border-radius: 50%;
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.3);
    transition: scale 140ms cubic-bezier(0.3, 1.8, 0.5, 1);
  }
  .swatch:hover {
    scale: 1.12;
  }
  .swatch[aria-pressed="true"] {
    box-shadow: 0 0 0 2px #14161b, 0 0 0 4px #fff;
  }
  .card {
    width: 100%;
    padding: 8px;
    display: block;
    text-align: left;
    border-radius: 12px;
    background: rgb(255 255 255 / 0.06);
    cursor: pointer;
    transition: background-color 140ms;
  }
  .card:hover {
    background: rgb(139 92 246 / 0.4);
  }
  .card:focus-visible {
    outline: 2px solid #fff;
  }
  .name {
    margin-top: 7px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 14px;
    font-weight: 700;
    color: #fff;
  }
</style>
