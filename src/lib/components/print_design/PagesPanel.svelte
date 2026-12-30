<!-- Pages of the document: go there, move, hide, add. -->
<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import { flip } from "svelte/animate";
  import Icon from "$lib/components/print_design/Icon.svelte";
  import Popover from "$lib/components/print_design/Popover.svelte";
  import SheetThumb from "$lib/components/print_design/SheetThumb.svelte";
  import { isCalm } from "$lib/motion";
  import type { DesignStore } from "$lib/print_design/store.svelte";
  import { takeOver } from "$lib/print_design/takeover";
  import { KIND_NAMES, SIZES, newId, type DesignPage, type SizeName } from "$lib/print_design/types";

  interface Props { store: DesignStore; sheetsOf: (id: string) => number; onshow: (id: string) => void }
  let { store, sheetsOf, onshow }: Props = $props();

  let pages = $derived(store.design.pages);
  const nameOf = (p: DesignPage) => p.name || KIND_NAMES[p.kind];
  /** The covers of a day go in front of their brackets, wherever these are. */
  const movable = (p: DesignPage) => p.kind !== "day-cover";

  function move(p: DesignPage, by: -1 | 1) {
    store.apply((d) => {
      const line = d.pages.filter(movable), at = line.indexOf(p);
      const to = line[at + by];
      if (!to) return d;
      const rest = d.pages.filter((q) => q !== p);
      rest.splice(rest.indexOf(to) + (by > 0 ? 1 : 0), 0, p);
      return { ...d, pages: rest };
    });
  }
  function insert(page: DesignPage) {
    const at = store.active ? pages.findIndex((p) => p.id === store.active!.page) : pages.length - 1;
    store.apply((d) => ({ ...d, pages: [...d.pages.slice(0, at + 1), page, ...d.pages.slice(at + 1)] }));
    setTimeout(() => {
      onshow(page.id);
      store.activate(page.id, 0);
    }, 60);
  }
  const blank = (size: SizeName) => insert({ id: newId("page"), kind: "custom", name: t("Halaman baru"), w: SIZES[size].w, h: SIZES[size].h, elements: [] });
  /** A copy is a page of its own: lists and brackets stay where they are. */
  function duplicate(p: DesignPage) {
    const sheet = document.querySelector<HTMLElement>(`.booklet-workspace-container [data-sheet="${p.id}:0"]`);
    const from = store.settled(p) ?? (sheet ? takeOver(sheet, p) : []);
    const elements = from.filter((e) => e.type !== "data").map((e) => ({ ...e, id: newId(e.type) }));
    store.activate(p.id, 0);
    insert({ ...p, id: newId("page"), kind: "custom", name: `${nameOf(p)} (salinan)`, hidden: undefined, elements });
  }
  function remove(p: DesignPage) {
    if (store.active?.page === p.id) {
      store.deselect();
      store.active = null;
    }
    store.apply((d) => ({ ...d, pages: d.pages.filter((q) => q.id !== p.id) }));
  }
  let renaming = $state<string | null>(null);
</script>

