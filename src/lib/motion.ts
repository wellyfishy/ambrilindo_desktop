import { tick } from "svelte";
import type { TransitionConfig } from "svelte/transition";

/** The user asked Windows for less motion. */
export function isCalm(): boolean {
  return typeof window === "undefined" || window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}

/** Leaves the button slowly enough to see where the panel comes from, then lands softly. */
const settle = (t: number) => Math.pow(t, 1.6) / (Math.pow(t, 1.6) + Math.pow(1 - t, 2.6));

// The button pressed last: a dialog that opens right after it grows out of it.
let pressed: { el: HTMLElement; at: number } | null = null;
if (typeof window !== "undefined") {
  window.addEventListener(
    "click",
    (e) => {
      const el = e.target instanceof Element ? e.target.closest<HTMLElement>("button") : null;
      if (el) pressed = { el, at: performance.now() };
    },
    true,
  );
}

const openers = new WeakMap<Element, HTMLElement>();

function rectOf(el: HTMLElement | undefined): DOMRect | null {
  if (!el?.isConnected) return null;
  const r = el.getBoundingClientRect();
  return r.width > 0 && r.height > 0 ? r : null;
}

function between(node: Element, opener: HTMLElement | undefined, duration: number): TransitionConfig {
  const from = rectOf(opener);
  if (!from) {
    return { duration: duration * 0.7, easing: settle, css: (t, u) => `opacity: ${t}; transform: scale(${1 - 0.06 * u})` };
  }
  const to = node.getBoundingClientRect();
  const dx = from.left + from.width / 2 - (to.left + to.width / 2);
  const dy = from.top + from.height / 2 - (to.top + to.height / 2);
  const cutX = Math.max(0, (to.width - from.width) / 2);
  const cutY = Math.max(0, (to.height - from.height) / 2);
  const panel = getComputedStyle(node).backgroundColor;
  const button = getComputedStyle(opener!).backgroundColor;
  return {
    duration,
    easing: settle,
    css: (t, u) => {
      // Past the edge at the end, so the shadow is not cut off.
      const room = 60 * Math.pow(t, 6);
      return `transform: translate(${dx * u}px, ${dy * u}px);
        clip-path: inset(${cutY * u - room}px ${cutX * u - room}px round ${12 + 4 * t}px);
        background-color: color-mix(in srgb, ${panel} ${Math.min(100, t * 160)}%, ${button});
        --grown: ${Math.max(0, (t - 0.45) / 0.55)};`;
    },
  };
}

/**
 * Dialog panel: the pressed button itself becomes the panel. Put `grows` in the panel's class so
 * its content fades in with it. Use as `in:growIn|global out:growOut|global`.
 */
export function growIn(node: Element, params: { off?: boolean } = {}): TransitionConfig {
  if (params.off || isCalm()) return { duration: 0 };
  const opener = pressed && performance.now() - pressed.at < 600 && !node.contains(pressed.el) ? pressed.el : undefined;
  const config = between(node, opener, 420);
  if (opener && rectOf(opener)) {
    openers.set(node, opener);
    opener.style.visibility = "hidden";
    // Not in growOut: Svelte does not call that again when the dialog was reopened while closing.
    node.addEventListener("outrostart", () => (opener.style.visibility = ""), { once: true });
  }
  return config;
}

export function growOut(node: Element, params: { off?: boolean } = {}): TransitionConfig {
  const opener = openers.get(node);
  if (params.off || isCalm()) return { duration: 0 };
  return between(node, opener, 260);
}

/** Dialog backdrop: dims the page without fading the panel inside it. */
export function dim(node: Element, params: { duration?: number; off?: boolean } = {}): TransitionConfig {
  if (params.off || isCalm()) return { duration: 0 };
  const color = getComputedStyle(node).backgroundColor;
  return {
    duration: params.duration ?? 260,
    css: (t) => `background-color: color-mix(in srgb, ${color} ${t * 100}%, transparent); backdrop-filter: blur(${4 * t}px)`,
  };
}

