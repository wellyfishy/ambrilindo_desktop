<!-- Bar above the sheets: what can be changed about the chosen thing. Always as high, also when nothing is chosen. -->
<script lang="ts">
  import ColorPick from "$lib/components/print_design/ColorPick.svelte";
  import Icon, { type IconName } from "$lib/components/print_design/Icon.svelte";
  import Popover from "$lib/components/print_design/Popover.svelte";
  import Slide from "$lib/components/print_design/Slide.svelte";
  import * as cmd from "$lib/print_design/commands";
  import { colorsIn } from "$lib/print_design/colors";
  import { fitCrop } from "$lib/print_design/crop";
  import { hasField } from "$lib/print_design/fields";
  import { boldOf, FONTS, fontName, fontOf, weightFor } from "$lib/print_design/fonts";
  import type { Align } from "$lib/print_design/geometry";
  import type { DesignStore } from "$lib/print_design/store.svelte";
  import { KIND_NAMES, type DesignElement, type ImageElement, type ShapeElement, type TextElement } from "$lib/print_design/types";

  interface Props {
    store: DesignStore;
    logo?: string[];
    /** How many sheets the page takes */
    sheets: number;
    /** Another picture in the same place */
    onreplace: (id: string) => void;
    onblock: () => void;
    onresetPage: () => void;
    /** The page was changed: there is something to go back to. */
    changed: boolean;
  }
  let { store, logo = [], sheets, onreplace, onblock, onresetPage, changed }: Props = $props();

  let list = $derived(store.chosen);
  let page = $derived(store.activePage);
  let free = $derived(list.length > 0 && list.some((e) => !e.locked));
  let texts = $derived(list.filter((e): e is TextElement => e.type === "text"));
  let shapes = $derived(list.filter((e): e is ShapeElement => e.type === "shape"));
  let t = $derived(texts.length && texts.length === list.length ? texts[0] : null);
  let s = $derived(shapes.length && shapes.length === list.length ? shapes[0] : null);
  let img = $derived(list.length === 1 && list[0].type === "image" ? (list[0] as ImageElement) : null);
  let used = $derived(colorsIn(store.design));

  const text = (patch: Partial<TextElement> | ((e: TextElement) => Partial<TextElement>), key = "") => store.update((e) => (e.type === "text" ? { ...e, ...(typeof patch === "function" ? patch(e) : patch) } : e), key);
  const shape = (patch: Partial<ShapeElement>, key = "") => store.update((e) => (e.type === "shape" ? { ...e, ...patch } : e), key);
  const image = (patch: Partial<ImageElement>, key = "") => store.update((e) => (e.type === "image" ? { ...e, ...patch } : e), key);
  const every = (patch: Partial<DesignElement>, key = "") => store.update((e) => ({ ...e, ...patch }) as DesignElement, key);

  const resizeText = (size: number) => {
    const to = Math.max(4, Math.min(300, size));
    if (t) text((e) => ({ size: (e.size * to) / t.size, maxLines: undefined }), "size");
  };
  const ALIGN = { left: "center", center: "right", right: "left" } as const;
  const ALIGN_NAME = { left: "Rata kiri", center: "Rata tengah", right: "Rata kanan" };

  const SHADOWS: { name: string; value?: string }[] = [
    { name: "Tanpa" },
    { name: "Halus", value: "0 0.3mm 0.9mm rgb(0 0 0 / 0.45)" },
    { name: "Tegas", value: "0.5mm 0.5mm 0 rgb(0 0 0 / 0.55)" },
    { name: "Garis tepi", value: outline("#000000") },
    { name: "Tepi putih", value: outline("#ffffff") },
    { name: "Menyala", value: "0 0 1.6mm rgb(250 204 21 / 0.95)" },
  ];
  function outline(c: string) {
    return [[1, 0], [-1, 0], [0, 1], [0, -1], [0.7, 0.7], [-0.7, 0.7], [0.7, -0.7], [-0.7, -0.7]].map(([x, y]) => `${x * 0.35}mm ${y * 0.35}mm 0 ${c}`).join(", ");
  }
  const POSITIONS: { icon: IconName; label: string; how: Align }[] = [
    { icon: "alignLeft", label: "Kiri", how: "left" }, { icon: "alignCenter", label: "Tengah", how: "center" }, { icon: "alignRight", label: "Kanan", how: "right" },
    { icon: "alignTop", label: "Atas", how: "top" }, { icon: "alignMiddle", label: "Tengah", how: "middle" }, { icon: "alignBottom", label: "Bawah", how: "bottom" },
  ];
  let fresh = $derived(t?.auto && texts.length === 1);
