import { isCalm } from "./motion";

/**
 * Makes every button and dialog of the main window react, without a line in the components:
 * - hover: the button grows by the same few pixels whatever its size, lights up, its icon jumps
 *   (styles: "Punch" in app.css);
 * - click: it springs back from a squeeze. This runs after the click, never on pointer down: a
 *   button that shrinks under the pointer loses clicks at its edge;
 * - dialogs and menus spring out of the point that was pressed, dialogs go back to it.
 * Anything inside `data-still` is left alone (match control: many fast presses), and so are
 * buttons with `data-own-hover` and dialogs that use growIn/growOut (class `grows`).
 */

const TARGET = 'button, a[href], summary, [role="button"], label.cursor-pointer, li.cursor-pointer, div.cursor-pointer, tr.cursor-pointer';
/** Growth on each side, in px. */
const GROWTH = 3;
const SPRING = "cubic-bezier(0.3, 1.5, 0.5, 1)";

type Point = { x: number; y: number };

const isDialog = (el: Element) =>
  el.classList.contains("fixed") && el.classList.contains("inset-0") && el.classList.contains("justify-center") && el.className.includes("bg-black/") && !el.querySelector(":scope > .grows");
const isPopover = (el: Element) => (el.classList.contains("absolute") || el.classList.contains("fixed")) && !el.classList.contains("inset-0") && /\bshadow-(xl|2xl)\b/.test(el.className);

/** Room on every side before something would cut the button off or start to scroll. */
function hasRoom(el: Element, box: DOMRect): boolean {
  for (let p = el.parentElement; p && p !== document.body; p = p.parentElement) {
    const { overflowX, overflowY } = getComputedStyle(p);
    if (overflowX === "visible" && overflowY === "visible") continue;
    const r = p.getBoundingClientRect();
    return box.left - r.left > GROWTH && r.left + p.clientLeft + p.clientWidth - box.right > GROWTH && box.top - r.top > GROWTH && r.bottom - box.bottom > GROWTH;
  }
  return true;
}

function panelOf(dialog: Element): HTMLElement | null {
  const children = [...dialog.children].filter((c): c is HTMLElement => c instanceof HTMLElement && !c.classList.contains("inset-0"));
  return children.sort((a, b) => b.offsetWidth * b.offsetHeight - a.offsetWidth * a.offsetHeight)[0] ?? null;
}