/**
 * Content that makes way for other content inside the same box (tabs in a dialog). Usage:
 *   <div class="swap" use:glideHeight={tab}>
 *     {#if tab === "a"}<div in:swapIn={{ from: -1 }} out:swapOut={{ to: -1 }}>…</div>{/if}
 *     {#if tab === "b"}<div in:swapIn={{ from: 1 }} out:swapOut={{ to: 1 }}>…</div>{/if}
 *   </div>
 * -1 is the left tab, 1 the right one, so the content moves the same way as the tab pill. The
 * parts of the new content follow each other (`.swap` in app.css).
 */
export function swapIn(_node: Element, { from }: { from: -1 | 1 }): TransitionConfig {
  if (isCalm()) return { duration: 0 };
  return { duration: 420, css: (t) => `--swap: ${t}; --swap-from: ${from * 56}px` };
}

export function swapOut(_node: Element, { to }: { to: -1 | 1 }): TransitionConfig {
  if (isCalm()) return { duration: 0 };
  return { duration: 150, css: (t, u) => `opacity: ${t * t}; transform: translateX(${to * 40 * u}px)` };
}

/** The box grows or shrinks to its new content instead of jumping. Can be interrupted at any time. */
export function glideHeight(node: HTMLElement, _shown: unknown) {
  const height = () => parseFloat(getComputedStyle(node).height);
  let running: Animation | null = null;
  let rest = height();
  const watch = new ResizeObserver(() => {
    if (!running) rest = height();
  });
  watch.observe(node);
  return {
    update(_next: unknown) {
      const from = running ? height() : rest;
      running?.cancel();
      running = null;
      // Content on its way out is inert.
      const next = [...node.children].find((c): c is HTMLElement => c instanceof HTMLElement && !c.inert);
      if (!next || isCalm()) return;
      rest = next.offsetHeight;
      const move = node.animate({ height: [`${from}px`, `${rest}px`], overflow: ["clip", "clip"] }, { duration: 360, easing: "cubic-bezier(0.3, 1.25, 0.4, 1)" });
      running = move;
      move.onfinish = () => {
        if (running === move) running = null;
      };
    },
    destroy() {
      watch.disconnect();
    },
  };
}

/** The text of a field was replaced by the app: it slides in, the field itself stays. */
export function retype(field: HTMLElement | null, from: -1 | 1) {
  if (!field || isCalm()) return;
  field.animate({ textIndent: [`${from * 28}px`, "0px"], color: ["transparent", getComputedStyle(field).color] }, { duration: 320, easing: "cubic-bezier(0.22, 1, 0.36, 1)" });
}

/**
 * Things that arrive one after the other (cards, table rows), from the given side. Only the first
 * ones wait their turn, so a long list is not late.
 */
export function deal(items: Iterable<Element>, { x = 0, y = 0, within }: { x?: number; y?: number; within?: HTMLElement }) {
  if (isCalm()) return;
  // No scroll bar that comes and goes because of the movement.
  if (within && within.scrollWidth <= within.clientWidth) within.animate({ overflowX: ["hidden", "hidden"] }, { duration: 680 });
  if (within && within.scrollHeight <= within.clientHeight) within.animate({ overflowY: ["hidden", "hidden"] }, { duration: 680 });
  let i = 0;
  for (const el of items) {
    if (i >= 40) break; // Below the fold.
    el.animate(
      { opacity: [0, 1], translate: [`${x}px ${y}px`, "0px 0px"] },
      { duration: 340, delay: Math.min(i++, 9) * 32, easing: "cubic-bezier(0.2, 1.3, 0.35, 1)", fill: "backwards" },
    );
  }
}

/** Deals the node's children when it appears, and again when `key` changes (another filter). */
export function dealChildren(node: HTMLElement, key: unknown) {
  const go = () => deal(node.children, { y: 28, within: node.parentElement ?? undefined });
  go();
  return {
    update(next: unknown) {
      if (next === key) return;
      key = next;
      go();
    },
  };
}

/** Skeleton handoff: the bones melt away while the content arrives under them (nobody waits for it). */
export function bonesOut(_node: Element): TransitionConfig {
  if (isCalm()) return { duration: 0 };
  return { duration: 170, css: (t) => `opacity: ${t * t}` };
}

