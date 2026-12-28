<!-- Small picture of a sheet as it is in the document now. A copy of what is drawn: no second rendering. -->
<script lang="ts">
  interface Props { sheet: string; w: number; h: number; fill?: string; /** Largest width and height in px */ box?: [number, number]; key: unknown }
  let { sheet, w, h, fill, box = [92, 92], key }: Props = $props();
  const PX = 96 / 25.4;
  let k = $derived(Math.min(box[0] / (w * PX), box[1] / (h * PX)));
  let host = $state<HTMLElement>();
  let empty = $state(true);

  $effect(() => {
    void [key, sheet];
    const at = host;
    if (!at) return;
    const timer = setTimeout(() => {
      const from = document.querySelector<HTMLElement>(`.booklet-workspace-container [data-sheet="${sheet}"]`);
      empty = !from;
      if (!from) return at.replaceChildren();
      const copy = from.cloneNode(true) as HTMLElement;
      copy.removeAttribute("data-sheet");
      copy.querySelectorAll("[data-piece]").forEach((e) => e.removeAttribute("data-piece"));
      copy.querySelectorAll("[id]").forEach((e) => e.removeAttribute("id"));
      copy.style.margin = "0";
      copy.style.boxShadow = "none";
      at.replaceChildren(copy);
    }, 250);
    return () => clearTimeout(timer);
  });
</script>

<span class="relative block overflow-hidden rounded-[4px] shrink-0" style="width: {w * PX * k}px; height: {h * PX * k}px; background: {fill || '#fff'};" aria-hidden="true">
  <span bind:this={host} class="block pointer-events-none origin-top-left" style="width: {w * PX}px; height: {h * PX}px; transform: scale({k});" inert></span>
  {#if empty}<span class="absolute inset-0 bg-zinc-300"></span>{/if}
</span>
