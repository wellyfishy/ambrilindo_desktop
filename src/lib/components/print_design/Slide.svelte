<!-- A slider with its name and value. Every step is seen at once; one step back undoes all of it. -->
<script lang="ts">
  interface Props { label: string; value: number; min: number; max: number; step?: number; unit?: string; shown?: string; oninput: (v: number) => void }
  let { label, value, min, max, step = 1, unit = "", shown, oninput }: Props = $props();
</script>

<label class="block">
  <span class="flex justify-between text-[13px] font-bold text-zinc-200"><span>{label}</span><span class="tabular-nums text-zinc-300">{shown ?? `${Math.round(value * 100) / 100}${unit}`}</span></span>
  <input type="range" {min} {max} {step} {value} oninput={(e) => oninput(Number(e.currentTarget.value))} class="mt-2 w-full h-5 accent-violet-400 cursor-pointer" />
</label>
