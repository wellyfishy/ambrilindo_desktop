<!-- The two athletes of a bout for the officials' table: AO left, AKA right; one above the other on a phone. -->
<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  interface Corner {
    name: string | null | undefined;
    club: string | null | undefined;
  }
  let { ao, aka }: { ao: Corner; aka: Corner } = $props();
</script>

<div class="grid grid-cols-1 sm:grid-cols-2 gap-x-4 gap-y-2">
  {#each [{ label: "AO", cls: "bg-blue-600", ...ao }, { label: "AKA", cls: "bg-red-600", ...aka }] as c (c.label)}
    <div class="flex items-center gap-2.5 min-w-0">
      <span class="w-10 shrink-0 py-0.5 rounded text-center text-[13px] leading-4 font-black text-white {c.cls}">{c.label}</span>
      <div class="min-w-0">
        <div class="text-[15px] leading-5 font-black text-white truncate">{c.name || t("BYE")}</div>
        {#if c.club}<div class="text-[13px] leading-4 text-zinc-400 truncate">{c.club}</div>{/if}
      </div>
    </div>
  {/each}
</div>
