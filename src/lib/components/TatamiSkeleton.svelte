<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import { bonesOut } from "$lib/motion";

  /** Shape of the tatami cards while the event's tatami are read. */
  let { count = 4 }: { count?: number } = $props();
</script>

<div out:bonesOut class="bones absolute inset-0 px-1" role="status">
  <span class="sr-only">{t("Memuat tatami")}</span>
  <div class="grid gap-3" style="grid-template-columns: repeat(auto-fill, minmax(310px, 1fr));" aria-hidden="true">
    {#each { length: count || 4 } as _, i (i)}
      <div class="rounded-2xl bg-[#181a20] border border-white/[0.08] p-4 flex flex-col gap-4">
        <div class="flex items-start gap-3 h-[60px]">
          <div class="bone w-12 h-12 rounded-xl"></div>
          <div class="flex-1 space-y-2.5">
            <div class="bone h-6 w-16"></div>
            <div class="bone h-4 w-3/4"></div>
          </div>
        </div>
        <div class="flex gap-1.5 pt-3 border-t border-white/[0.06]">
          <div class="bone h-10 w-10"></div>
          <div class="bone h-10 w-10"></div>
          <div class="bone h-10 w-10"></div>
          <div class="bone h-10 w-10 ml-auto"></div>
        </div>
      </div>
    {/each}
  </div>
</div>
