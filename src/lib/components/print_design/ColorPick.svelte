<!-- Colour of something: what is used already, the colours of the event logo, and all others. -->
<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import Icon from "$lib/components/print_design/Icon.svelte";
  import Popover from "$lib/components/print_design/Popover.svelte";
  import { BASIC, hexOf } from "$lib/print_design/colors";

  interface Props {
    label: string;
    value: string | undefined;
    /** Colours on the sheets now */
    used?: string[];
    logo?: string[];
    /** Name of "no colour"; without it there has to be one */
    none?: string;
    onpick: (color: string | undefined) => void;
    /** "text" shows an A, "line" a ring */
    kind?: "fill" | "text" | "line";
    look?: string;
    /** Name beside the colour */
    wide?: boolean;
  }
  let { label, value, used = [], logo = [], none, onpick, kind = "fill", look, wide = false }: Props = $props();
  let now = $derived(hexOf(value));
  let solid = $derived(/^#[0-9a-f]{6}/.test(now) ? now.slice(0, 7) : "#000000");
</script>

{#snippet dots(title: string, colors: string[])}
  {#if colors.length}
    <div>
      <div class="mb-1.5 text-[13px] font-bold text-zinc-200">{title}</div>
      <div class="grid grid-cols-6 gap-2">
        {#each colors as c (c)}
          <button type="button" onclick={() => onpick(c)} aria-label={t("Warna {color}", { color: c })} title={c} aria-pressed={now === c} class="dot" style="background: {c};">
            {#if now === c}<span style="color: {parseInt(c.slice(1, 3), 16) * 0.3 + parseInt(c.slice(3, 5), 16) * 0.59 + parseInt(c.slice(5, 7), 16) * 0.11 > 150 ? '#000' : '#fff'}"><Icon name="check" size={16} /></span>{/if}
          </button>
        {/each}
      </div>
    </div>
  {/if}
{/snippet}

<Popover {label} width={248} look={look ?? (wide ? "row-btn" : "bar-btn")}>
  {#snippet button()}
    {#if kind === "text"}
      <span class="flex flex-col items-center leading-none font-black text-[15px]">A<span class="mt-0.5 w-5 h-1.5 rounded-sm ring-1 ring-white/30" style="background: {value || 'transparent'};"></span></span>
    {:else}
      <span class="w-6 h-6 rounded-full ring-1 ring-white/40 shrink-0 {value ? '' : 'no-color'}" style={kind === "line" ? `border: 5px solid ${value || "transparent"}` : `background: ${value || ""}`}></span>
    {/if}
    {#if wide}<span class="flex-1 text-left">{label}</span>{/if}
  {/snippet}
  <div class="space-y-3.5">
    {#if none}
      <button type="button" onclick={() => onpick(undefined)} aria-pressed={!value} class="w-full h-9 px-2.5 rounded-lg flex items-center gap-2.5 text-sm font-semibold cursor-pointer hover:bg-white/[0.08] {value ? '' : 'bg-white/[0.08]'}"><span class="no-color w-6 h-6 rounded-full ring-1 ring-white/40"></span>{none}</button>
    {/if}
    {@render dots(t("Dari logo event"), logo)}
    {@render dots(t("Dipakai di desain ini"), used.filter((c) => !logo.includes(c)))}
    {@render dots(t("Warna dasar"), BASIC)}
    <label class="w-full h-10 px-2.5 rounded-lg flex items-center gap-2.5 text-sm font-semibold cursor-pointer bg-white/[0.06] hover:bg-white/[0.12] focus-within:ring-2 focus-within:ring-white/50">
      <span class="w-6 h-6 rounded-full shrink-0" style="background: conic-gradient(#ef4444, #facc15, #22c55e, #06b6d4, #3b82f6, #d946ef, #ef4444);"></span>
      {t("Warna lain")}
      <input type="color" value={solid} oninput={(e) => onpick(e.currentTarget.value)} class="sr-only" />
    </label>
  </div>
</Popover>

<style>
  .dot {
    width: 100%;
    aspect-ratio: 1;
    border-radius: 50%;
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.25);
    transition: scale 140ms cubic-bezier(0.3, 1.8, 0.5, 1);
  }
  .dot:hover {
    scale: 1.15;
  }
  .dot[aria-pressed="true"] {
    box-shadow: 0 0 0 2px #1b1e25, 0 0 0 4px #fff;
  }
  .no-color {
    background: linear-gradient(to top right, #fff 46%, #ef4444 46% 54%, #fff 54%);
  }
</style>
