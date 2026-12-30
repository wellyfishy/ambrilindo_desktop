<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import { mixName, shortName, type MixUnit } from "$lib/festival_mix_helper";
  import Dialog from "./Dialog.svelte";
  import Tick from "./Tick.svelte";

  /** What the app would merge, so that nobody is without an opponent: untick what should stay apart. */
  interface Props {
    suggested: MixUnit[][];
    merge: (mixes: MixUnit[][]) => Promise<string>;
    onclose: () => void;
  }
  let { suggested, merge, onclose }: Props = $props();

  // As it was when the dialog opened: while it closes the list is not emptied.
  // svelte-ignore state_referenced_locally
  const mixes = suggested;
  let skipped = $state.raw<number[]>([]);
  let busy = $state(false);
  let error = $state("");
  let wanted = $derived(mixes.filter((m) => !skipped.includes(m[0].id)));

  async function submit() {
    busy = true;
    error = await merge(wanted);
    busy = false;
    if (!error) onclose();
  }
</script>

<Dialog
  title={t("Gabungkan saran")}
  width="max-w-2xl"
  {error}
  {busy}
  submit={wanted.length > 0 ? t("Gabungkan {n} saran", { n: wanted.length }) : t("Gabungkan")}
  submitting={t("Menggabungkan…")}
  disabled={wanted.length === 0}
  {onclose}
  onsubmit={submit}
>
  <div class="space-y-2">
    {#each mixes as mix (mix[0].id)}
      {@const on = !skipped.includes(mix[0].id)}
      <button
        type="button"
        role="checkbox"
        aria-checked={on}
        onclick={() => (skipped = on ? [...skipped, mix[0].id] : skipped.filter((id) => id !== mix[0].id))}
        class="w-full px-3.5 py-3 rounded-xl border flex items-start gap-3.5 text-left cursor-pointer transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/60 {on ? 'bg-white/[0.07] border-white/40' : 'bg-[#111215] border-white/[0.07]'}"
      >
        <Tick {on} />
        <span class="flex-1 min-w-0">
          <span class="flex items-baseline gap-3 text-[15px] font-bold text-white">
            <span class="flex-1 min-w-0">{shortName(mixName(mix))}</span>
            <span class="tabular-nums shrink-0">{t("{n} atlet", { n: mix.reduce((n, u) => n + u.athletes, 0) })}</span>
          </span>
          {#each mix.flatMap((u) => u.classes) as c (c.id)}
            <span class="flex items-baseline gap-3 pt-1 text-sm text-zinc-300">
              <span class="flex-1 min-w-0">{shortName(c.nama)}</span>
              <span class="tabular-nums shrink-0 {c.athletes === 1 ? 'text-amber-300' : ''}">{t("{n} atlet", { n: c.athletes })}</span>
            </span>
          {/each}
        </span>
      </button>
    {/each}
  </div>
</Dialog>
