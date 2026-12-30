<!-- Adds lines, shapes and ready-made decoration. -->
<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import DesignShape from "$lib/components/print_design/DesignShape.svelte";
  import { mix } from "$lib/print_design/colors";
  import { put, shape } from "$lib/print_design/make";
  import { SHAPES } from "$lib/print_design/shapes";
  import type { DesignStore } from "$lib/print_design/store.svelte";
  import type { ShapeElement, ShapeKind } from "$lib/print_design/types";

  let { store, logo = [] }: { store: DesignStore; logo?: string[] } = $props();
  let main = $derived(logo[0] ?? "#dc2626");
  let second = $derived(logo[1] ?? "#facc15");
  const WIDE: Partial<Record<ShapeKind, [number, number]>> = { slant: [80, 18], belt: [110, 34], wave: [140, 30], arrow: [50, 26], chevron: [26, 32], brush: [90, 24], rect: [60, 40], hexagon: [44, 38] };
  const add = (kind: ShapeKind, o: Partial<ShapeElement> = {}) => {
    const [w, h] = WIDE[kind] ?? [40, 40];
    put(store, [shape(kind, { w, h, fill: main, ...o })]);
  };
  const LINES: { name: string; o: Partial<ShapeElement> }[] = $derived([
    { name: t("Garis tipis"), o: { w: 100, h: 0.5, fill: "#0f172a" } },
    { name: t("Garis tebal"), o: { w: 100, h: 2, fill: "#0f172a" } },
    { name: t("Garis bulat"), o: { w: 100, h: 3, radius: 1.5 } },
    { name: t("Garis memudar"), o: { w: 110, h: 2, fill2: "#ffffff00", angle: 0 } },
  ]);
  let EXTRA = $derived<{ name: string; make: () => ShapeElement[] }[]>([
    { name: t("Garis balap"), make: () => [0, 1, 2].map((i) => shape("slant", { x: i * 12, y: i * 8, w: 90 - i * 12, h: 5.5, fill: [main, second, mix(main, "#000000", 0.45)][i] })) },
    { name: t("Sudut dobel"), make: () => [shape("corner", { w: 60, h: 60, fill: mix(main, "#000000", 0.4) }), shape("corner", { w: 44, h: 44, fill: main })] },
    { name: t("Medali"), make: () => [shape("chevron", { x: 11, y: 0, w: 18, h: 18, fill: main, }), shape("ellipse", { x: 6, y: 14, w: 28, h: 28, fill: "#fbbf24", fill2: "#d97706", stroke: "#b45309", strokeW: 1 }), shape("star", { x: 13, y: 21, w: 14, h: 14, fill: "#fff7ed" })] },
    { name: t("Bingkai"), make: () => [shape("rect", { w: 120, h: 80, fill: undefined, stroke: main, strokeW: 1.2 }), shape("rect", { x: 2.5, y: 2.5, w: 115, h: 75, fill: undefined, stroke: second, strokeW: 0.5 })] },
  ]);
  const extent = (l: ShapeElement[]) => ({ w: Math.max(...l.map((e) => e.x + e.w)), h: Math.max(...l.map((e) => e.y + e.h)) });
</script>

<h3 class="panel-title !mt-0">{t("Garis")}</h3>
<div class="space-y-1.5">
  {#each LINES as l (l.name)}
    <button type="button" onclick={() => add("rect", l.o)} aria-label={t("Tambah {name}", { name: l.name })} title={l.name} class="tile w-full h-10 px-4"><span class="block w-full" style="height: {Math.max(2, (l.o.h ?? 1) * 2)}px; border-radius: {(l.o.radius ?? 0) * 2}px; background: {l.o.fill2 ? `linear-gradient(90deg, ${main}, transparent)` : l.o.radius ? main : '#e4e4e7'};"></span></button>
  {/each}
</div>

<h3 class="panel-title">{t("Bentuk")}</h3>
<div class="grid grid-cols-3 gap-2">
  {#each SHAPES as s (s.kind)}
    {@const [w, h] = WIDE[s.kind] ?? [40, 40]}
    {@const k = Math.min(52 / w, 40 / h)}
    <button type="button" onclick={() => add(s.kind)} aria-label={t("Tambah {name}", { name: s.name })} title={s.name} class="tile h-[68px]"><span class="block" style="width: {w * k}px; height: {h * k}px;"><DesignShape shape={{ shape: s.kind, fill: main, w, h }} /></span></button>
  {/each}
</div>

<h3 class="panel-title">{t("Hiasan")}</h3>
<div class="grid grid-cols-2 gap-2">
  {#each EXTRA as x (x.name)}
    {@const list = x.make()}
    {@const all = extent(list)}
    {@const k = Math.min(100 / all.w, 60 / all.h)}
    <button type="button" onclick={() => put(store, x.make())} aria-label={t("Tambah {name}", { name: x.name })} title={x.name} class="tile h-20">
      <span class="relative block" style="width: {all.w * k}px; height: {all.h * k}px;">
        {#each list as e (e.id)}<span class="absolute" style="left: {e.x * k}px; top: {e.y * k}px; width: {e.w * k}px; height: {e.h * k}px;"><DesignShape shape={e} /></span>{/each}
      </span>
    </button>
  {/each}
</div>

<style>
  .tile {
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: 12px;
    background: rgb(255 255 255 / 0.06);
    cursor: pointer;
    transition: background-color 120ms;
  }
  .tile:hover {
    background: rgb(255 255 255 / 0.14);
  }
  .tile:focus-visible {
    outline: 2px solid #fff;
  }
</style>
