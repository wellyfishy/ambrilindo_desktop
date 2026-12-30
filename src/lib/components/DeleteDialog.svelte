<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import type { Snippet } from "svelte";
  import Dialog from "./Dialog.svelte";
  import Tick from "./Tick.svelte";

  interface Props {
    /** What is deleted: "Hapus INKAI?" */
    name: string;
    /** What the button does, when it is not "Hapus": title, button, and the button while it runs. */
    verb?: [title: string, busy: string];
    /** What disappears with it. */
    lost?: string[];
    /** What stays, so nobody has to guess. */
    kept?: string[];
    /** A lot is lost: this has to be ticked first. */
    agree?: string;
    /** Something else has to be done first (see `children`). */
    locked?: boolean;
    busy?: boolean;
    error?: string;
    onclose: () => void;
    onconfirm: () => void;
    /** Below the list. */
    children?: Snippet;
  }

  let { name, verb: given, lost = [], kept = [], agree = "", locked = false, busy = false, error = "", onclose, onconfirm, children }: Props = $props();

  let verb = $derived(given ?? [t("Hapus"), t("Menghapus…")]);

  // What was ticked, not only that something was: a dialog opened again while it still closes is
  // the same one for Svelte, and the tick for one thing must never count for another.
  let agreedTo = $state("");
  const question = $derived(`${name}|${agree}`);
  const agreed = $derived(agreedTo === question);

  function close() {
    agreedTo = "";
    onclose();
  }
</script>

<Dialog title="{verb[0]} {name}?" submit={verb[0]} submitting={verb[1]} danger {busy} disabled={locked || (!!agree && !agreed)} {error} onclose={close} onsubmit={onconfirm}>
  <ul class="space-y-2.5 text-sm">
    {#each lost as line (line)}
      <li class="flex items-start gap-2.5 text-rose-200">
        <svg class="w-5 h-5 text-rose-400 shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M6 18L18 6M6 6l12 12" /></svg>
        <span>{line}</span>
      </li>
    {/each}
    {#each kept as line (line)}
      <li class="flex items-start gap-2.5 text-zinc-300">
        <svg class="w-5 h-5 text-emerald-400 shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M5 13l4 4L19 7" /></svg>
        <span>{line}</span>
      </li>
    {/each}
    <li class="flex items-start gap-2.5 text-zinc-300">
      <svg class="w-5 h-5 text-zinc-400 shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M12 8v5m0 3h.01M21 12a9 9 0 11-18 0 9 9 0 0118 0z" /></svg>
      <span>{t("Tidak bisa dibatalkan")}</span>
    </li>
  </ul>
  {#if agree}
    <button
      type="button"
      role="checkbox"
      aria-checked={agreed}
      onclick={() => (agreedTo = agreed ? "" : question)}
      class="mt-5 w-full min-h-12 px-3.5 py-2.5 rounded-xl border flex items-center gap-3 text-sm font-semibold text-left transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/50 {agreed ? 'bg-rose-500/15 border-rose-400/60 text-rose-100' : 'bg-[#111215] border-white/[0.14] text-zinc-200 hover:border-white/30'}"
    >
      <Tick on={agreed} />
      {agree}
    </button>
  {/if}
  {@render children?.()}
</Dialog>
