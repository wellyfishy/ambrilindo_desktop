<!--
  One sheet of the document. Without elements the sheet draws itself (`plain`), otherwise every
  element lies at its own place. Preview, print, PDF and the small pictures all use this.
-->
<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import type { Snippet } from "svelte";
  import DesignShape from "$lib/components/print_design/DesignShape.svelte";
  import { fitText } from "$lib/print_design/fit";
  import { fillText, imageUrl, type SheetFields } from "$lib/print_design/fields";
  import { hugStyle, textStyle } from "$lib/print_design/text_style";
  import type { DataElement, DesignElement, DesignPage } from "$lib/print_design/types";

  interface Props {
    page: DesignPage;
    elements: DesignElement[] | null;
    fields: SheetFields;
    /** Stored pictures by path */
    stored?: Record<string, string>;
    /** `data-sheet`: which sheet of which page */
    sheet?: string;
    plain?: Snippet;
    /** The list, the roster or the bracket. */
    block?: Snippet<[DataElement]>;
    /** Text that is being typed: the editor draws it. */
    typing?: string | null;
    /** Shows where a picture is missing. */
    editing?: boolean;
  }
  let { page, elements, fields, stored = {}, sheet, plain, block, typing = null, editing = false }: Props = $props();

  const place = (e: DesignElement) =>
    `left: ${e.x}mm; top: ${e.y}mm; width: ${e.w}mm;${e.type === "text" ? "" : ` height: ${e.h}mm;`}${e.rot ? ` transform: rotate(${e.rot}deg);` : ""}${e.opacity !== undefined && e.opacity < 1 ? ` opacity: ${e.opacity};` : ""}`;

  const colors = (e: DataElement) => {
    const s = e.style ?? {};
    return ([["--blk-head", s.head], ["--blk-head-text", s.headText], ["--blk-ink", s.ink], ["--blk-soft", s.soft], ["--blk-win", s.win], ["--blk-win-line", s.win]] as const)
      .filter(([, value]) => value)
      .map(([name, value]) => `${name}: ${value};`)
      .join(" ");
  };
</script>

<div class="sheet {elements ? '' : `plain-${page.kind === 'cover' || page.kind === 'back' ? 'cover' : page.w < page.h ? 'portrait' : 'landscape'}`}" data-sheet={sheet} style="width: {page.w}mm; height: {page.h}mm; background-color: {page.fill || '#ffffff'};">
  {#if elements}
    {#each elements as e (e.id)}
      {#if e.type === "text"}
        <div class="el" data-piece={e.id} data-lock={e.locked || undefined} class:hidden-el={typing === e.id} style={place(e)}>
          <div
            class="words"
            use:fitText={{ size: e.size, line: e.line, maxLines: e.maxLines, pad: e.fill ? 2 * (e.pad?.[0] ?? 0) : 0, key: `${fillText(e.text, fields)}|${e.w}|${textStyle(e)}|${e.pad}` }}
            style={textStyle(e)}
          >{#if e.fill && e.hug && fillText(e.text, fields).trim()}<span class="hug" style={hugStyle(e)}>{fillText(e.text, fields)}</span>{:else}{fillText(e.text, fields)}{/if}</div>
        </div>
      {:else if e.type === "image"}
        {@const url = imageUrl(e.src, fields, stored)}
        {#if url}
          <div class="el" data-piece={e.id} data-lock={e.locked || undefined} style="{place(e)}{e.fill ? ` background: ${e.fill};` : ''}{e.pad ? ` padding: ${e.pad}mm;` : ''}{e.radius ? ` border-radius: ${e.radius}mm;` : ''} --bs: {e.shadow ?? 'none'};">
            <div class="frame" style={e.radius ? `border-radius: ${Math.max(0, e.radius - (e.pad ?? 0))}mm;` : undefined}>
              <img src={url} alt="" draggable="false" style="{e.crop ? `left: ${e.crop.x}%; top: ${e.crop.y}%; width: ${e.crop.w}%; height: ${e.crop.h}%;` : 'left: 0; top: 0; width: 100%; height: 100%;'} object-fit: {e.fit};{e.flip ? ' transform: scaleX(-1);' : ''}" />
            </div>
          </div>
        {:else if editing}
          <div class="el missing no-print" data-piece={e.id} data-lock={e.locked || undefined} style={place(e)}><span>{e.name ?? t("Gambar")}</span></div>
        {/if}
      {:else if e.type === "shape"}
        <div class="el" data-piece={e.id} data-lock={e.locked || undefined} style={place(e)}><DesignShape shape={e} /></div>
      {:else}
        <div class="el" data-piece={e.id} data-lock={e.locked || undefined} style="{place(e)} {colors(e)}">{@render block?.(e)}</div>
      {/if}
    {/each}
  {:else}
    {@render plain?.()}
  {/if}
</div>

<style>
  .sheet {
    position: relative;
    box-sizing: border-box;
    margin: 0 auto;
    overflow: hidden;
    color: #0f172a;
    border-radius: 2px;
    box-shadow: 0 12px 30px -4px rgba(0, 0, 0, 0.45);
    -webkit-print-color-adjust: exact;
    print-color-adjust: exact;
  }
  .plain-portrait {
    padding: 8mm;
  }
  .plain-landscape {
    padding: 6.5mm 8mm 0;
  }
  .el {
    position: absolute;
    box-sizing: border-box;
  }
  .hidden-el {
    visibility: hidden;
  }
  .words {
    white-space: pre-wrap;
    overflow-wrap: break-word;
    text-shadow: var(--sh);
    box-sizing: border-box;
  }
  .hug {
    display: inline-block;
    max-width: 100%;
    box-sizing: border-box;
    vertical-align: top;
  }
  .el:has(> .frame) {
    box-shadow: var(--bs);
  }
  .frame {
    position: relative;
    width: 100%;
    height: 100%;
    overflow: hidden;
  }
  .frame img {
    position: absolute;
    max-width: none;
    display: block;
  }
  .missing {
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    border: 0.4mm dashed #94a3b8;
    background: rgb(148 163 184 / 0.18);
    color: #475569;
    font: 600 8pt "Inter", sans-serif;
    text-align: center;
  }
  /* A chosen shadow belongs to the design; app.css takes away all others on paper. */
  @media print {
    .words {
      text-shadow: var(--sh) !important;
    }
    .el:has(> .frame) {
      box-shadow: var(--bs) !important;
    }
  }
</style>