</script>

{#snippet toggle(icon: IconName, label: string, on: boolean, run: () => void)}
  <button type="button" class="bar-btn" aria-label={label} title={label} aria-pressed={on} data-on={on || undefined} onclick={run}><Icon name={icon} /></button>
{/snippet}

<div class="no-print shrink-0 h-[52px] px-3 flex items-center gap-1 bg-[#14161b] border-b border-white/[0.08] text-zinc-100 overflow-hidden" data-keep-typing role="toolbar" aria-label="Ubah yang dipilih">
  {#if store.cropping && img}
    <button type="button" class="bar-btn wide" onclick={() => (store.cropping = null)} data-on><Icon name="check" />Selesai</button>
    <span class="sep"></span>
    {#each [["cover", "Penuhi bingkai"], ["contain", "Tampilkan utuh"]] as const as [how, label]}
      <button type="button" class="bar-btn wide" onclick={() => {
        const el = store.sheetEl?.querySelector<HTMLImageElement>(`[data-piece="${CSS.escape(img!.id)}"] img`);
        const pad = (img!.pad ?? 0) * 2;
        if (el?.naturalWidth) image({ crop: fitCrop({ w: img!.w - pad, h: img!.h - pad }, el.naturalWidth / el.naturalHeight, how) });
      }}>{label}</button>
    {/each}
  {:else if !list.length || !page}
    {#if page}
      <span class="px-1.5 text-sm font-bold truncate">{page.name || KIND_NAMES[page.kind]}</span>
      {#if sheets > 1}<span class="h-7 px-2.5 rounded-full bg-violet-500/20 text-violet-200 text-[13px] font-semibold flex items-center whitespace-nowrap">Berlaku untuk {sheets} lembar</span>{/if}
      <span class="flex-1"></span>
      <ColorPick label="Warna kertas" value={page.fill || "#ffffff"} {used} {logo} onpick={(c) => store.setPage(page!.id, { fill: c === "#ffffff" ? undefined : c, elements: store.here }, "paper")} />
      {#if changed}<button type="button" class="bar-btn wide" onclick={onresetPage}><Icon name="turn" />Kembalikan halaman ini</button>{/if}
    {:else if store.loading !== "failed"}
      <span class="px-1.5 text-sm font-semibold text-zinc-300 flex items-center gap-2"><Icon name="pencil" />Klik tulisan atau gambar di lembar untuk mengubahnya</span>
    {/if}
  {:else if !free}
    <span class="px-1.5 text-sm font-semibold flex items-center gap-2"><Icon name="lock" />Terkunci</span>
    <button type="button" class="bar-btn wide" onclick={() => cmd.toggleLock(store)}><Icon name="unlock" />Buka kunci</button>
    {#if img}
      <button type="button" class="bar-btn wide" onclick={() => onreplace(img!.id)}><Icon name="replace" />Ganti gambar</button>
      {#if cmd.isBackground(img, page)}<button type="button" class="bar-btn wide" onclick={() => cmd.fromBackground(store, img!.id)}>Lepas dari latar</button>{/if}
    {/if}
  {:else}
    {#if t}
      <Popover label="Jenis huruf" look="bar-btn wide w-[132px] !justify-between" width={250}>
        {#snippet button()}<span class="truncate" style="font-family: {t!.font.replace(/"/g, "'")}">{fontName(t!.font)}</span><Icon name="down" size={14} />{/snippet}
        <div class="-m-1.5" role="listbox" aria-label="Jenis huruf">
          {#each FONTS as f (f.name)}
            {@const on = fontName(t.font) === f.name}
            <button type="button" role="option" aria-selected={on} data-first={on || undefined} onclick={() => text((e) => ({ font: f.stack, weight: weightFor(f, e.weight), italic: f.italic ? e.italic : undefined }))} class="w-full h-10 px-2.5 rounded-lg flex items-center gap-2 text-[17px] text-left cursor-pointer hover:bg-white/[0.1] {on ? 'bg-violet-500/25' : ''}" style="font-family: {f.stack};"><span class="flex-1 truncate">{f.name}</span>{#if on}<Icon name="check" />{/if}</button>
          {/each}
        </div>
      </Popover>
      <div class="flex items-center h-9 rounded-lg border border-white/[0.16]" role="group" aria-label="Ukuran huruf">
        <button type="button" class="step" aria-label="Kecilkan huruf" title="Kecilkan huruf" onclick={() => resizeText(Math.ceil(t!.size - 1))}><Icon name="minus" size={14} /></button>
        <input type="text" inputmode="decimal" aria-label="Ukuran huruf" value={Math.round(t.size * 10) / 10} onchange={(e) => { const n = parseFloat(e.currentTarget.value.replace(",", ".")); if (n > 0) resizeText(n); e.currentTarget.value = String(Math.round((t?.size ?? 0) * 10) / 10); }} onkeydown={(e) => e.key === "Enter" && e.currentTarget.blur()} class="w-10 h-full bg-transparent text-center text-sm font-bold tabular-nums outline-none focus:bg-white/[0.1]" />
        <button type="button" class="step" aria-label="Besarkan huruf" title="Besarkan huruf" onclick={() => resizeText(Math.floor(t!.size + 1))}><Icon name="plus" size={14} /></button>
      </div>
      <ColorPick label="Warna huruf" kind="text" value={t.color} {used} {logo} onpick={(c) => c && text({ color: c }, "color")} />
      {@render toggle("bold", "Tebal", t.weight >= 600, () => text((e) => ({ weight: boldOf(e.font, t!.weight) })))}
      {#if fontOf(t.font)?.italic !== undefined || t.italic}{@render toggle("italic", "Miring", !!t.italic, () => text({ italic: !t!.italic || undefined }))}{/if}
      <button type="button" class="bar-btn" aria-label={ALIGN_NAME[t.align]} title={ALIGN_NAME[t.align]} onclick={() => text({ align: ALIGN[t!.align] })}><Icon name={t.align} /></button>
      <Popover label="Jarak huruf dan baris" width={250}>
        {#snippet button()}<Icon name="spacing" />{/snippet}
        <div class="space-y-4">
          <Slide label="Jarak huruf" min={-10} max={60} value={Math.round((t.spacing ?? 0) * 100)} oninput={(v) => text({ spacing: v / 100 || undefined }, "spacing")} />
          <Slide label="Jarak baris" min={0.8} max={2.5} step={0.05} value={t.line} oninput={(v) => text({ line: v }, "line")} />
          {#if (fontOf(t.font)?.weights.length ?? 0) > 2}
            {@const w = fontOf(t.font)!.weights}
            <Slide label="Ketebalan" min={0} max={w.length - 1} value={Math.max(0, w.indexOf(weightFor(fontOf(t.font)!, t.weight)))} shown={String(t.weight)} oninput={(v) => text({ weight: w[v] }, "weight")} />
          {/if}
          <div class="grid grid-cols-2 gap-2">
            <button type="button" class="chip" aria-pressed={!!t.caps} onclick={() => text({ caps: !t!.caps || undefined })}>HURUF BESAR</button>
            <button type="button" class="chip underline" aria-pressed={!!t.underline} onclick={() => text({ underline: !t!.underline || undefined })}>Garis bawah</button>
          </div>
        </div>
      </Popover>
      <Popover label="Efek" width={270} pressed={!!t.shadow || !!t.fill}>
        {#snippet button()}<Icon name="effect" />{/snippet}
        <div class="space-y-4">
          <div class="grid grid-cols-3 gap-2">
            {#each SHADOWS as x (x.name)}
              <button type="button" class="chip !h-16 flex-col gap-0.5" aria-pressed={(t.shadow ?? "") === (x.value ?? "")} onclick={() => text({ shadow: x.value })}><span class="text-xl font-black leading-none {x.name === 'Tepi putih' ? 'text-black' : 'text-white'}" style="text-shadow: {(x.value ?? 'none').replaceAll('mm', 'mm')};">Ag</span><span class="text-xs">{x.name}</span></button>
            {/each}
          </div>
          <ColorPick label="Warna di belakang tulisan" wide none="Tanpa warna" value={t.fill} {used} {logo} onpick={(c) => text((e) => (c ? { fill: c, hug: e.hug ?? true, pad: e.pad ?? [e.size * 0.05, e.size * 0.13], radius: e.radius } : { fill: undefined }), "fill")} />
          {#if t.fill}
            <Slide label="Sudut bulat" min={0} max={10} step={0.5} value={t.radius ?? 0} oninput={(v) => text({ radius: v || undefined }, "radius")} />
            <Slide label="Ruang di tepi" min={0} max={10} step={0.25} value={t.pad?.[1] ?? 0} oninput={(v) => text({ pad: [v * 0.4, v] }, "pad")} />
            <button type="button" class="chip w-full" aria-pressed={!t.hug} onclick={() => text({ hug: !t!.hug })}>Selebar kotak teks</button>
          {/if}
        </div>
      </Popover>
      {#if fresh}
        <button type="button" class="bar-btn wide" title="Tulisan mengikuti data event lagi" onclick={() => text((e) => (e.auto ? { text: e.auto, auto: undefined } : {}))}><Icon name="link" />Ikuti data event</button>
      {:else if texts.length === 1 && hasField(t.text)}
        <span class="ml-1.5 text-violet-200 text-[13px] font-semibold flex items-center gap-1.5 whitespace-nowrap"><Icon name="link" size={16} />Dari data event</span>
      {/if}
    {:else if img}
      <button type="button" class="bar-btn wide" onclick={() => onreplace(img!.id)}><Icon name="replace" />Ganti</button>
      <button type="button" class="bar-btn wide" onclick={() => (store.ask = img!.id)}><Icon name="crop" />Potong</button>
      <button type="button" class="bar-btn wide" onclick={() => cmd.asBackground(store, img!.id)}><Icon name="background" />Jadikan latar</button>
      {@render toggle("flip", "Balik kiri kanan", !!img.flip, () => image({ flip: !img!.flip || undefined }))}
      <Popover label="Bingkai" width={250} pressed={!!img.fill || !!img.radius || !!img.shadow}>
        {#snippet button()}<Icon name="round" />{/snippet}
        <div class="space-y-4">
          <Slide label="Sudut bulat" min={0} max={Math.max(1, Math.min(img.w, img.h) / 2)} step={0.5} value={img.radius ?? 0} oninput={(v) => image({ radius: v || undefined }, "radius")} />
          <Slide label="Jarak ke tepi" min={0} max={12} step={0.5} value={img.pad ?? 0} oninput={(v) => image({ pad: v || undefined }, "pad")} />
          <ColorPick label="Warna di belakang" wide none="Tanpa warna" value={img.fill} {used} {logo} onpick={(c) => image({ fill: c }, "fill")} />
          <button type="button" class="chip w-full" aria-pressed={!!img.shadow} onclick={() => image({ shadow: img!.shadow ? undefined : "0 0.93mm 2.78mm rgb(0 0 0 / 0.55)" })}>Bayangan</button>
        </div>
      </Popover>
    {:else if s}
      <ColorPick label="Warna isi" none="Tanpa isi" value={s.fill} {used} {logo} onpick={(c) => shape({ fill: c, ...(c ? {} : { fill2: undefined, stroke: s!.stroke ?? "#0f172a", strokeW: s!.strokeW ?? 0.8 }) }, "fill")} />
      <ColorPick label="Garis tepi" kind="line" none="Tanpa garis" value={s.stroke} {used} {logo} onpick={(c) => shape({ stroke: c, strokeW: c ? (s!.strokeW ?? 0.8) : undefined }, "stroke")} />
      <Popover label="Bentuk" width={250}>
        {#snippet button()}<Icon name="round" />{/snippet}
        <div class="space-y-4">
          {#if s.shape === "rect"}<Slide label="Sudut bulat" min={0} max={Math.max(1, Math.min(s.w, s.h, 80) / 2)} step={0.5} value={s.radius ?? 0} oninput={(v) => shape({ radius: v || undefined }, "radius")} />{/if}
          {#if s.stroke}
            <Slide label="Tebal garis" min={0.2} max={10} step={0.2} unit=" mm" value={s.strokeW ?? 0.8} oninput={(v) => shape({ strokeW: v }, "strokeW")} />
            <button type="button" class="chip w-full" aria-pressed={!!s.dash} onclick={() => shape({ dash: !s!.dash || undefined })}>Garis putus-putus</button>
          {/if}
          {#if s.fill}
            <ColorPick label="Bergradasi ke" wide none="Satu warna" value={s.fill2} {used} {logo} onpick={(c) => shape({ fill2: c, angle: s!.angle ?? 90 }, "fill2")} />
            {#if s.fill2}<Slide label="Arah" min={0} max={360} step={15} unit="°" value={s.angle ?? 90} oninput={(v) => shape({ angle: v }, "angle")} />{/if}
          {/if}
          <div class="grid grid-cols-2 gap-2">
            <button type="button" class="chip" aria-pressed={!!s.flip} onclick={() => shape({ flip: !s!.flip || undefined })}>Balik</button>
            <button type="button" class="chip" aria-pressed={!!s.shadow} onclick={() => shape({ shadow: !s!.shadow || undefined })}>Bayangan</button>
          </div>
        </div>
      </Popover>
    {:else if list.length === 1 && list[0].type === "data"}
      <button type="button" class="bar-btn wide" onclick={onblock}><Icon name="table" />Atur isi</button>
    {:else}
      <span class="px-1.5 text-sm font-bold">{list.length} dipilih</span>
      {#if texts.length}<ColorPick label="Warna huruf" kind="text" value={texts[0].color} {used} {logo} onpick={(c) => c && text({ color: c }, "color")} />{/if}
      {#if shapes.length}<ColorPick label="Warna isi" value={shapes[0].fill} {used} {logo} onpick={(c) => shape({ fill: c }, "fill")} />{/if}
    {/if}

    <span class="flex-1"></span>
    <Popover label="Tembus pandang" width={230}>
      {#snippet button()}<Icon name="opacity" />{/snippet}
      <Slide label="Tembus pandang" min={0} max={95} unit="%" value={Math.round((1 - (list[0].opacity ?? 1)) * 100)} oninput={(v) => every({ opacity: v ? 1 - v / 100 : undefined }, "opacity")} />
    </Popover>
    <Popover label="Posisi" width={270} look="bar-btn wide">
      {#snippet button()}<Icon name="position" />Posisi{/snippet}
      <div class="space-y-3">
        <div class="grid grid-cols-3 gap-2">
          {#each POSITIONS as p (p.how)}<button type="button" class="chip !h-14 flex-col gap-1" onclick={() => cmd.align(store, p.how)}><Icon name={p.icon} /><span class="text-xs">{p.label}</span></button>{/each}
        </div>
        {#if list.length > 2}
          <div class="grid grid-cols-2 gap-2">
            <button type="button" class="chip gap-2" onclick={() => cmd.distribute(store, "x")}><Icon name="spreadX" />Rata mendatar</button>
            <button type="button" class="chip gap-2" onclick={() => cmd.distribute(store, "y")}><Icon name="spreadY" />Rata tegak</button>
          </div>
        {/if}
        <div class="grid grid-cols-2 gap-2 pt-3 border-t border-white/[0.1]">
          {#each [["forward", "Maju"], ["backward", "Mundur"], ["toFront", "Paling depan"], ["toBack", "Paling belakang"]] as const as [icon, label]}
            <button type="button" class="chip gap-2 !justify-start !px-2.5" onclick={() => cmd.order(store, icon === "toFront" ? "front" : icon === "toBack" ? "back" : icon)}><Icon name={icon} />{label}</button>
          {/each}
        </div>
      </div>
    </Popover>
  {/if}
</div>

<style>
  .sep {
    width: 1px;
    height: 24px;
    margin: 0 4px;
    background: rgb(255 255 255 / 0.14);
  }
  .step {
    width: 28px;
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
  }
  .step:hover {
    background: rgb(255 255 255 / 0.1);
  }
</style>
