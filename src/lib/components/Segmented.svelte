<script lang="ts" generics="V extends string | number | boolean">
  import { glideMark } from "$lib/motion";

  interface Option {
    value: V;
    label: string;
    count?: number;
    /** Why it cannot be chosen now. */
    off?: string;
    /** Something is wrong there (red dot). */
    problem?: string;
  }
  interface Props {
    /** What is chosen here, for screen readers. */
    label: string;
    options: Option[];
    value: V | null;
    onpick: (value: V) => void;
  }

  let { label, options, value, onpick }: Props = $props();
  const group = $props.id();
</script>

<div role="group" aria-label={label} class="inline-flex max-w-full flex-wrap gap-1 p-1 rounded-xl bg-[#111215] border border-white/[0.1] shrink-0">
  {#each options as o (o.value)}
    {@const on = o.value === value}
    <button
      type="button"
      aria-pressed={on}
      disabled={!!o.off}
      title={o.off}
      onclick={() => onpick(o.value)}
      class="relative isolate h-9 px-3.5 rounded-lg text-sm font-semibold whitespace-nowrap flex items-center gap-1.5 transition-colors cursor-pointer disabled:cursor-not-allowed disabled:text-zinc-600 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/60 {on ? 'text-black' : 'text-zinc-300 enabled:hover:text-white'}"
    >
      {o.label}
      {#if o.count !== undefined}<span class="tabular-nums {on ? 'text-zinc-600' : 'text-zinc-400'}">{o.count}</span>{/if}
      {#if o.problem}<span class="w-2 h-2 rounded-full bg-rose-500" role="img" aria-label={o.problem}></span>{/if}
      <span class="mark bg-white" use:glideMark={{ group, on }}></span>
    </button>
  {/each}
</div>