export function startPunch(): () => void {
  let hovered: Element | null = null;
  let pressed: (Point & { at: number }) | null = null;
  const origins = new WeakMap<Element, Point | null>();
  const seen = new WeakSet<Element>();

  function targetOf(e: Event): HTMLElement | null {
    const el = e.target instanceof Element ? e.target.closest<HTMLElement>(TARGET) : null;
    // A see-through layer that closes a menu is a button as well.
    if (!el || (el.classList.contains("fixed") && el.classList.contains("inset-0")) || el.closest("[data-still], [data-own-hover]")) return null;
    return el;
  }

  function onOver(e: PointerEvent) {
    if (e.pointerType === "touch") return;
    const el = targetOf(e);
    if (el === hovered) return;
    hovered = el;
    if (!el) return;
    // Before the first hover style: a gradient of its own must not be painted over.
    if (!el.dataset.hover && getComputedStyle(el).backgroundImage === "none") el.dataset.lit = "";
    const box = el.getBoundingClientRect();
    const grows = !(el instanceof HTMLTableRowElement) && hasRoom(el, box);
    el.dataset.hover = grows ? "grow" : box.height <= 80 && !(el instanceof HTMLTableRowElement) ? "slide" : "light";
    if (grows) el.style.setProperty("--pop", String(Math.min(1.14, 1 + (2 * GROWTH) / Math.max(1, box.width))));
  }

  function onDown(e: PointerEvent) {
    pressed = { x: e.clientX, y: e.clientY, at: performance.now() };
  }

  let sprung: { el: Element; at: number } | null = null;
  function onClick(e: MouseEvent) {
    const el = targetOf(e);
    if (!el || isCalm() || el instanceof HTMLTableRowElement) return;
    // A label clicks its input as well: that is one press.
    if (sprung?.el === el && performance.now() - sprung.at < 60) return;
    sprung = { el, at: performance.now() };
    if (e.detail === 0) {
      const r = el.getBoundingClientRect();
      pressed = { x: r.left + r.width / 2, y: r.top + r.height / 2, at: performance.now() };
    }
    el.animate({ scale: [String(Math.max(0.88, 1 - 12 / Math.max(1, el.offsetWidth)))], offset: [0] }, { duration: 260, easing: SPRING });
  }

  const recentPress = (): Point | null => (pressed && performance.now() - pressed.at < 700 ? pressed : null);

  function originOf(panel: HTMLElement, from: Point | null): string {
    if (!from) return "50% 50%";
    const r = panel.getBoundingClientRect();
    return `${from.x - r.left}px ${from.y - r.top}px`;
  }

  function open(dialog: Element) {
    const panel = panelOf(dialog);
    if (!panel) return;
    const from = recentPress();
    origins.set(dialog, from);
    const transformOrigin = originOf(panel, from);
    dialog.animate({ backgroundColor: ["transparent"], backdropFilter: ["blur(0)"], offset: [0] }, { duration: 200 });
    panel.animate({ opacity: [0, 1], offset: [0, 0.4] }, { duration: 300 });
    panel.animate({ scale: [from ? "0.5" : "0.88", "1"], transformOrigin: [transformOrigin, transformOrigin] }, { duration: 300, easing: "cubic-bezier(0.2, 1.15, 0.3, 1)" });
  }

  function popover(el: HTMLElement) {
    const from = recentPress();
    const r = el.getBoundingClientRect();
    const within = from && { x: Math.min(r.right, Math.max(r.left, from.x)), y: Math.min(r.bottom, Math.max(r.top, from.y)) };
    const transformOrigin = originOf(el, within);
    el.animate({ opacity: [0, 1], offset: [0, 0.5] }, { duration: 180 });
    el.animate({ scale: ["0.8", "1"], transformOrigin: [transformOrigin, transformOrigin] }, { duration: 200, easing: "cubic-bezier(0.2, 1.3, 0.4, 1)" });
  }

  /** Svelte has already removed the dialog: show the dead element once more while it shrinks. */
  function close(dialog: HTMLElement) {
    seen.add(dialog);
    dialog.inert = true;
    dialog.style.pointerEvents = "none";
    dialog.setAttribute("aria-hidden", "true");
    for (const el of [dialog, ...dialog.querySelectorAll("[id], [role], [aria-modal]")]) for (const name of ["id", "role", "aria-modal"]) el.removeAttribute(name);
    document.body.append(dialog);
    const panel = panelOf(dialog);
    const transformOrigin = panel ? originOf(panel, origins.get(dialog) ?? null) : "";
    panel?.animate({ opacity: [1, 0], scale: ["1", "0.7"], transformOrigin: [transformOrigin, transformOrigin] }, { duration: 160, easing: "ease-in", fill: "forwards" });
    dialog.animate({ backgroundColor: ["transparent"], backdropFilter: ["blur(0)"], offset: [1] }, { duration: 160, fill: "forwards" });
    // Not when the animation ends: a hidden window does not report that.
    setTimeout(() => dialog.remove(), 160);
  }

  // Runs before the browser paints, so nothing flashes.
  const observer = new MutationObserver((records) => {
    if (isCalm()) return;
    const closed: HTMLElement[] = [];
    let opened = false;
    for (const { addedNodes, removedNodes, target } of records) {
      for (const node of addedNodes) {
        if (!(node instanceof HTMLElement) || seen.has(node) || !node.isConnected || node.closest("[data-still]")) continue;
        if (isDialog(node)) {
          seen.add(node);
          opened = true;
          open(node);
        } else if (isPopover(node)) {
          seen.add(node);
          popover(node);
        }
      }
      for (const node of removedNodes) {
        if (!(node instanceof HTMLElement) || node.isConnected || node.inert || !isDialog(node)) continue;
        if (target instanceof Element && target.closest("[data-still]")) continue;
        closed.push(node);
      }
    }
    // One dialog that makes way for the next: only the new one moves.
    if (!opened) new Set(closed).forEach(close);
  });

  document.documentElement.dataset.punch = "";
  observer.observe(document.body, { childList: true, subtree: true });
  document.addEventListener("pointerover", onOver, true);
  document.addEventListener("pointerdown", onDown, true);
  document.addEventListener("click", onClick, true);
  return () => {
    delete document.documentElement.dataset.punch;
    observer.disconnect();
    document.removeEventListener("pointerover", onOver, true);
    document.removeEventListener("pointerdown", onDown, true);
    document.removeEventListener("click", onClick, true);
  };
}
