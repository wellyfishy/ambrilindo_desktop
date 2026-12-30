<!--
  A list on A4 portrait sheets: every sheet has the head and the foot, and a part that does not fit
  any more goes to the next one. The caller gives the paper in `frame` and draws the parts in
  `body`, each inside an element with `data-part={key}`. Something that comes back on every sheet
  (the head of a table) gets `data-part="chrome"`. With a `box` (the sheet has a design of its own)
  only the parts are drawn, for a box of that size.
-->
<script lang="ts" generics="P extends Omit<SheetPart, 'height'> & { key: string }">
  import { t } from "$lib/i18n.svelte";
  import { tick, type Snippet } from "svelte";
  import { piece } from "$lib/print_design/fields";
  import { fillSheets, partHeights, PORTRAIT_ROOM_PX, type SheetPart } from "$lib/sheet_pages";

  interface Props {
    parts: P[];
    head: Snippet;
    /** Gets the place of the sheet and how many there are. */
    foot: Snippet<[number, number]>;
    /** The parts of one sheet; the first one has no space above it. */
    body: Snippet<[P[]]>;
    /** Paper around the content; gets its place and how many there are. */
    frame: Snippet<[Snippet, number, number]>;
    /** mm; `scale` makes everything in it larger or smaller. */
    box?: { w: number; h: number; scale: number } | null;
    /** How many sheets it takes. */
    oncount?: (n: number) => void;
  }
  let { parts, head, foot, body, frame, box = null, oncount }: Props = $props();

  /** Paper rounds lines a little differently. */
  const SPARE = 2;

  let room = $derived(box ? (box.h * 96) / 25.4 / box.scale : PORTRAIT_ROOM_PX);
  let el = $state<HTMLElement | null>(null);
  let heights = $state.raw(new Map<string, number>());
  let around = $derived((box ? ["chrome"] : ["head", "foot", "chrome"]).reduce((n, key) => n + (heights.get(key) ?? 0), 0));
  let sheets = $derived(
    fillSheets(
      parts.map((p) => ({ ...p, height: heights.get(p.key) ?? 100 })),
      room - SPARE - around,
    ).map((sheet) => sheet.map((i, at) => (at === 0 ? { ...parts[i], gap: 0 } : parts[i]))),
  );

  /** True when something is higher or lower than thought. */
  function measure(root: HTMLElement): boolean {
    const ruler = root.querySelector<HTMLElement>(".a4-content");
    const found = ruler && partHeights(root, ruler, ruler.offsetHeight);
    if (!found || [...found].every(([key, h]) => Math.abs(h - (heights.get(key) ?? -9)) < 0.5)) return false;
    heights = found;
    return true;
  }

  $effect(() => oncount?.(sheets.length));

  let run = 0;
  $effect(() => {
    void [parts, box?.w, box?.h, box?.scale];
    const root = el;
    if (!root) return;
    const mine = ++run;
    void (async () => {
      await document.fonts?.ready;
      for (let turn = 0; turn < 4; turn++) {
        await tick();
        if (mine !== run || !measure(root)) return;
      }
    })();
  });
</script>

<div bind:this={el} class="contents">
  {#each sheets as sheet, i (i)}
    {#snippet content()}
      {#if box}
        <div style:zoom={box.scale === 1 ? undefined : box.scale}>
          <div class="a4-content font-sans text-slate-900" style="width: {box.w / box.scale}mm; height: {box.h / box.scale}mm;">{@render body(sheet)}</div>
        </div>
      {:else}
        <div class="a4-content font-sans text-slate-900 bg-white" class:more={i < sheets.length - 1}>
          <div data-part="head">{@render head()}</div>
          <div class="a4-body" {...piece("isi", t("Tabel"))} data-block>{@render body(sheet)}</div>
          <div data-part="foot">{@render foot(i, sheets.length)}</div>
        </div>
      {/if}
    {/snippet}
    {@render frame(content, i, sheets.length)}
  {/each}
</div>

<style>
  /* Fixed: in a print with sheets of several sizes "100%" is the width of the first one. */
  .a4-content {
    width: 194mm;
    height: 280mm;
    display: flex;
    flex-direction: column;
  }
  .a4-content > :global([data-part]),
  .a4-body > :global([data-part]) {
    display: flow-root;
    flex-shrink: 0;
  }
  .a4-body {
    display: flex;
    flex-direction: column;
    flex-shrink: 0;
  }
  .more > [data-part="foot"] {
    margin-top: auto;
  }
  /* The preview may be a few pixels higher than the paper, which has room for that; print must
     never spill an empty sheet. */
  @media print {
    .a4-content {
      overflow: hidden;
    }
  }
</style>
