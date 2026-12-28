/** Open dialogs, the last one lies on top and is the only one that listens to the keyboard. */
const open: HTMLElement[] = [];

/**
 * Keyboard of a dialog panel: the cursor starts on `[data-first]` (on `[data-cancel]` when there is
 * none, or when the dialog asks about something dangerous), Tab stays inside, Esc calls
 * `onescape`, and on closing the cursor goes back to where it was. A panel inside `[inert]`
 * (something else covers it) hears nothing.
 */
export function modal(panel: HTMLElement, params: { onescape: () => void }) {
  let { onescape } = params;
  const before = document.activeElement;
  const first = panel.matches("[role=alertdialog]") ? null : panel.querySelector<HTMLElement>("[data-first]");
  (first ?? panel.querySelector<HTMLElement>("[data-cancel]"))?.focus();
  open.push(panel);

  function onkeydown(e: KeyboardEvent) {
    // A menu or another dialog on top has already used the key.
    if (e.defaultPrevented || panel !== open.findLast((el) => !el.closest("[inert]"))) return;
    if (e.key === "Escape") {
      e.preventDefault();
      onescape();
    }
    if (e.key !== "Tab") return;
    const stops = [...panel.querySelectorAll<HTMLElement>("button, input, select, textarea, [tabindex]")].filter(
      (el) => !el.matches(":disabled, [tabindex='-1']") && !el.closest("[inert]") && el.offsetParent !== null,
    );
    const at = stops.indexOf(document.activeElement as HTMLElement);
    const next = at === -1 ? 0 : e.shiftKey && at === 0 ? stops.length - 1 : !e.shiftKey && at === stops.length - 1 ? 0 : -1;
    if (next === -1) return;
    e.preventDefault();
    stops[next]?.focus();
  }
  window.addEventListener("keydown", onkeydown);

  return {
    update(next: { onescape: () => void }) {
      onescape = next.onescape;
    },
    destroy() {
      window.removeEventListener("keydown", onkeydown);
      open.splice(open.indexOf(panel), 1);
      if (before instanceof HTMLElement && before.isConnected) before.focus({ preventScroll: true });
    },
  };
}
