<!-- A button with a small panel that grows out of it. Stays inside the window. -->
<script lang="ts">
  import { tick, type Snippet } from "svelte";
  import { pop, popOut } from "$lib/motion";

  interface Props {
    /** Said to a screen reader, and shown when the pointer rests on it */
    label: string;
    button: Snippet;
    children: Snippet<[() => void]>;
    /** Classes of the button */
    look?: string;
    width?: number;
    disabled?: boolean;
    pressed?: boolean;
    onopen?: () => void;
    onclose?: () => void;
  }
  let { label, button, children, look = "bar-btn", width = 260, disabled = false, pressed = false, onopen, onclose }: Props = $props();

  let open = $state(false);
  let opener = $state<HTMLButtonElement>();
  let panel = $state<HTMLElement>();
  let at = $state({ x: 0, y: 0, max: 400 });

  async function toggle() {
    if (open) return close();
    const r = opener!.getBoundingClientRect();
    at = { x: Math.max(8, Math.min(r.left, window.innerWidth - width - 8)), y: r.bottom + 6, max: Math.max(200, window.innerHeight - r.bottom - 18) };
    open = true;
    onopen?.();
    await tick();
    (panel?.querySelector<HTMLElement>("[data-first]") ?? panel)?.focus({ preventScroll: true });
  }
  function close(focus = true) {
    if (!open) return;
    open = false;
    onclose?.();
    if (focus) opener?.focus({ preventScroll: true });
  }
  function onkeydown(e: KeyboardEvent) {
    if (e.key !== "Escape") return;
    e.preventDefault();
    e.stopPropagation();
    close();
  }
  function outside(e: PointerEvent) {
    if (open && !panel?.contains(e.target as Node) && !opener?.contains(e.target as Node)) close(false);
  }
</script>

<svelte:window onpointerdowncapture={outside} onresize={() => close(false)} />

<button bind:this={opener} type="button" {disabled} aria-label={label} title={label} aria-expanded={open} data-on={pressed || open || undefined} onclick={toggle} class={look}>{@render button()}</button>
{#if open}
  <div bind:this={panel} role="dialog" tabindex="-1" aria-label={label} {onkeydown} in:pop out:popOut class="no-print fixed z-50 rounded-2xl bg-[#1b1e25] border border-white/[0.14] shadow-2xl p-3 overflow-y-auto scrollbar-thin outline-none text-zinc-100" style="left: {at.x}px; top: {at.y}px; width: {width}px; max-height: {at.max}px; transform-origin: top left;">
    {@render children(() => close())}
  </div>
{/if}
