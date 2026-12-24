<script lang="ts">
  import type { Component, Snippet } from "svelte";
  let { sheet: Sheet, props }: { sheet: Component<any>; props: Record<string, unknown> } = $props();
</script>

{#snippet frame(content: Snippet)}<div class="paper">{@render content()}</div>{/snippet}
<Sheet {...props} {frame} />
