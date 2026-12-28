<!-- A page of a design, small. Lists are only hinted at. -->
<script lang="ts">
  import DesignSheet from "$lib/components/print_design/DesignSheet.svelte";
  import type { SheetFields } from "$lib/print_design/fields";
  import type { DataElement, DesignPage } from "$lib/print_design/types";

  let { page, fields, stored = {}, width }: { page: DesignPage; fields: SheetFields; stored?: Record<string, string>; width: number } = $props();
  const PX = 96 / 25.4;
  let k = $derived(width / (page.w * PX));
</script>

{#snippet block(e: DataElement)}
  {#if page.kind === "bracket"}
    <div class="tree">
      {#each [4, 2, 1] as n (n)}
        <div class="col">{#each { length: n } as _, i (i)}<div class="bout"><span class="blk-win"></span><span></span></div>{/each}</div>
      {/each}
    </div>
  {:else}
    <div class="cols" style="--n: {page.kind === 'roster' ? 4 : 1}">
      {#each { length: page.kind === "roster" ? 4 : 1 } as _, c (c)}
        <div><div class="bar blk-head"></div>{#each { length: 13 } as _, i (i)}<div class="row" class:blk-soft={e.style?.soft && i % 2 === 0}><span></span><span></span></div>{/each}</div>
      {/each}
    </div>
  {/if}
{/snippet}

<div class="shrink-0 overflow-hidden rounded-[3px] pointer-events-none" style="width: {width}px; height: {page.h * PX * k}px;" aria-hidden="true" inert>
  <div class="origin-top-left" style="width: {page.w * PX}px; transform: scale({k});"><DesignSheet {page} elements={page.elements ?? []} {fields} {stored} {block} /></div>
</div>

<style>
  .cols {
    display: grid;
    grid-template-columns: repeat(var(--n), 1fr);
    gap: 3mm;
  }
  .bar {
    height: 10mm;
    border-radius: 1mm;
  }
  .row {
    height: 11mm;
    display: flex;
    align-items: center;
    gap: 6mm;
    padding: 0 4mm;
    border-bottom: 0.4mm solid #e2e8f0;
  }
  .row span {
    height: 3mm;
    flex: 1;
    border-radius: 1.5mm;
    background: #94a3b8;
  }
  .row span:last-child {
    flex: 0 0 14%;
  }
  .tree {
    height: 100%;
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 16mm;
  }
  .col {
    display: flex;
    flex-direction: column;
    justify-content: space-around;
  }
  .bout {
    border: 0.6mm solid #94a3b8;
    border-radius: 1mm;
    overflow: hidden;
  }
  .bout span {
    display: block;
    height: 10mm;
    background: #fff;
  }
  .bout span.blk-win {
    background: var(--blk-win, #fef3c7);
  }
</style>
