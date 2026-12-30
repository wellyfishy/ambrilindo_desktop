<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import { bonesOut } from "$lib/motion";

  /** Shape of the schedule grid while it is read: one column per tatami. */
  let { columns = 4 }: { columns?: number } = $props();
  // Not every cell is filled in a real schedule either.
  const filled = (row: number, col: number) => (row * 5 + col * 3) % 7 !== 6;
</script>

<div out:bonesOut class="bones absolute inset-0" role="status">
  <span class="sr-only">{t("Memuat jadwal")}</span>
  <div class="h-full flex flex-col" aria-hidden="true">
    <div class="flex h-14 shrink-0 items-center bg-[#111215] border-b border-white/[0.08]">
      <div class="w-36 shrink-0 px-4"><div class="bone h-4 w-12"></div></div>
      {#each { length: columns || 4 } as _, c (c)}
        <div class="flex-1 min-w-[190px] px-3"><div class="bone h-4 w-20 max-w-full"></div></div>
      {/each}
      <div class="w-14 shrink-0"></div>
    </div>
    {#each { length: 6 } as _, r (r)}
      <div class="flex h-[148px] shrink-0 border-b border-white/[0.04]">
        <div class="w-36 shrink-0 px-4 py-3 space-y-2">
          <div class="bone h-4 w-16"></div>
          <div class="bone h-7 w-full"></div>
        </div>
        {#each { length: columns || 4 } as _, c (c)}
          <div class="flex-1 min-w-[190px] px-3 py-2.5 border-l border-white/[0.06]">
            {#if filled(r, c)}
              <div class="h-full rounded-xl border border-white/[0.08] bg-[#14161b] p-2.5 space-y-2">
                <div class="bone h-5 w-14"></div>
                <div class="bone h-4 w-full"></div>
                <div class="bone h-4 w-2/3"></div>
                <div class="bone h-3 w-1/2"></div>
              </div>
            {/if}
          </div>
        {/each}
        <div class="w-14 shrink-0 border-l border-white/[0.06]"></div>
      </div>
    {/each}
  </div>
</div>
