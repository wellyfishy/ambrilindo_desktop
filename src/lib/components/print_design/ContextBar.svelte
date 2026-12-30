<!-- Bar above the sheets: what can be changed about the chosen thing. Always as high, also when nothing is chosen. -->
<script lang="ts">
  import { t } from "$lib/i18n.svelte";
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
  let words = $derived(texts.length && texts.length === list.length ? texts[0] : null);
  let s = $derived(shapes.length && shapes.length === list.length ? shapes[0] : null);
  let img = $derived(list.length === 1 && list[0].type === "image" ? (list[0] as ImageElement) : null);
  let used = $derived(colorsIn(store.design));

  const text = (patch: Partial<TextElement> | ((e: TextElement) => Partial<TextElement>), key = "") => store.update((e) => (e.type === "text" ? { ...e, ...(typeof patch === "function" ? patch(e) : patch) } : e), key);
  const shape = (patch: Partial<ShapeElement>, key = "") => store.update((e) => (e.type === "shape" ? { ...e, ...patch } : e), key);
  const image = (patch: Partial<ImageElement>, key = "") => store.update((e) => (e.type === "image" ? { ...e, ...patch } : e), key);
  const every = (patch: Partial<DesignElement>, key = "") => store.update((e) => ({ ...e, ...patch }) as DesignElement, key);

  const resizeText = (size: number) => {
    const to = Math.max(4, Math.min(300, size));
    if (words) text((e) => ({ size: (e.size * to) / words.size, maxLines: undefined }), "size");
  };
  const ALIGN = { left: "center", center: "right", right: "left" } as const;
  const ALIGN_NAME = $derived({ left: t("Rata kiri"), center: t("Rata tengah"), right: t("Rata kanan") });

  const SHADOWS: { name: string; value?: string }[] = $derived([
    { name: t("Tanpa", { ctx: "efek" }) },
    { name: t("Halus"), value: "0 0.3mm 0.9mm rgb(0 0 0 / 0.45)" },
    { name: t("Tegas"), value: "0.5mm 0.5mm 0 rgb(0 0 0 / 0.55)" },
    { name: t("Garis tepi"), value: outline("#000000") },
    { name: t("Tepi putih"), value: outline("#ffffff") },
    { name: t("Menyala"), value: "0 0 1.6mm rgb(250 204 21 / 0.95)" },
  ]);
  function outline(c: string) {
    return [[1, 0], [-1, 0], [0, 1], [0, -1], [0.7, 0.7], [-0.7, 0.7], [0.7, -0.7], [-0.7, -0.7]].map(([x, y]) => `${x * 0.35}mm ${y * 0.35}mm 0 ${c}`).join(", ");
  }
  const POSITIONS: { icon: IconName; label: string; how: Align }[] = $derived([
    { icon: "alignLeft", label: t("Kiri"), how: "left" }, { icon: "alignCenter", label: t("Tengah"), how: "center" }, { icon: "alignRight", label: t("Kanan"), how: "right" },
    { icon: "alignTop", label: t("Atas"), how: "top" }, { icon: "alignMiddle", label: t("Tengah"), how: "middle" }, { icon: "alignBottom", label: t("Bawah"), how: "bottom" },
  ]);
  let fresh = $derived(words?.auto && texts.length === 1);
</script>

