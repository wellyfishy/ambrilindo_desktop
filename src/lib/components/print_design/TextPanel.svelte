<!-- Adds text: plain, ready-made looks, and what the event itself says. -->
<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import { TEXT_FIELDS, fillText, type SheetFields } from "$lib/print_design/fields";
  import { inkOn } from "$lib/print_design/colors";
  import { FAMILY, inkFor, put, shape, words } from "$lib/print_design/make";
  import type { DesignStore } from "$lib/print_design/store.svelte";
  import type { DesignElement, TextElement } from "$lib/print_design/types";

  let { store, fields, logo = [] }: { store: DesignStore; fields: SheetFields; logo?: string[] } = $props();
  let main = $derived(logo[0] ?? "#b91c1c");

  function add(make: (ink: string) => DesignElement[], type = false) {
    if (!store.openInView()) return;
    const list = make(inkFor(store));
    if (put(store, list) && type) store.ask = list[0].id;
  }
  const BASIC: { label: string; look: string; make: Partial<TextElement> }[] = $derived([
    { label: t("Tambah judul"), look: "text-[26px] font-black", make: { text: t("Judul"), size: 36, weight: 900, line: 1.1, w: 150, h: 14 } },
    { label: t("Tambah subjudul"), look: "text-lg font-bold", make: { text: t("Subjudul"), size: 20, weight: 700, line: 1.2, w: 120, h: 9 } },
    { label: t("Tambah teks biasa"), look: "text-sm", make: { text: t("Tulis di sini"), size: 11, weight: 400, line: 1.4, w: 80, h: 6 } },
  ]);
  let READY = $derived<{ name: string; make: (ink: string) => DesignElement[] }[]>([
    { name: t("Pita"), make: () => [shape("slant", { x: 0, y: 0, w: 110, h: 16, fill: main }), words(t("JUARA UMUM", { ctx: "pita" }), { x: 0, y: 2.6, w: 110, h: 11, font: FAMILY.oswald, weight: 700, size: 24, line: 1.05, color: inkOn(main), spacing: 0.04 })] },
    { name: t("Garis ganda"), make: (ink) => [shape("rect", { x: 0, y: 0, w: 90, h: 0.8, fill: main }), words(t("KEJUARAAN KARATE"), { x: 0, y: 3, w: 90, h: 8, font: FAMILY.oswald, weight: 600, size: 18, line: 1.1, color: ink, spacing: 0.12 }), shape("rect", { x: 0, y: 13, w: 90, h: 0.8, fill: main })] },
    { name: t("Tegas"), make: () => [words(t("OSU!"), { x: 0, y: 0, w: 90, h: 28, font: FAMILY.impact, weight: 400, size: 72, line: 1.05, color: main, shadow: "0.8mm 0.8mm 0 #0f172a", italic: true })] },
    { name: t("Stempel"), make: () => [shape("ring", { x: 14, y: 0, w: 42, h: 42, fill: main }), words(t("RESMI"), { x: 14, y: 16.3, w: 42, h: 10, font: FAMILY.oswald, weight: 700, size: 22, line: 1.05, color: main, spacing: 0.06 })] },
    { name: t("Label"), make: () => [words(t("BABAK FINAL"), { x: 0, y: 0, w: 70, h: 10, font: FAMILY.inter, weight: 800, size: 14, line: 1.3, color: inkOn(main), fill: main, hug: true, pad: [1.4, 5], radius: 6 })] },
    { name: t("Tanda tangan"), make: (ink) => [words(t("Ketua Panitia"), { x: 0, y: 0, w: 60, h: 6, size: 11, color: ink }), shape("rect", { x: 5, y: 26, w: 50, h: 0.35, fill: ink }), words(t("Nama lengkap"), { x: 0, y: 27, w: 60, h: 6, size: 11, weight: 700, color: ink })] },
  ]);
  const GROUPS = $derived([["event", t("Dari data event")], ["hasil", t("Dari hasil")], ["halaman", t("Halaman", { ctx: "panel" })]] as const);
  const field = (name: string) => add((ink) => [words(`{${name}}`, { size: 16, weight: 700, w: 130, h: 7.2, color: ink })]);
  const bits = $derived(READY.map((r) => ({ name: r.name, list: r.make("#f4f4f5") })));
</script>

<div class="space-y-2">
  {#each BASIC as b (b.label)}
    <button type="button" onclick={() => add((ink) => [words(b.make.text!, { ...b.make, color: ink })], true)} class="w-full h-14 rounded-xl bg-white/[0.06] hover:bg-white/[0.13] transition-colors cursor-pointer text-white {b.look}">{b.label}</button>
  {/each}
</div>

<h3 class="panel-title">{t("Gaya siap pakai")}</h3>
<div class="grid grid-cols-2 gap-2">
  {#each bits as r, i (r.name)}
    {@const w = Math.max(...r.list.map((e) => e.x + e.w))}
    {@const h = Math.max(...r.list.map((e) => e.y + e.h))}
    <button type="button" onclick={() => add(READY[i].make)} aria-label={t("Tambah {name}", { name: r.name })} title={r.name} class="h-20 rounded-xl bg-white/[0.06] hover:bg-white/[0.13] transition-colors cursor-pointer flex items-center justify-center overflow-hidden">
      <!-- The real thing, small -->
      <span class="relative block shrink-0" style="width: {w}mm; height: {h}mm; zoom: {Math.min(108 / (w * 3.78), 58 / (h * 3.78))};">
        {#each r.list as e (e.id)}{@render bit(e)}{/each}
      </span>
    </button>
  {/each}
</div>

{#each GROUPS as [key, title] (key)}
  <h3 class="panel-title">{title}</h3>
  <div class="space-y-1">
    {#each TEXT_FIELDS.filter((f) => f.group === key) as f (f.name)}
      {@const now = f.group === "halaman" ? "1" : fillText(`{${f.name}}`, fields)}
      <button type="button" onclick={() => field(f.name)} disabled={!now.trim()} class="w-full min-h-10 px-3 py-1.5 rounded-lg bg-white/[0.05] hover:bg-white/[0.12] transition-colors text-left cursor-pointer disabled:opacity-45 disabled:cursor-default">
        <span class="block text-sm font-semibold text-white truncate">{now.trim() || f.label}</span>
        <span class="block text-xs text-zinc-300">{now.trim() ? f.label : t("Belum diisi")}</span>
      </button>
    {/each}
  </div>
{/each}

{#snippet bit(e: DesignElement)}
  <span class="absolute" style="left: {e.x}mm; top: {e.y}mm; width: {e.w}mm; {e.type === 'shape' ? `height: ${e.h}mm;` : ''}">
    {#if e.type === "shape"}<DesignShape shape={e} />{:else if e.type === "text"}<span class="block" style="{textStyle(e)} font-size: {e.size}pt; text-shadow: {e.shadow ?? 'none'};">{#if e.fill && e.hug}<span class="inline-block" style={hugStyle(e)}>{e.text}</span>{:else}{e.text}{/if}</span>{/if}
  </span>
{/snippet}

<script lang="ts" module>
  import DesignShape from "$lib/components/print_design/DesignShape.svelte";
  import { hugStyle, textStyle } from "$lib/print_design/text_style";
</script>
