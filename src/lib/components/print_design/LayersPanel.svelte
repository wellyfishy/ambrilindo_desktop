<!-- Everything on this sheet, the topmost first. Also the way to things that lie under others. -->
<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import { flip } from "svelte/animate";
  import DesignShape from "$lib/components/print_design/DesignShape.svelte";
  import Icon from "$lib/components/print_design/Icon.svelte";
  import * as cmd from "$lib/print_design/commands";
  import { isCalm } from "$lib/motion";
  import { fillText, imageUrl, type SheetFields } from "$lib/print_design/fields";
  import { SHAPES } from "$lib/print_design/shapes";
  import type { DesignStore } from "$lib/print_design/store.svelte";
  import { KIND_NAMES, type DesignElement } from "$lib/print_design/types";

  let { store, fields }: { store: DesignStore; fields: SheetFields } = $props();
  let list = $derived([...store.here].reverse());
  const nameOf = (e: DesignElement) => (e.type === "text" ? fillText(e.text, fields).replace(/\s+/g, " ").trim() || (e.name ?? t("Teks")) : (e.name ?? (e.type === "image" ? t("Gambar") : e.type === "shape" ? (SHAPES.find((s) => s.kind === e.shape)?.name ?? t("Bentuk")) : t("Isi"))));
  function step(e: DesignElement, how: "forward" | "backward") {
    store.select([e.id]);
    cmd.order(store, how);
  }
</script>

{#if !store.activePage}
  <button type="button" onclick={() => store.openInView()} class="w-full h-11 rounded-xl bg-white/[0.08] hover:bg-white/[0.14] text-sm font-bold cursor-pointer transition-colors">{t("Lihat lapisan lembar ini")}</button>
{:else}
  <h3 class="panel-title !mt-0">{store.activePage.name || KIND_NAMES[store.activePage.kind]}</h3>
  <ul class="-mx-1 space-y-0.5">
    {#each list as e, i (e.id)}
      {@const on = store.selected.includes(e.id)}
      <li animate:flip={{ duration: isCalm() ? 0 : 180 }} class="group h-11 rounded-lg flex items-center gap-1 pr-1 transition-colors {on ? 'bg-violet-500/30' : 'hover:bg-white/[0.07]'}">
        <button type="button" aria-pressed={on} onclick={(ev) => store.select(ev.shiftKey ? (on ? store.selected.filter((x) => x !== e.id) : [...store.selected, e.id]) : [e.id])} class="flex-1 min-w-0 h-full pl-2 flex items-center gap-2.5 text-left cursor-pointer rounded-lg focus-visible:outline-2 focus-visible:outline-white">
          <span class="w-8 h-8 shrink-0 rounded-md bg-white/90 text-slate-700 flex items-center justify-center overflow-hidden">
            {#if e.type === "text"}<Icon name="text" size={16} />
            {:else if e.type === "image"}{@const url = imageUrl(e.src, fields, store.pictures)}{#if url}<img src={url} alt="" class="w-full h-full object-contain" />{:else}<Icon name="image" size={16} />{/if}
            {:else if e.type === "shape"}<span class="block" style="width: 22px; height: {Math.max(3, Math.min(22, (22 * e.h) / e.w))}px;"><DesignShape shape={e} /></span>
            {:else}<Icon name="table" size={16} />{/if}
          </span>
          <span class="flex-1 min-w-0 truncate text-[13px] font-semibold">{nameOf(e)}</span>
        </button>
        <span class="shrink-0 {on ? 'flex' : 'hidden group-hover:flex group-focus-within:flex'}">
          <button type="button" class="tiny" disabled={i === 0} onclick={() => step(e, "forward")} aria-label={t("Majukan {name}", { name: nameOf(e) })} title={t("Maju")}><Icon name="up" size={15} /></button>
          <button type="button" class="tiny" disabled={i === list.length - 1} onclick={() => step(e, "backward")} aria-label={t("Mundurkan {name}", { name: nameOf(e) })} title={t("Mundur")}><Icon name="down" size={15} /></button>
        </span>
        <button type="button" class="tiny {e.locked ? 'text-amber-300' : on ? '' : 'invisible-layer'}" onclick={() => store.update((x) => ({ ...x, locked: !x.locked || undefined }), "", [e.id])} aria-label={e.locked ? t("Buka kunci {name}", { name: nameOf(e) }) : t("Kunci {name}", { name: nameOf(e) })} title={e.locked ? t("Buka kunci") : t("Kunci")}><Icon name={e.locked ? "lock" : "unlock"} size={15} /></button>
      </li>
    {:else}
      <li class="py-6 text-center text-sm font-semibold text-zinc-300">{t("Lembar ini masih kosong")}</li>
    {/each}
  </ul>
{/if}

<style>
  li:not(:hover):not(:focus-within) .invisible-layer {
    display: none;
  }
  .tiny {
    width: 26px;
    height: 32px;
    border-radius: 7px;
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
  }
  .tiny:hover:not(:disabled) {
    background: rgb(255 255 255 / 0.14);
  }
  .tiny:disabled {
    opacity: 0.25;
    cursor: default;
  }
  .tiny:focus-visible {
    outline: 2px solid #fff;
  }
</style>