/** A label or badge that takes the place of another one. */
export function pop(_node: Element): TransitionConfig {
  if (isCalm()) return { duration: 0 };
  return { duration: 260, easing: (t) => 1 + 2.7 * Math.pow(t - 1, 3) + 1.7 * Math.pow(t - 1, 2), css: (t) => `opacity: ${Math.min(1, t * 2)}; scale: ${0.8 + 0.2 * t}` };
}

/** Same, for things that also leave. */
export function popOut(_node: Element): TransitionConfig {
  if (isCalm()) return { duration: 0 };
  return { duration: 120, css: (t) => `opacity: ${t}; scale: ${0.9 + 0.1 * t}` };
}

type KeptCards = Map<string, { el: HTMLElement; box: DOMRect }>;

const cardsIn = (root: Element, kind = "") => root.querySelectorAll<HTMLElement>(kind ? `[data-card^="${kind}"]` : "[data-card]");

/**
 * Where the cards are, before a change. Every card has a `data-card` that stays the same when it
 * moves. `kind`: only the cards whose `data-card` starts with this (for cards that hold cards).
 */
export function keepCards(root: Element, kind = ""): KeptCards {
  const kept: KeptCards = new Map();
  if (!isCalm()) for (const el of cardsIn(root, kind)) kept.set(el.dataset.card!, { el, box: el.getBoundingClientRect() });
  return kept;
}

/**
 * After the change: cards that moved travel to their new place, new ones come out of the card named
 * in `data-from` (or pop up), and one that is gone shrinks away. Nothing waits for it.
 */
export function flyCards(root: Element, before: KeptCards, scroller: HTMLElement, kind = "") {
  if (isCalm()) return;
  const near = (d: number) => Math.max(-320, Math.min(320, d));
  const spring = "cubic-bezier(0.25, 1.3, 0.4, 1)";
  const now = [...cardsIn(root, kind)];
  const fresh = now.filter((el) => !before.has(el.dataset.card!));
  const inGrid = fresh.filter((el) => scroller.contains(el));
  if (inGrid.length === 1) inGrid[0].scrollIntoView({ block: "nearest", inline: "nearest" });
  for (const el of now) {
    const old = before.get(el.dataset.card!);
    if (!old) continue;
    const box = el.getBoundingClientRect();
    const [dx, dy] = [near(old.box.left - box.left), near(old.box.top - box.top)];
    if (Math.abs(dx) + Math.abs(dy) < 2) continue;
    el.animate({ translate: [`${dx}px ${dy}px`, "0px 0px"], zIndex: [6, 6] }, { duration: 340, easing: spring });
  }
  if (inGrid.length > 3) deal(inGrid, { y: 24, within: scroller });
  else {
    for (const el of inGrid) {
      const from = before.get(el.dataset.from ?? "")?.box;
      const box = el.getBoundingClientRect();
      const start = from ? `${near(from.left - box.left)}px ${near(from.top - box.top)}px` : "0px 0px";
      el.animate({ opacity: [0, 1], offset: [0, 0.4] }, { duration: 340 });
      el.animate({ translate: [start, "0px 0px"], scale: ["0.8", "1"], zIndex: [6, 6] }, { duration: 340, easing: spring });
    }
  }
  const keys = new Set(now.map((el) => el.dataset.card));
  const gone = [...before].filter(([key, { el }]) => !keys.has(key) && !el.isConnected && el.dataset.from !== undefined);
  if (gone.length > 3) return;
  for (const [, { el, box }] of gone) {
    el.inert = true;
    el.removeAttribute("data-card");
    el.style.cssText = `position: fixed; left: ${box.left}px; top: ${box.top}px; width: ${box.width}px; height: ${box.height}px; margin: 0; z-index: 30; pointer-events: none`;
    document.body.append(el);
    el.animate({ opacity: [1, 0], scale: ["1", "0.75"] }, { duration: 150, easing: "ease-in", fill: "forwards" });
    // Not when the animation ends: a hidden window does not report that.
    setTimeout(() => el.remove(), 150);
  }
}

const marks = new Map<string, { el: Element | null; box: DOMRect | null }>();

/**
 * The mark behind the chosen item of a list (tabs, sidebar): it slides over from the item chosen
 * before. Put `<span class="mark" use:glideMark={{ group, on }}></span>` last in every item, and
 * `relative isolate` on the item. Keeps sliding from where it is when the choice changes again.
 */
