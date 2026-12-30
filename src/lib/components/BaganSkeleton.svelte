<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import { bonesOut } from "$lib/motion";

  /** Shape of the bracket that is being read. */
  let { kind }: { kind: "tree" | "table" | "groups" } = $props();
</script>

<div out:bonesOut class="no-print bones absolute inset-0 z-10 p-4 bg-[#101216]" role="status">
  <span class="sr-only">{t("Memuat bagan")}</span>
  <div class="h-full" aria-hidden="true">
    {#if kind === "tree"}
      <div class="h-full flex gap-10">
        {#each [4, 2, 1] as cards (cards)}
          <div class="flex-1 flex flex-col">
            <div class="bone h-6 w-1/2 mx-auto mb-3"></div>
            <div class="flex-1 flex flex-col">
              {#each { length: cards } as _, i (i)}
                <div class="flex-1 flex items-center"><div class="bone h-20 w-full rounded-xl"></div></div>
              {/each}
            </div>
          </div>
        {/each}
      </div>
    {:else if kind === "groups"}
      <div class="h-full grid grid-cols-2 grid-rows-2 gap-3">
        {#each { length: 4 } as _, i (i)}<div class="bone rounded-xl"></div>{/each}
      </div>
    {:else}
      <div class="grid grid-cols-4 gap-3">
        {#each { length: 4 } as _, i (i)}<div class="bone h-20 rounded-xl"></div>{/each}
      </div>
      <div class="mt-4 space-y-3">
        {#each { length: 6 } as _, i (i)}<div class="bone h-12 rounded-xl"></div>{/each}
      </div>
    {/if}
  </div>
</div>