<Popover label={t("Tambah halaman")} width={248} look="w-full h-11 rounded-xl bg-violet-500 hover:bg-violet-400 text-white text-sm font-bold flex items-center justify-center gap-2 cursor-pointer transition-colors">
  {#snippet button()}<Icon name="plus" />{t("Tambah halaman")}{/snippet}
  {#snippet children(close)}
    <div class="grid gap-1">
      {#each Object.entries(SIZES) as [size, s] (size)}
        <button type="button" onclick={() => (close(), blank(size as SizeName))} class="h-14 px-3 rounded-lg flex items-center gap-3 text-sm font-semibold text-left cursor-pointer hover:bg-white/[0.1]">
          <span class="w-10 flex justify-center"><span class="block bg-white rounded-[2px]" style="width: {s.w / 8}px; height: {s.h / 8}px;"></span></span>{s.label}
        </button>
      {/each}
    </div>
  {/snippet}
</Popover>

<ol class="mt-3 -mx-1 space-y-1">
  {#each pages as p (p.id)}
    {@const on = store.active?.page === p.id}
    {@const n = sheetsOf(p.id)}
    {@const line = pages.filter(movable)}
    <li animate:flip={{ duration: isCalm() ? 0 : 200 }} class="group rounded-xl p-2 flex gap-2.5 transition-colors {on ? 'bg-violet-500/20' : 'hover:bg-white/[0.06]'}">
      <button type="button" onclick={() => onshow(p.id)} aria-label={t("Buka {name}", { name: nameOf(p) })} class="w-[92px] h-[72px] shrink-0 flex items-center justify-center cursor-pointer rounded-md focus-visible:outline-2 focus-visible:outline-white {p.hidden ? 'opacity-35' : ''}">
        <SheetThumb sheet="{p.id}:{p.kind === 'bracket' && !pages.find((q) => q.kind === 'day-cover' && !q.hidden) ? 0 : p.kind === 'bracket' ? 1 : 0}" w={p.w} h={p.h} fill={p.fill} box={[92, 72]} key={[p, n]} />
      </button>
      <div class="flex-1 min-w-0 flex flex-col">
        {#if renaming === p.id}
          <!-- svelte-ignore a11y_autofocus -->
          <input autofocus type="text" value={nameOf(p)} maxlength="60" aria-label={t("Nama halaman")} onblur={(e) => { const name = e.currentTarget.value.trim(); renaming = null; if (name && name !== nameOf(p)) store.setPage(p.id, { name }); }} onkeydown={(e) => e.key === "Enter" && e.currentTarget.blur()} class="h-8 w-full px-2 rounded-md bg-[#111215] text-sm text-white outline-none border border-white/60" />
        {:else}
          <button type="button" onclick={() => onshow(p.id)} ondblclick={() => p.kind === "custom" && (renaming = p.id)} class="text-left text-[13px] font-bold leading-snug cursor-pointer line-clamp-2 {p.hidden ? 'text-zinc-400' : 'text-white'}">{nameOf(p)}</button>
        {/if}
        <span class="text-xs text-zinc-300">{p.hidden ? t("Tidak dicetak") : n > 1 ? t("{n} lembar", { n }) : n === 0 ? t("Kosong") : ""}</span>
        <div class="mt-auto -ml-1.5 flex">
          <button type="button" class="tiny" onclick={() => store.setPage(p.id, { hidden: !p.hidden || undefined })} aria-label={p.hidden ? t("Cetak {name}", { name: nameOf(p) }) : t("Jangan cetak {name}", { name: nameOf(p) })} title={p.hidden ? t("Cetak halaman ini") : t("Jangan cetak halaman ini")}><Icon name={p.hidden ? "eyeOff" : "eye"} size={16} /></button>
          {#if movable(p)}
            <button type="button" class="tiny" disabled={line[0] === p} onclick={() => move(p, -1)} aria-label={t("Naikkan {name}", { name: nameOf(p) })} title={t("Naikkan")}><Icon name="up" size={16} /></button>
            <button type="button" class="tiny" disabled={line.at(-1) === p} onclick={() => move(p, 1)} aria-label={t("Turunkan {name}", { name: nameOf(p) })} title={t("Turunkan")}><Icon name="down" size={16} /></button>
          {/if}
          {#if p.kind === "cover" || p.kind === "back" || p.kind === "custom"}
            <button type="button" class="tiny" onclick={() => duplicate(p)} aria-label={t("Gandakan {name}", { name: nameOf(p) })} title={t("Gandakan")}><Icon name="copy" size={16} /></button>
          {/if}
          {#if p.kind === "custom"}
            <button type="button" class="tiny text-rose-300" onclick={() => remove(p)} aria-label={t("Hapus {name}", { name: nameOf(p) })} title={t("Hapus", { ctx: "buang" })}><Icon name="trash" size={16} /></button>
          {/if}
        </div>
      </div>
    </li>
  {/each}
</ol>

<style>
  .tiny {
    width: 28px;
    height: 28px;
    border-radius: 7px;
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
  }
  .tiny:hover:not(:disabled) {
    background: rgb(255 255 255 / 0.12);
  }
  .tiny:disabled {
    opacity: 0.25;
    cursor: default;
  }
  .tiny:focus-visible {
    outline: 2px solid #fff;
  }
</style>
