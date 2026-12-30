<!-- Adds pictures: from the computer, the logos of the event, and what was used before. -->
<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import Icon from "$lib/components/print_design/Icon.svelte";
  import { APP_IMAGES, IMAGE_FIELDS, type SheetFields } from "$lib/print_design/fields";
  import { image, put } from "$lib/print_design/make";
  import { ratioOf } from "$lib/print_design/pictures";
  import type { DesignStore } from "$lib/print_design/store.svelte";

  interface Props { store: DesignStore; fields: SheetFields; busy: boolean; onfiles: (files: File[]) => void; onperguruan: () => void; onkop: () => void }
  let { store, fields, busy, onfiles, onperguruan, onkop }: Props = $props();

  async function add(src: string, url: string, name?: string) {
    const ratio = await ratioOf(url);
    const h = Math.min(45, 80 / ratio);
    put(store, [image(src, { w: h * ratio, h, name })]);
  }
  let input = $state<HTMLInputElement>();
  let logos = $derived([
    ...IMAGE_FIELDS.map((f) => ({ src: `field:${f.name}`, label: f.label, url: fields.image[f.name] })),
    { src: "img:forki", label: "FORKI", url: APP_IMAGES.forki },
    { src: "img:ambrilindo", label: "Ambrilindo", url: APP_IMAGES.ambrilindo },
  ]);
  let stored = $derived(Object.entries(store.pictures).filter(([path]) => path.startsWith("print_design/")));
</script>

<button type="button" onclick={() => input?.click()} disabled={busy} aria-busy={busy} class="w-full h-12 rounded-xl bg-violet-500 hover:bg-violet-400 text-white text-sm font-bold flex items-center justify-center gap-2 cursor-pointer transition-colors {busy ? 'working' : ''}"><Icon name="image" />{busy ? t("Memasukkan gambar…") : t("Pilih dari komputer")}</button>
<input bind:this={input} type="file" accept="image/*" multiple class="sr-only" tabindex="-1" aria-label={t("Pilih gambar")} onchange={(e) => { onfiles([...(e.currentTarget.files ?? [])]); e.currentTarget.value = ""; }} />

{#if stored.length}
  <h3 class="panel-title">{t("Gambar kamu")}</h3>
  <div class="grid grid-cols-3 gap-2">
    {#each stored as [path, url] (path)}
      <button type="button" class="tile" onclick={() => add(path, url)} aria-label={t("Tambah gambar ini")}><img src={url} alt="" /></button>
    {/each}
  </div>
{/if}

<h3 class="panel-title">{t("Logo")}</h3>
<div class="grid grid-cols-3 gap-2">
  {#each logos as l (l.src)}
    <button type="button" class="tile named" onclick={() => (l.url ? add(l.src, l.url, l.label) : l.src === "field:logo_event" && onkop())} disabled={!l.url && l.src !== "field:logo_event"}>
      <span class="pic">{#if l.url}<img src={l.url} alt="" />{:else}<Icon name={l.src === "field:logo_event" ? "plus" : "image"} />{/if}</span>
      <span class="name">{!l.url && l.src === "field:logo_event" ? t("Isi logo event") : l.label}</span>
    </button>
  {/each}
  <button type="button" class="tile named" onclick={onperguruan}><span class="pic"><Icon name="plus" /></span><span class="name">{t("Perguruan")}</span></button>
</div>

<style>
  .tile {
    border-radius: 10px;
    cursor: pointer;
    aspect-ratio: 1;
    background: #fff;
    overflow: hidden;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .tile:hover:not(:disabled) {
    box-shadow: 0 0 0 2px #a78bfa;
  }
  .tile img {
    max-width: 86%;
    max-height: 86%;
    object-fit: contain;
  }
  .tile.named {
    aspect-ratio: auto;
    background: rgb(255 255 255 / 0.06);
    flex-direction: column;
  }
  .pic {
    width: 100%;
    height: 62px;
    background: #fff;
    color: #475569;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .name {
    padding: 5px 4px;
    font-size: 12px;
    line-height: 1.2;
    font-weight: 600;
    text-align: center;
  }
  .tile:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .tile:focus-visible {
    outline: 2px solid #fff;
    outline-offset: 2px;
  }
</style>
