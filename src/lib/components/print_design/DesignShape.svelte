<!-- A shape of a design, as wide and as high as its box (mm). -->
<script lang="ts">
  import { shapePath } from "$lib/print_design/shapes";
  import type { ShapeElement } from "$lib/print_design/types";

  let { shape: s, w = s.w, h = s.h }: { shape: Pick<ShapeElement, "shape" | "fill" | "fill2" | "angle" | "stroke" | "strokeW" | "dash" | "radius" | "shadow" | "flip"> & { w: number; h: number }; w?: number; h?: number } = $props();

  const uid = $props.id();
  let sw = $derived(s.stroke ? (s.strokeW ?? 0.5) : 0);
  let path = $derived(shapePath(s.shape, w, h));
  let look = $derived({
    fill: s.fill ? (s.fill2 ? `url(#g-${uid})` : s.fill) : "none",
    stroke: s.stroke && sw > 0 ? s.stroke : "none",
    "stroke-width": sw,
    "stroke-dasharray": s.dash ? `${sw * 3} ${sw * 2}` : undefined,
    "stroke-linejoin": "round" as const,
  });
  let turn = $derived((((s.angle ?? 90) % 360) * Math.PI) / 180);
</script>

<svg viewBox="0 0 {Math.max(w, 0.01)} {Math.max(h, 0.01)}" preserveAspectRatio="none" aria-hidden="true" style="display: block; width: 100%; height: 100%; overflow: visible;{s.flip ? ' transform: scaleX(-1);' : ''}{s.shadow ? ' filter: drop-shadow(0 0.8mm 1.2mm rgb(0 0 0 / 0.35));' : ''}">
  {#if s.fill && s.fill2}
    <defs>
      <linearGradient id="g-{uid}" x1={0.5 - Math.cos(turn) / 2} y1={0.5 - Math.sin(turn) / 2} x2={0.5 + Math.cos(turn) / 2} y2={0.5 + Math.sin(turn) / 2}>
        <stop offset="0" stop-color={s.fill} /><stop offset="1" stop-color={s.fill2} />
      </linearGradient>
    </defs>
  {/if}
  {#if s.shape === "ellipse"}
    <ellipse cx={w / 2} cy={h / 2} rx={Math.max(0, (w - sw) / 2)} ry={Math.max(0, (h - sw) / 2)} {...look} />
  {:else if path}
    <path d={path} {...look} />
  {:else}
    <rect x={sw / 2} y={sw / 2} width={Math.max(0, w - sw)} height={Math.max(0, h - sw)} rx={Math.min(s.radius ?? 0, w / 2, h / 2)} {...look} />
  {/if}
</svg>