export function glideMark(node: HTMLElement, params: { group: string; on: boolean }) {
  let on = params.on;
  let running: Animation[] = [];
  const stop = () => {
    running.forEach((a) => a.cancel());
    running = [];
  };
  const group = () => {
    let g = marks.get(params.group);
    if (!g) marks.set(params.group, (g = { el: null, box: null }));
    return g;
  };
  node.dataset.on = String(on);
  if (on) marks.set(params.group, { el: node, box: null });
  return {
    update(next: { group: string; on: boolean }) {
      if (next.on === on) return;
      on = next.on;
      const g = group();
      if (!on) {
        if (g.el === node) {
          g.box = node.getBoundingClientRect();
          g.el = null;
        }
        stop();
        node.dataset.on = "false";
        return;
      }
      const from = g.el?.isConnected ? g.el.getBoundingClientRect() : g.box;
      g.el = node;
      g.box = null;
      node.dataset.on = "true";
      if (!from || !from.width || isCalm()) return;
      const to = node.getBoundingClientRect();
      // Far away (another part of a long sidebar): only the last stretch.
      const near = (d: number) => Math.max(-240, Math.min(240, d));
      const timing = { duration: 320, easing: "cubic-bezier(0.3, 1.35, 0.45, 1)" };
      running = [
        node.animate({ translate: [`${near(from.left - to.left)}px ${near(from.top - to.top)}px`, "0px 0px"] }, timing),
        node.animate({ width: [`${from.width}px`, `${to.width}px`], height: [`${from.height}px`, `${to.height}px`] }, { duration: 260, easing: "cubic-bezier(0.22, 1, 0.36, 1)" }),
      ];
    },
    destroy() {
      const g = marks.get(params.group);
      if (g?.el === node) marks.delete(params.group);
    },
  };
}

/**
 * Workspace pages (`.page` elements directly inside the node): the new page comes from the side of
 * the chosen channel in the sidebar, the old one leaves faster the other way. `place` is the
 * channel's position in the sidebar.
 */
export function switchPages(node: HTMLElement, place: number) {
  let direction = 1;
  // An element that was taken out of the page forgets how far it was scrolled.
  const scrolled = new Map<Element, [number, number]>();
  const onScroll = (e: Event) => {
    if (e.target instanceof Element) scrolled.set(e.target, [e.target.scrollLeft, e.target.scrollTop]);
  };

  /** Svelte has already closed the old page: its dead elements are shown once more while they leave. */
  function leave(page: HTMLElement) {
    if (page.getElementsByTagName("*").length > 4000) return;
    page.inert = true;
    page.setAttribute("aria-hidden", "true");
    page.dataset.gone = "";
    for (const el of page.querySelectorAll("[id]")) el.removeAttribute("id");
    node.append(page);
    scrolled.forEach(([left, top], el) => {
      if (page.contains(el)) el.scrollTo({ left, top, behavior: "instant" });
    });
    page.animate({ opacity: [1, 0], translate: ["0px 0px", `0px ${direction * -36}px`] }, { duration: 130, easing: "ease-in", fill: "forwards" });
    // Not when the animation ends: a hidden window does not report that.
    setTimeout(() => page.remove(), 130);
  }

  // Runs before the browser paints, so nothing flashes.
  const observer = new MutationObserver((records) => {
    const isPage = (n: Node): n is HTMLElement => n instanceof HTMLElement && n.classList.contains("page") && !("gone" in n.dataset);
    const removed = records.flatMap((r) => [...r.removedNodes]).filter(isPage);
    const added = records.flatMap((r) => [...r.addedNodes]).filter(isPage);
    if (!isCalm() && added.length > 0) {
      for (const page of added) {
        if (!page.isConnected) continue;
        page.animate({ opacity: [0, 1], offset: [0, 0.5] }, { duration: 340 });
        page.animate({ translate: [`0px ${direction * 64}px`, "0px 0px"] }, { duration: 340, easing: "cubic-bezier(0.2, 1.2, 0.35, 1)" });
      }
      // Fast changes: only the last page that was visible leaves.
      node.querySelectorAll(":scope > [data-gone]").forEach((el) => el.remove());
      const old = removed.find((p) => !p.isConnected);
      if (old) leave(old);
    }
    scrolled.clear();
  });
  observer.observe(node, { childList: true });
  node.addEventListener("scroll", onScroll, { capture: true, passive: true });
  return {
    update(next: number) {
      if (next !== place) direction = next > place ? 1 : -1;
      place = next;
    },
    destroy() {
      observer.disconnect();
      node.removeEventListener("scroll", onScroll, true);
    },
  };
}

