<script lang="ts" module>
  /** Classes of the fields inside a dialog. */
  export const LABEL = "block text-sm font-semibold text-zinc-300 mb-1.5";
  export const FIELD =
    "w-full h-11 bg-[#111215] text-sm text-white px-3.5 rounded-xl border border-white/[0.1] focus:border-white outline-none transition-colors placeholder:text-zinc-500 select-text";
</script>

<script lang="ts">
  import type { Snippet } from "svelte";
  import { slide } from "svelte/transition";
  import { t } from "$lib/i18n.svelte";
  import { modal } from "$lib/modal";
  import { dim, growIn, growOut, isCalm, pop } from "$lib/motion";

  interface Props {
    title: string;
    /** Name of the button that does it. Without it the dialog has no buttons at the bottom. */
    submit?: string;
    submitting?: string;
    busy?: boolean;
    disabled?: boolean;
    /** Red button, and the cursor starts on "Batal". */
    danger?: boolean;
    error?: string;
    /** Width of the panel (Tailwind class). */
    width?: string;
    onclose: () => void;
    onsubmit?: () => void;
    /** A click outside the dialog closes it. Not for a dialog with a lot of work in it. */
    outside?: boolean;
    /** Name of the button that closes. */
    cancelLabel?: string;
    /** That button and Esc do this instead of closing (back to the step before). */
    oncancel?: () => void;
    /** Beside the title. */
    aside?: Snippet;
    /** More buttons, between "Batal" and the main one. */
    extra?: Snippet;
    children: Snippet;
  }

  let { title, submit, submitting, busy = false, disabled = false, danger = false, error = "", width = "max-w-md", onclose, onsubmit, outside = true, cancelLabel, oncancel, aside, extra, children }: Props = $props();

  const cancel = () => (oncancel ?? onclose)();
</script>

<div
  in:dim|global
  out:dim|global
  class="fixed inset-0 z-50 flex items-center justify-center bg-black/75 backdrop-blur-xs p-4 select-none"
  role="presentation"
  onmousedown={(e) => {
    if (outside && e.target === e.currentTarget && !busy) onclose();
  }}
>
  <div
    use:modal={{ onescape: () => !busy && cancel() }}
    in:growIn|global
    out:growOut|global
    role={danger ? "alertdialog" : "dialog"}
    aria-modal="true"
    aria-label={title}
    aria-busy={busy}
    class="grows w-full {width} max-h-full bg-[#181a20] border border-white/[0.12] rounded-2xl shadow-2xl flex flex-col text-zinc-200"
  >
    <form
      class="flex flex-col min-h-0"
      onsubmit={(e) => {
        e.preventDefault();
        if (!busy && !disabled) onsubmit?.();
      }}
    >
      <div class="pl-6 pr-4 py-3 border-b border-white/[0.08] flex items-center justify-between gap-3 shrink-0">
        <h3 class="text-lg font-black text-white tracking-tight break-words min-w-0">{title}</h3>
        {@render aside?.()}
        <button type="button" onclick={onclose} disabled={busy} aria-label={t("Tutup", "Close")} class="w-10 h-10 rounded-xl text-zinc-400 hover:text-white hover:bg-white/[0.08] flex items-center justify-center transition-colors cursor-pointer shrink-0 disabled:opacity-40 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/40">
          <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M6 18L18 6M6 6l12 12" /></svg>
        </button>
      </div>

      <div class="px-6 py-5 min-h-0 overflow-y-auto">
        {#if error}
          <div transition:slide={{ duration: isCalm() ? 0 : 200 }} role="alert" {@attach (el) => el.scrollIntoView({ block: "nearest" })}>
            <p class="mb-4 px-3.5 py-3 bg-rose-500/10 border border-rose-500/30 text-rose-200 text-sm rounded-xl leading-relaxed select-text break-words">{error}</p>
          </div>
        {/if}
        {@render children()}
      </div>

      {#if submit}
      <div class="px-6 py-4 border-t border-white/[0.08] flex flex-wrap items-center justify-end gap-2 shrink-0">
        <button type="button" data-cancel onclick={cancel} disabled={busy} class="h-10 px-4 bg-white/[0.04] text-zinc-200 border border-white/[0.1] font-semibold text-sm rounded-xl hover:bg-white/[0.08] hover:text-white transition-colors cursor-pointer disabled:opacity-40 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/50">
          {cancelLabel ?? t("Batal", "Cancel")}
        </button>
        {@render extra?.()}
        <button
          type="submit"
          disabled={busy || disabled}
          class="{busy ? 'working' : 'disabled:opacity-40'} h-10 px-5 font-bold text-sm rounded-xl shadow-md transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/60 focus-visible:ring-offset-2 focus-visible:ring-offset-[#181a20] {danger
            ? 'bg-rose-600 hover:bg-rose-500 text-white'
            : 'bg-white text-black hover:bg-zinc-200'}"
        >
          {#key busy}
            <span in:pop class="relative block whitespace-nowrap">{busy ? (submitting ?? t("Menyimpan…", "Saving…")) : submit}</span>
          {/key}
        </button>
      </div>
      {/if}
    </form>
  </div>
</div>
