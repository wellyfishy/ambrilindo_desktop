<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import { byFit, mixNotes, nearestFor, shortName, unitFit, type MixUnit } from "$lib/festival_mix_helper";
  import { pop } from "$lib/motion";
  import Dialog, { FIELD } from "./Dialog.svelte";

  /** With which class this one is merged: the suggestion stands on top, chosen already. */
  interface Props {
    unit: MixUnit;
    units: MixUnit[];
    /** From `suggestMixes`, so that this and "Gabungkan saran" say the same. */
    suggested: MixUnit[][];
    /** Merges; gives back what went wrong, or nothing. */
    merge: (others: MixUnit[]) => Promise<string>;
    onclose: () => void;
  }
  const props: Props = $props();
  // svelte-ignore state_referenced_locally
  // As it was when the dialog opened: after the merge this class is gone, and the dialog still closes.
  const { unit, units, suggested, merge, onclose } = props;

  const key = (others: MixUnit[]) => others.map((u) => u.id).join();
  const tip = nearestFor(unit, units, suggested);
  const list = [...(tip ? [tip] : []), ...byFit(unit, units).map((u) => [u]).filter((o) => !tip || key(o) !== key(tip))];

  let search = $state("");
  let picked = $state(tip ? key(tip) : "");
  let busy = $state(false);
  let error = $state("");
  let shown = $derived.by(() => {
    const q = search.trim().toLowerCase();
    return q ? list.filter((o) => o.some((u) => [u.nama, ...u.classes.map((c) => c.nama)].some((n) => n.toLowerCase().includes(q)))) : list;
  });
  /** What the search hides can not be merged by accident. */
  let choice = $derived(shown.find((o) => key(o) === picked));
  const names = (o: MixUnit[]) => o.flatMap((u) => u.classes.map((c) => c.nama));

  async function submit() {
    if (!choice || busy) return;
    busy = true;
    error = await merge(choice);
    busy = false;
    if (!error) onclose();
  }
</script>

<Dialog title={t("Gabungkan {name} dengan", { name: shortName(unit.nama) })} width="max-w-2xl" {error} {busy} submit={t("Gabungkan")} submitting={t("Menggabungkan…")} disabled={!choice} {onclose} onsubmit={submit}>
  <div class="relative pb-3">
    <svg class="w-4 h-4 absolute left-3.5 top-[22px] -translate-y-1/2 text-zinc-400 pointer-events-none" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M21 21l-4.35-4.35M17 11a6 6 0 11-12 0 6 6 0 0112 0z" /></svg>
    <input type="text" bind:value={search} placeholder={t("Cari nomor tanding")} aria-label={t("Cari nomor tanding")} class="{FIELD} pl-10" />
  </div>
  <div class="h-[min(46vh,400px)] overflow-y-auto -mr-3 pr-3 space-y-1.5" role="group" aria-label={t("Nomor tanding")}>
    {#each shown as others (key(others))}
      {@const on = key(others) === picked}
      {@const played = others.some((u) => u.played)}
      {@const isTip = others === tip}
      {@const notes = mixNotes([...names([unit]), ...names(others)])}
      <button
        type="button"
        data-first={isTip ? "" : undefined}
        aria-pressed={on}
        disabled={played || busy}
        onclick={() => (picked = key(others))}
        class="w-full min-h-[52px] px-4 py-2 rounded-xl border flex items-center gap-3.5 text-left text-sm transition-colors enabled:cursor-pointer disabled:cursor-not-allowed focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-white/60 {on
          ? 'bg-amber-400/15 border-amber-300'
          : 'bg-[#111215] border-white/[0.08] enabled:hover:bg-white/[0.07] enabled:hover:border-white/40'}"
      >
        <span class="w-5 h-5 shrink-0 rounded-full border-2 flex items-center justify-center transition-colors {on ? 'border-amber-300' : 'border-white/30'}" aria-hidden="true">
          {#if on}<span in:pop class="w-2.5 h-2.5 rounded-full bg-amber-300"></span>{/if}
        </span>
        <span class="flex-1 min-w-0">
          <span class="block font-semibold {played ? 'text-zinc-400' : 'text-white'}">{others.map((u) => shortName(u.nama)).join(" + ")}</span>
          {#if notes.length > 0 && !played}<span class="block text-[13px] {others.some((u) => unitFit(unit, u) === null) ? 'text-amber-300' : 'text-zinc-300'}">{notes.join(" · ")}</span>{/if}
        </span>
        {#if isTip}<span class="shrink-0 h-6 px-2.5 rounded-full bg-amber-400 text-black text-xs font-bold flex items-center">{t("Saran")}</span>{/if}
        <span class="shrink-0 tabular-nums text-right text-zinc-300">{played ? t("Sudah bertanding") : t("{n} atlet", { n: others.reduce((n, u) => n + u.athletes, 0) })}</span>
      </button>
    {:else}
      <p class="py-14 text-center text-base font-semibold text-zinc-200">{t("Tidak ada \"{query}\"", { query: search.trim() })}</p>
    {/each}
  </div>
</Dialog>