{#snippet toggle(icon: IconName, label: string, on: boolean, run: () => void)}
  <button type="button" class="bar-btn" aria-label={label} title={label} aria-pressed={on} data-on={on || undefined} onclick={run}><Icon name={icon} /></button>
{/snippet}

<div class="no-print shrink-0 h-[52px] px-3 flex items-center gap-1 bg-[#14161b] border-b border-white/[0.08] text-zinc-100 overflow-hidden" data-keep-typing role="toolbar" aria-label={t("Ubah yang dipilih")}>
  {#if store.cropping && img}
    <button type="button" class="bar-btn wide" onclick={() => (store.cropping = null)} data-on><Icon name="check" />{t("Selesai", { ctx: "tombol" })}</button>
    <span class="sep"></span>
    {#each [["cover", t("Penuhi bingkai")], ["contain", t("Tampilkan utuh")]] as const as [how, label]}
      <button type="button" class="bar-btn wide" onclick={() => {
        const el = store.sheetEl?.querySelector<HTMLImageElement>(`[data-piece="${CSS.escape(img!.id)}"] img`);
        const pad = (img!.pad ?? 0) * 2;
        if (el?.naturalWidth) image({ crop: fitCrop({ w: img!.w - pad, h: img!.h - pad }, el.naturalWidth / el.naturalHeight, how) });
      }}>{label}</button>
    {/each}
  {:else if !list.length || !page}
    {#if page}
      <span class="px-1.5 text-sm font-bold truncate">{page.name || KIND_NAMES[page.kind]}</span>
      {#if sheets > 1}<span class="h-7 px-2.5 rounded-full bg-violet-500/20 text-violet-200 text-[13px] font-semibold flex items-center whitespace-nowrap">{t("Berlaku untuk {n} lembar", { n: sheets })}</span>{/if}
      <span class="flex-1"></span>
      <ColorPick label={t("Warna kertas")} value={page.fill || "#ffffff"} {used} {logo} onpick={(c) => store.setPage(page!.id, { fill: c === "#ffffff" ? undefined : c, elements: store.here }, "paper")} />
      {#if changed}<button type="button" class="bar-btn wide" onclick={onresetPage}><Icon name="turn" />{t("Kembalikan halaman ini")}</button>{/if}
    {:else if store.loading !== "failed"}
      <span class="px-1.5 text-sm font-semibold text-zinc-300 flex items-center gap-2"><Icon name="pencil" />{t("Klik tulisan atau gambar di lembar untuk mengubahnya")}</span>
    {/if}
  {:else if !free}
    <span class="px-1.5 text-sm font-semibold flex items-center gap-2"><Icon name="lock" />{t("Terkunci")}</span>
    <button type="button" class="bar-btn wide" onclick={() => cmd.toggleLock(store)}><Icon name="unlock" />{t("Buka kunci")}</button>
    {#if img}
      <button type="button" class="bar-btn wide" onclick={() => onreplace(img!.id)}><Icon name="replace" />{t("Ganti gambar")}</button>
      {#if cmd.isBackground(img, page)}<button type="button" class="bar-btn wide" onclick={() => cmd.fromBackground(store, img!.id)}>{t("Lepas dari latar")}</button>{/if}
    {/if}
  {:else}
    {#if words}
      <Popover label={t("Jenis huruf")} look="bar-btn wide w-[132px] !justify-between" width={250}>
        {#snippet button()}<span class="truncate" style="font-family: {words!.font.replace(/"/g, "'")}">{fontName(words!.font)}</span><Icon name="down" size={14} />{/snippet}
        <div class="-m-1.5" role="listbox" aria-label={t("Jenis huruf")}>
          {#each FONTS as f (f.name)}
            {@const on = fontName(words.font) === f.name}
            <button type="button" role="option" aria-selected={on} data-first={on || undefined} onclick={() => text((e) => ({ font: f.stack, weight: weightFor(f, e.weight), italic: f.italic ? e.italic : undefined }))} class="w-full h-10 px-2.5 rounded-lg flex items-center gap-2 text-[17px] text-left cursor-pointer hover:bg-white/[0.1] {on ? 'bg-violet-500/25' : ''}" style="font-family: {f.stack};"><span class="flex-1 truncate">{f.name}</span>{#if on}<Icon name="check" />{/if}</button>
          {/each}
        </div>
      </Popover>
      <div class="flex items-center h-9 rounded-lg border border-white/[0.16]" role="group" aria-label={t("Ukuran huruf")}>
        <button type="button" class="step" aria-label={t("Kecilkan huruf")} title={t("Kecilkan huruf")} onclick={() => resizeText(Math.ceil(words!.size - 1))}><Icon name="minus" size={14} /></button>
        <input type="text" inputmode="decimal" aria-label={t("Ukuran huruf")} value={Math.round(words.size * 10) / 10} onchange={(e) => { const n = parseFloat(e.currentTarget.value.replace(",", ".")); if (n > 0) resizeText(n); e.currentTarget.value = String(Math.round((words?.size ?? 0) * 10) / 10); }} onkeydown={(e) => e.key === "Enter" && e.currentTarget.blur()} class="w-10 h-full bg-transparent text-center text-sm font-bold tabular-nums outline-none focus:bg-white/[0.1]" />
        <button type="button" class="step" aria-label={t("Besarkan huruf")} title={t("Besarkan huruf")} onclick={() => resizeText(Math.floor(words!.size + 1))}><Icon name="plus" size={14} /></button>
      </div>
      <ColorPick label={t("Warna huruf")} kind="text" value={words.color} {used} {logo} onpick={(c) => c && text({ color: c }, "color")} />
      {@render toggle("bold", t("Tebal"), words.weight >= 600, () => text((e) => ({ weight: boldOf(e.font, words!.weight) })))}
      {#if fontOf(words.font)?.italic !== undefined || words.italic}{@render toggle("italic", t("Miring"), !!words.italic, () => text({ italic: !words!.italic || undefined }))}{/if}
      <button type="button" class="bar-btn" aria-label={ALIGN_NAME[words.align]} title={ALIGN_NAME[words.align]} onclick={() => text({ align: ALIGN[words!.align] })}><Icon name={words.align} /></button>
      <Popover label={t("Jarak huruf dan baris")} width={250}>
        {#snippet button()}<Icon name="spacing" />{/snippet}
        <div class="space-y-4">
          <Slide label={t("Jarak huruf")} min={-10} max={60} value={Math.round((words.spacing ?? 0) * 100)} oninput={(v) => text({ spacing: v / 100 || undefined }, "spacing")} />
          <Slide label={t("Jarak baris")} min={0.8} max={2.5} step={0.05} value={words.line} oninput={(v) => text({ line: v }, "line")} />
          {#if (fontOf(words.font)?.weights.length ?? 0) > 2}
            {@const w = fontOf(words.font)!.weights}
            <Slide label={t("Ketebalan")} min={0} max={w.length - 1} value={Math.max(0, w.indexOf(weightFor(fontOf(words.font)!, words.weight)))} shown={String(words.weight)} oninput={(v) => text({ weight: w[v] }, "weight")} />
          {/if}
          <div class="grid grid-cols-2 gap-2">
            <button type="button" class="chip" aria-pressed={!!words.caps} onclick={() => text({ caps: !words!.caps || undefined })}>{t("HURUF BESAR")}</button>
            <button type="button" class="chip underline" aria-pressed={!!words.underline} onclick={() => text({ underline: !words!.underline || undefined })}>{t("Garis bawah")}</button>
          </div>
        </div>
      </Popover>
      <Popover label={t("Efek")} width={270} pressed={!!words.shadow || !!words.fill}>
        {#snippet button()}<Icon name="effect" />{/snippet}
        <div class="space-y-4">
          <div class="grid grid-cols-3 gap-2">
            {#each SHADOWS as x (x.name)}
              <button type="button" class="chip !h-16 flex-col gap-0.5" aria-pressed={(words.shadow ?? "") === (x.value ?? "")} onclick={() => text({ shadow: x.value })}><span class="text-xl font-black leading-none {x.name === 'Tepi putih' ? 'text-black' : 'text-white'}" style="text-shadow: {(x.value ?? 'none').replaceAll('mm', 'mm')};">Ag</span><span class="text-xs">{x.name}</span></button>
            {/each}
          </div>
          <ColorPick label={t("Warna di belakang tulisan")} wide none={t("Tanpa warna")} value={words.fill} {used} {logo} onpick={(c) => text((e) => (c ? { fill: c, hug: e.hug ?? true, pad: e.pad ?? [e.size * 0.05, e.size * 0.13], radius: e.radius } : { fill: undefined }), "fill")} />
          {#if words.fill}
            <Slide label={t("Sudut bulat")} min={0} max={10} step={0.5} value={words.radius ?? 0} oninput={(v) => text({ radius: v || undefined }, "radius")} />
            <Slide label={t("Ruang di tepi")} min={0} max={10} step={0.25} value={words.pad?.[1] ?? 0} oninput={(v) => text({ pad: [v * 0.4, v] }, "pad")} />
            <button type="button" class="chip w-full" aria-pressed={!words.hug} onclick={() => text({ hug: !words!.hug })}>{t("Selebar kotak teks")}</button>
          {/if}
        </div>
      </Popover>
      {#if fresh}
        <button type="button" class="bar-btn wide" title={t("Tulisan mengikuti data event lagi")} onclick={() => text((e) => (e.auto ? { text: e.auto, auto: undefined } : {}))}><Icon name="link" />{t("Ikuti data event")}</button>
      {:else if texts.length === 1 && hasField(words.text)}
        <span class="ml-1.5 text-violet-200 text-[13px] font-semibold flex items-center gap-1.5 whitespace-nowrap"><Icon name="link" size={16} />{t("Dari data event")}</span>
      {/if}
    {:else if img}
      <button type="button" class="bar-btn wide" onclick={() => onreplace(img!.id)}><Icon name="replace" />{t("Ganti")}</button>
      <button type="button" class="bar-btn wide" onclick={() => (store.ask = img!.id)}><Icon name="crop" />{t("Potong")}</button>
      <button type="button" class="bar-btn wide" onclick={() => cmd.asBackground(store, img!.id)}><Icon name="background" />{t("Jadikan latar")}</button>
      {@render toggle("flip", t("Balik kiri kanan"), !!img.flip, () => image({ flip: !img!.flip || undefined }))}
      <Popover label={t("Bingkai")} width={250} pressed={!!img.fill || !!img.radius || !!img.shadow}>
        {#snippet button()}<Icon name="round" />{/snippet}
        <div class="space-y-4">
          <Slide label={t("Sudut bulat")} min={0} max={Math.max(1, Math.min(img.w, img.h) / 2)} step={0.5} value={img.radius ?? 0} oninput={(v) => image({ radius: v || undefined }, "radius")} />
          <Slide label={t("Jarak ke tepi")} min={0} max={12} step={0.5} value={img.pad ?? 0} oninput={(v) => image({ pad: v || undefined }, "pad")} />
          <ColorPick label={t("Warna di belakang")} wide none={t("Tanpa warna")} value={img.fill} {used} {logo} onpick={(c) => image({ fill: c }, "fill")} />
          <button type="button" class="chip w-full" aria-pressed={!!img.shadow} onclick={() => image({ shadow: img!.shadow ? undefined : "0 0.93mm 2.78mm rgb(0 0 0 / 0.55)" })}>{t("Bayangan")}</button>
        </div>
      </Popover>
    {:else if s}
      <ColorPick label={t("Warna isi")} none={t("Tanpa isi")} value={s.fill} {used} {logo} onpick={(c) => shape({ fill: c, ...(c ? {} : { fill2: undefined, stroke: s!.stroke ?? "#0f172a", strokeW: s!.strokeW ?? 0.8 }) }, "fill")} />
      <ColorPick label={t("Garis tepi")} kind="line" none={t("Tanpa garis")} value={s.stroke} {used} {logo} onpick={(c) => shape({ stroke: c, strokeW: c ? (s!.strokeW ?? 0.8) : undefined }, "stroke")} />
      <Popover label={t("Bentuk")} width={250}>
        {#snippet button()}<Icon name="round" />{/snippet}
        <div class="space-y-4">
          {#if s.shape === "rect"}<Slide label={t("Sudut bulat")} min={0} max={Math.max(1, Math.min(s.w, s.h, 80) / 2)} step={0.5} value={s.radius ?? 0} oninput={(v) => shape({ radius: v || undefined }, "radius")} />{/if}
          {#if s.stroke}
            <Slide label={t("Tebal garis")} min={0.2} max={10} step={0.2} unit=" mm" value={s.strokeW ?? 0.8} oninput={(v) => shape({ strokeW: v }, "strokeW")} />
            <button type="button" class="chip w-full" aria-pressed={!!s.dash} onclick={() => shape({ dash: !s!.dash || undefined })}>{t("Garis putus-putus")}</button>
          {/if}
          {#if s.fill}
            <ColorPick label={t("Bergradasi ke")} wide none={t("Satu warna")} value={s.fill2} {used} {logo} onpick={(c) => shape({ fill2: c, angle: s!.angle ?? 90 }, "fill2")} />
            {#if s.fill2}<Slide label={t("Arah")} min={0} max={360} step={15} unit="°" value={s.angle ?? 90} oninput={(v) => shape({ angle: v }, "angle")} />{/if}
          {/if}
          <div class="grid grid-cols-2 gap-2">
            <button type="button" class="chip" aria-pressed={!!s.flip} onclick={() => shape({ flip: !s!.flip || undefined })}>{t("Balik")}</button>
            <button type="button" class="chip" aria-pressed={!!s.shadow} onclick={() => shape({ shadow: !s!.shadow || undefined })}>{t("Bayangan")}</button>
          </div>
        </div>
      </Popover>
    {:else if list.length === 1 && list[0].type === "data"}
      <button type="button" class="bar-btn wide" onclick={onblock}><Icon name="table" />{t("Atur isi")}</button>
    {:else}
      <span class="px-1.5 text-sm font-bold">{t("{n} dipilih", { n: list.length })}</span>
      {#if texts.length}<ColorPick label={t("Warna huruf")} kind="text" value={texts[0].color} {used} {logo} onpick={(c) => c && text({ color: c }, "color")} />{/if}
      {#if shapes.length}<ColorPick label={t("Warna isi")} value={shapes[0].fill} {used} {logo} onpick={(c) => shape({ fill: c }, "fill")} />{/if}
    {/if}

    <span class="flex-1"></span>
    <Popover label={t("Tembus pandang")} width={230}>
      {#snippet button()}<Icon name="opacity" />{/snippet}
      <Slide label={t("Tembus pandang")} min={0} max={95} unit="%" value={Math.round((1 - (list[0].opacity ?? 1)) * 100)} oninput={(v) => every({ opacity: v ? 1 - v / 100 : undefined }, "opacity")} />
    </Popover>
    <Popover label={t("Posisi")} width={270} look="bar-btn wide">
      {#snippet button()}<Icon name="position" />{t("Posisi")}{/snippet}
      <div class="space-y-3">
        <div class="grid grid-cols-3 gap-2">
          {#each POSITIONS as p (p.how)}<button type="button" class="chip !h-14 flex-col gap-1" onclick={() => cmd.align(store, p.how)}><Icon name={p.icon} /><span class="text-xs">{p.label}</span></button>{/each}
        </div>
        {#if list.length > 2}
          <div class="grid grid-cols-2 gap-2">
            <button type="button" class="chip gap-2" onclick={() => cmd.distribute(store, "x")}><Icon name="spreadX" />{t("Rata mendatar")}</button>
            <button type="button" class="chip gap-2" onclick={() => cmd.distribute(store, "y")}><Icon name="spreadY" />{t("Rata tegak")}</button>
          </div>
        {/if}
        <div class="grid grid-cols-2 gap-2 pt-3 border-t border-white/[0.1]">
          {#each [["forward", t("Maju")], ["backward", t("Mundur")], ["toFront", t("Paling depan")], ["toBack", t("Paling belakang")]] as const as [icon, label]}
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