/**
 * Changes the page so that elements with the same `view-transition-name` before and after turn
 * into each other. `change` must be instant: the page stands still while it runs.
 */
export async function morphPage(change: () => void, onEnd: () => void = () => {}): Promise<void> {
  const apply = async () => {
    change();
    await tick();
  };
  if (!document.startViewTransition || isCalm()) {
    await apply();
    onEnd();
    return;
  }
  const transition = document.startViewTransition(apply);
  // Skipped (window hidden, or a newer change took over): the page has changed all the same.
  transition.ready.catch(() => {});
  transition.finished.catch(() => {}).then(onEnd);
  await transition.updateCallbackDone;
}

/**
 * Cards that move between two boxes that scroll on their own, where `flyCards` would be cut off: a
 * copy travels over everything while the real one is already in its place and can be used. Only the
 * named ones, and only where both ends can be seen.
 */
export function carryCards(root: Element, before: KeptCards, ids: string[]) {
  if (isCalm() || ids.length > 4) return;
  const page = root.getBoundingClientRect();
  const seen = (b: DOMRect) => b.top > page.top && b.bottom < page.bottom && b.left > page.left && b.right < page.right;
  for (const el of cardsIn(root)) {
    const old = ids.includes(el.dataset.card!) ? before.get(el.dataset.card!)?.box : undefined;
    const box = el.getBoundingClientRect();
    if (!old || !seen(old) || !seen(box) || Math.abs(old.left - box.left) + Math.abs(old.top - box.top) < 2) continue;
    const copy = el.cloneNode(true) as HTMLElement;
    copy.inert = true;
    copy.removeAttribute("data-card");
    copy.style.cssText = `position: fixed; left: ${box.left}px; top: ${box.top}px; width: ${box.width}px; height: ${box.height}px; margin: 0; z-index: 70; pointer-events: none; border-radius: 8px; background: #3f3f46; box-shadow: 0 10px 24px rgb(0 0 0 / 0.5)`;
    document.body.append(copy);
    copy.animate(
      { translate: [`${old.left - box.left}px ${old.top - box.top}px`, "0px 0px"], scale: ["1", "1.06", "1"] },
      { duration: 280, easing: "cubic-bezier(0.25, 1.15, 0.4, 1)", fill: "forwards" },
    );
    el.animate({ opacity: [0, 0] }, { duration: 260 });
    // Not when the animation ends: a hidden window does not report that.
    setTimeout(() => copy.remove(), 280);
  }
}

/** Content that takes the place of other content, from the side of what was chosen (px). */
export function arrive(_node: Element, { x = 0, y = 0 }: { x?: number; y?: number } = {}): TransitionConfig {
  if (isCalm()) return { duration: 0 };
  return {
    duration: 320,
    easing: (t) => 1 + 2.2 * Math.pow(t - 1, 3) + 1.2 * Math.pow(t - 1, 2),
    css: (t, u) => `opacity: ${Math.min(1, t * 1.6)}; translate: ${x * u}px ${y * u}px`,
  };
}

/** Brings what was just made into view and lets its edge light up once. */
export function spotlight(el: HTMLElement | null | undefined) {
  if (!el) return;
  el.scrollIntoView({ block: "center", behavior: isCalm() ? "auto" : "smooth" });
  el.animate([{ outline: "2px solid rgb(251 191 36)", outlineOffset: "0px" }, { outline: "2px solid rgb(251 191 36)", outlineOffset: "0px", offset: 0.6 }, { outline: "2px solid rgb(251 191 36 / 0)", outlineOffset: "0px" }], { duration: 1800, easing: "ease-out" });
}
