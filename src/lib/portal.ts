/**
 * Svelte action that teleports an element (e.g. a modal backdrop) to `document.body`
 * so `overflow-hidden` or `transform` ancestors never clip or trap `position: fixed`.
 */
export function portal(node: HTMLElement) {
  if (typeof document === "undefined") return {};
  document.body.appendChild(node);
  return {
    destroy() {
      if (node.parentNode) {
        node.parentNode.removeChild(node);
      }
    },
  };
}
