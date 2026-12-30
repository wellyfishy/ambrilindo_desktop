<!--
  The hands of the editor: choosing, moving, sizing, turning and typing, on the sheet itself.
  Lies over the sheets, only draws lines and handles, and is never printed.
-->
<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import { tick, untrack } from "svelte";
  import Icon, { type IconName } from "$lib/components/print_design/Icon.svelte";
  import { isCalm, pop } from "$lib/motion";
  import * as cmd from "$lib/print_design/commands";
  import { cropInto, fitCrop, keepCrop, zoomCrop, type Crop } from "$lib/print_design/crop";
  import { fillText, fromTyping, hasField, imageUrl, toTyping, type SheetFields } from "$lib/print_design/fields";
  import { around, bounds, resize, scaleAll, sized, snap, tidy, turnTo, type Box, type Guide, type Handle } from "$lib/print_design/geometry";
  import type { DesignStore } from "$lib/print_design/store.svelte";
  import { hugStyle, textStyle } from "$lib/print_design/text_style";
  import { PX_PER_MM, type DesignElement, type ImageElement, type TextElement } from "$lib/print_design/types";

  interface Props {
    store: DesignStore;
    canvas: HTMLElement;
    scale: number;
    fields: SheetFields;
    /** A list, roster or bracket was double clicked. */
    onblock?: () => void;
    /** Pictures were dropped on the sheet, `at` in mm. */
    onfiles?: (files: File[], at: { x: number; y: number }) => void;
    onpasteText?: (text: string) => void;
  }
  let { store, canvas, scale, fields, onblock, onfiles, onpasteText }: Props = $props();

  /** Screen px in one mm of the sheet */
  let mm = $derived(PX_PER_MM * scale);
  let page = $derived(store.activePage);

  // ---- where the sheet is ----
  let origin = $state.raw({ x: 0, y: 0 });
  function locate() {
    const el = store.sheetEl;
    if (!el) return;
    const s = el.getBoundingClientRect(), c = canvas.getBoundingClientRect();
    const x = s.left - c.left + canvas.scrollLeft - canvas.clientLeft, y = s.top - c.top + canvas.scrollTop - canvas.clientTop;
    if (Math.abs(x - origin.x) > 0.2 || Math.abs(y - origin.y) > 0.2) origin = { x, y };
  }
  $effect(() => {
    void [store.active, scale, store.design];
    untrack(locate);
    const frame = requestAnimationFrame(locate);
    return () => cancelAnimationFrame(frame);
  });
  $effect(() => {
    const book = canvas.querySelector(".booklet-zoom-wrapper");
    if (!book) return;
    const watch = new ResizeObserver(locate);
    watch.observe(book);
    watch.observe(canvas);
    return () => watch.disconnect();
  });

  // ---- what is chosen, with the height it really has ----
  let boxes = $state.raw<DesignElement[]>([]);
  let typed = $state(0);
  function measure() {
    boxes = store.chosen.map((e) => store.real(e));
  }
  $effect(() => {
    void [store.chosen, store.sheetEl, typed, scale];
    untrack(measure);
    // The letters may arrive later, and a long text shrinks after it is drawn.
    const frame = requestAnimationFrame(measure);
    return () => cancelAnimationFrame(frame);
  });
  let one = $derived(boxes.length === 1 ? boxes[0] : null);
  let whole = $derived(boxes.length > 0 ? around(boxes) : null);
  let locked = $derived(boxes.length > 0 && boxes.every((e) => e.locked));
  let typing = $derived(store.typing ? (store.here.find((e): e is TextElement => e.id === store.typing && e.type === "text") ?? null) : null);
  let cropping = $derived(store.cropping ? (store.here.find((e): e is ImageElement => e.id === store.cropping && e.type === "image") ?? null) : null);

  let act = $state<"" | "move" | "resize" | "turn" | "marquee" | "pan" | "crop">("");
  let guides = $state.raw<Guide[]>([]);
  let marquee = $state.raw<Box | null>(null);
  let hover = $state.raw<{ x: number; y: number; w: number; h: number; name: string } | null>(null);
  let note = $state("");

  // ---- what lies under the pointer ----
  interface Hit { sheet: HTMLElement; id: string | null; locked: boolean; block: boolean; el: HTMLElement | null }
  function hit(x: number, y: number): Hit | null {
    const under = document.elementsFromPoint(x, y);
    const sheet = under.map((e) => e.closest<HTMLElement>("[data-sheet]")).find((e) => e && canvas.contains(e));
    if (!sheet) return null;
    const near = (r: DOMRect, by: number) => x >= r.left - by && x <= r.right + by && y >= r.top - by && y <= r.bottom + by;
    /** The line of a part that is only a line, not the room above it */
    const onLine = (e: HTMLElement) => {
      const r = e.getBoundingClientRect();
      return !e.dataset.line || Math.abs(y - (e.dataset.line === "bottom" ? r.bottom : r.top)) < 6;
    };
    const direct = [...new Set(under.map((e) => e.closest<HTMLElement>("[data-piece]")))].filter((e): e is HTMLElement => !!e && sheet.contains(e) && onLine(e));
    const isLocked = (e: HTMLElement) => "lock" in e.dataset || "locked" in e.dataset;
    const isBlock = (e: HTMLElement) => "block" in e.dataset;
    const thin = [...sheet.querySelectorAll<HTMLElement>("[data-piece]")].filter((e) => {
      const r = e.getBoundingClientRect();
      return !isLocked(e) && onLine(e) && (e.dataset.line ? near(r, 5) : Math.min(r.width, r.height) < 10 && near(r, 5));
    });
    const el = direct.find((e) => !isLocked(e) && !isBlock(e)) ?? thin.at(-1) ?? direct.find((e) => !isLocked(e)) ?? direct[0] ?? null;
    return { sheet, id: el?.dataset.piece ?? null, locked: !!el && isLocked(el), block: !!el && isBlock(el), el };
  }

  function work(sheet: HTMLElement): boolean {
    const ok = store.open(sheet);
    if (ok) locate();
    return ok;
  }
  const family = (id: string): string[] => {
    const g = store.here.find((e) => e.id === id)?.group;
    return g ? store.here.filter((e) => e.group === g).map((e) => e.id) : [id];
  };

  const toMm = (e: { clientX: number; clientY: number }) => {
    const s = store.sheetEl!.getBoundingClientRect();
    return { x: (e.clientX - s.left) / mm, y: (e.clientY - s.top) / mm };
  };

  // ---- one drag from press to release ----
  let stop: (() => void) | null = null;
  function follow(e: PointerEvent, move: (e: PointerEvent, dx: number, dy: number) => void, done: (moved: boolean, cancelled: boolean) => void) {
    stop?.();
    const x0 = e.clientX, y0 = e.clientY, scroll = { x: canvas.scrollLeft, y: canvas.scrollTop };
    let moved = false, frame = 0;
    let last = e;
    const run = () => {
      frame = 0;
      move(last, (last.clientX - x0 + canvas.scrollLeft - scroll.x) / mm, (last.clientY - y0 + canvas.scrollTop - scroll.y) / mm);
    };
    const onmove = (ev: PointerEvent) => {
      if (!moved && Math.hypot(ev.clientX - x0, ev.clientY - y0) < 4) return;
      moved = true;
      hover = null;
      last = ev;
      frame ||= requestAnimationFrame(run);
    };
    const end = (cancelled: boolean) => {
      if (frame) {
        cancelAnimationFrame(frame);
        if (!cancelled) run();
      }
      window.removeEventListener("pointermove", onmove);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("pointercancel", lost);
      window.removeEventListener("blur", lost);
      stop = null;
      done(moved, cancelled);
      act = "";
      guides = [];
      note = "";
    };
    const up = () => end(false), lost = () => end(true);
    window.addEventListener("pointermove", onmove);
    window.addEventListener("pointerup", up);
    window.addEventListener("pointercancel", lost);
    window.addEventListener("blur", lost);
    stop = lost;
  }
  $effect(() => () => stop?.());

  /** Not out of reach: a bit of everything stays on the sheet. */
  function inReach(list: DesignElement[]): DesignElement[] {
    if (!page) return list;
    const b = around(list), keep = Math.min(4, b.w, b.h);
    const dx = Math.max(keep - b.x - b.w, 0) || Math.min(page.w - keep - b.x, 0);
    const dy = Math.max(keep - b.y - b.h, 0) || Math.min(page.h - keep - b.y, 0);
    return dx || dy ? list.map((e) => ({ ...e, x: e.x + dx, y: e.y + dy })) : list;
  }
  /** A text that hangs over the edge gets a narrower box, as long as its words still fit. */
  function trim(e: DesignElement): DesignElement {
    if (e.type !== "text" || e.rot || !page || e.align === "center" || (e.fill && !e.hug)) return e;
    const words = store.sheetEl?.querySelector(`[data-piece="${CSS.escape(e.id)}"] .words`);
    if (!words) return e;
    const range = document.createRange();
    range.selectNodeContents(words);
    const least = range.getBoundingClientRect().width / mm + 0.6;
    if (e.align === "left" && e.x + e.w > page.w) return { ...e, w: Math.min(e.w, Math.max(least, page.w - e.x)) };
    if (e.align === "right" && e.x < 0) {
      const w = Math.min(e.w, Math.max(least, e.x + e.w));
      return { ...e, x: e.x + e.w - w, w };
    }
    return e;
  }
  const neat = <T extends DesignElement>(e: T): T => ({ ...e, x: tidy(e.x), y: tidy(e.y), w: tidy(e.w), h: tidy(e.h) });
  const near = () => 6 / mm;

  function finish(changed: Map<string, DesignElement>, base: DesignElement[], reach = true) {
    const list = [...changed.values()];
    const safe = new Map((reach ? inReach(list) : list).map((e) => [e.id, neat(reach ? trim(e) : e)]));
    store.setElements(base.map((e) => safe.get(e.id) ?? e));
  }

  function startMove(e: PointerEvent, onclick: () => void) {
    let base = store.here;
    let mine = store.chosen.filter((x) => !x.locked).map((x) => store.real(x));
    if (!mine.length) return follow(e, () => {}, (moved) => !moved && onclick());
    let from = around(mine);
    let others = base.filter((x) => !mine.some((m) => m.id === x.id)).map((x) => bounds(store.real(x)));
    let changed = new Map<string, DesignElement>();
    let copied = false;
    follow(
      e,
      (ev, dx, dy) => {
        act = "move";
        if (ev.altKey && !copied && !changed.size) {
          copied = true;
          others = [...others, ...mine.map(bounds)];
          mine = store.copies(mine);
          base = [...base, ...mine];
          store.select(mine.map((m) => m.id));
        }
        if (ev.shiftKey) Math.abs(dx) > Math.abs(dy) ? (dy = 0) : (dx = 0);
        const s = ev.ctrlKey ? { dx: 0, dy: 0, guides: [] } : snap({ ...from, x: from.x + dx, y: from.y + dy }, others, page!, near());
        if (ev.shiftKey) dx === 0 ? (s.dx = 0) : (s.dy = 0);
        guides = s.guides;
        changed = new Map(mine.map((m) => [m.id, { ...m, x: m.x + dx + s.dx, y: m.y + dy + s.dy }]));
        store.drag(base.map((x) => changed.get(x.id) ?? x));
      },
      (moved, cancelled) => {
        if (cancelled) store.drag(null);
        else if (moved && changed.size) finish(changed, base);
        else onclick();
      },
    );
  }

  function startResize(e: PointerEvent, handle: Handle) {
    e.preventDefault();
    e.stopPropagation();
    if (e.button !== 0) return;
    const base = store.here;
    const mine = store.chosen.map((x) => store.real(x));
    const single = mine.length === 1 ? mine[0] : null;
    const from: Box & { rot?: number } = single ?? around(mine);
    const others = base.filter((x) => !mine.some((m) => m.id === x.id)).map((x) => bounds(store.real(x)));
    const corner = handle.length === 2;
    let changed = new Map<string, DesignElement>();
    follow(
      e,
      (ev, dx, dy) => {
        act = "resize";
        const keep = corner && (!single || single.type === "text" || single.type === "image" ? !ev.shiftKey || !single || single.type === "text" : ev.shiftKey);
        let next = resize(from, handle, dx, dy, keep, single?.type === "data" ? 20 : 1);
        guides = [];
        if (!from.rot && !ev.ctrlKey && !keep) {
          const s = snap(next, others, page!, near(), { x: handle.includes("e") ? ["end"] : handle.includes("w") ? ["start"] : [], y: handle.includes("s") ? ["end"] : handle.includes("n") ? ["start"] : [] });
          next = resize(from, handle, dx + s.dx, dy + s.dy, false, single?.type === "data" ? 20 : 1);
          guides = s.guides;
        }
        const k = next.w / from.w;
        if (!single) changed = new Map(scaleAll(mine, from, next).map((x) => [x.id, x]));
        else if (single.type === "text") {
          const out = corner ? { ...sized(single, k), x: next.x, y: next.y } : { ...single, x: next.x, w: next.w, y: single.y };
          changed = new Map([[single.id, out]]);
          note = corner && out.type === "text" ? `${Math.round(out.size * 10) / 10}` : "";
        } else if (single.type === "image" && single.crop) changed = new Map([[single.id, { ...single, ...boxOf(next), crop: cropInto(single.crop, single, next) }]]);
        else changed = new Map([[single.id, { ...single, ...boxOf(next) }]]);
        if (!note || single?.type !== "text") note = `${Math.round(next.w)} × ${Math.round(next.h)} mm`;
        store.drag(base.map((x) => changed.get(x.id) ?? x));
      },
      (moved, cancelled) => {
        if (cancelled || !moved) store.drag(null);
        else finish(changed, base);
      },
    );
  }
  const boxOf = (b: Box) => ({ x: b.x, y: b.y, w: b.w, h: b.h });

  function startTurn(e: PointerEvent) {
    e.preventDefault();
    e.stopPropagation();
    if (e.button !== 0 || !one) return;
    const base = store.here, me = store.real(one);
    let next: DesignElement = me;
    follow(
      e,
      (ev) => {
        act = "turn";
        const p = toMm(ev);
        // The handle hangs under the element
        const rot = (turnTo(me, p.x, p.y, ev.ctrlKey) + 180) % 360;
        next = { ...me, rot: rot || undefined };
        note = `${Math.round(rot > 180 ? rot - 360 : rot)}°`;
        store.drag(base.map((x) => (x.id === me.id ? next : x)));
      },
      (moved, cancelled) => {
        if (cancelled || !moved) store.drag(null);
        else finish(new Map([[me.id, next]]), base);
      },
    );
  }

  function startMarquee(e: PointerEvent, onclick: () => void) {
    const a = toMm(e);
    const before = e.shiftKey ? store.selected : [];
    follow(
      e,
      (ev) => {
        act = "marquee";
        const b = toMm(ev);
        const m = { x: Math.min(a.x, b.x), y: Math.min(a.y, b.y), w: Math.abs(a.x - b.x), h: Math.abs(a.y - b.y) };
        marquee = m;
        const inside = store.here
          .filter((x) => !x.locked && x.type !== "data")
          .filter((x) => {
            const r = bounds(store.real(x));
            return r.x < m.x + m.w && r.x + r.w > m.x && r.y < m.y + m.h && r.y + r.h > m.y;
          })
          .flatMap((x) => family(x.id));
        const ids = [...new Set([...before, ...inside])];
        if (ids.join() !== store.selected.join()) store.select(ids);
      },
      (moved) => {
        marquee = null;
        if (!moved) onclick();
      },
    );
  }

  // ---- pressing on the sheets ----
  let menu = $state.raw<{ x: number; y: number } | null>(null);
  const mine = (t: EventTarget | null) => t instanceof Element && !!t.closest("[data-hands]");
  function onpointerdown(e: PointerEvent) {
    menu = null;
    if (mine(e.target) || (e.button !== 0 && e.button !== 2)) return;
    // The scrollbar
    const c = canvas.getBoundingClientRect();
    if (e.clientX - c.left > canvas.clientWidth || e.clientY - c.top > canvas.clientHeight) return;
    endTyping();
    const h = hit(e.clientX, e.clientY);
    if (!h || !work(h.sheet)) {
      if (e.button === 0) store.deselect();
      return;
    }
    canvas.focus({ preventScroll: true });
    // No picture or text of the page itself goes along with the pointer
    if (e.button === 0) e.preventDefault();
    hover = null;
    store.cropping = null;
    const id = h.id && store.here.some((x) => x.id === h.id) ? h.id : null;
    if (e.button === 2) {
      if (id && !store.selected.includes(id)) store.select(family(id));
      if (!id) store.select([]);
      return;
    }
    const isOn = !!id && store.selected.includes(id);
    if (!id || h.locked || (h.block && !isOn)) {
      if (!e.shiftKey && !isOn) store.select([]);
      return startMarquee(e, () => (id ? store.select([id]) : !e.shiftKey && store.select([])));
    }
    const ids = family(id);
    if (e.shiftKey) {
      if (!isOn) store.select([...store.selected, ...ids]);
      return startMove(e, () => isOn && store.select(store.selected.filter((x) => !ids.includes(x))));
    }
    if (!isOn) store.select(ids);
    startMove(e, () => isOn && store.selected.length > ids.length && store.select(ids));
  }

  let looking = 0;
  function onpointermove(e: PointerEvent) {
    if (stop || e.buttons || store.typing || store.cropping) return;
    cancelAnimationFrame(looking);
    looking = requestAnimationFrame(() => {
      const h = mine(e.target) ? null : hit(e.clientX, e.clientY);
      const s = h && store.active && `${store.active.page}:${store.active.index}` === h.sheet.dataset.sheet;
      if (!h?.el || h.locked || (s && store.selected.includes(h.id!))) return (hover = null);
      const r = h.el.getBoundingClientRect(), c = canvas.getBoundingClientRect();
      const line = h.el.dataset.line;
      const y = line === "bottom" ? r.bottom - 2 : r.top, height = line ? 3 : r.height;
      hover = { x: r.left - c.left + canvas.scrollLeft, y: y - c.top + canvas.scrollTop, w: r.width, h: height, name: h.el.dataset.name ?? "" };
    });
  }
  const onpointerleave = () => {
    cancelAnimationFrame(looking);
    hover = null;
  };

  function ondblclick(e: MouseEvent) {
    if (mine(e.target)) return;
    const h = hit(e.clientX, e.clientY);
    const el = h?.id ? store.here.find((x) => x.id === h.id) : undefined;
    if (!el || el.locked) return;
    store.select([el.id]);
    openInside(el);
  }
  function openInside(el: DesignElement) {
    if (el.type === "text") void startTyping(el);
    else if (el.type === "image") startCrop(el);
    else if (el.type === "data") onblock?.();
  }

  $effect(() => {
    const el = store.ask ? store.here.find((x) => x.id === store.ask) : undefined;
    if (!el) return;
    untrack(() => {
      store.ask = null;
      // Drawn first, or there is nothing to measure. Not a frame later: on a slow laptop the first
      // letters would be lost.
      void tick().then(tick).then(() => store.selected.includes(el.id) && openInside(el));
    });
  });

  function oncontextmenu(e: MouseEvent) {
    if (mine(e.target)) return e.preventDefault();
    if (!hit(e.clientX, e.clientY)) return;
    e.preventDefault();
    const c = canvas.getBoundingClientRect();
    menu = { x: Math.min(e.clientX, c.right - 232), y: Math.min(e.clientY, window.innerHeight - 330) };
  }

  // ---- typing ----
  let field = $state<HTMLElement>();
  let typingSize = $state(0);
  /** Words as they were before */
  let was = "";
  async function startTyping(el: TextElement) {
    // As large as it is on the sheet now, also when a long text had to shrink
    const words = store.sheetEl?.querySelector<HTMLElement>(`[data-piece="${CSS.escape(el.id)}"] .words`);
    typingSize = words ? tidy(parseFloat(words.style.fontSize) || el.size) : el.size;
    was = toTyping(el.text, fields);
    store.typing = el.id;
    await tick();
    if (!field) return;
    field.textContent = was;
    field.focus({ preventScroll: true });
    window.getSelection()?.selectAllChildren(field);
    typed++;
  }
  const mystore = () => store;
  /** Takes over what was typed. */
  function endTyping(store: DesignStore = mystore()) {
    const id = store.typing;
    if (!id || !field) return;
    const text = field.innerText.replace(/\r/g, "").replace(/\n$/, "").replace(/\u00a0/g, " ");
    const h = field.offsetHeight / PX_PER_MM;
    store.typing = null;
    if (text === was) return;
    if (!text.trim()) {
      store.setElements(store.here.filter((e) => e.id !== id));
      return store.select([]);
    }
    store.update(
      (e) => {
        if (e.type !== "text") return e;
        const next = fromTyping(text);
        return { ...e, text: next, h, size: typingSize, maxLines: undefined, auto: hasField(e.text) && !hasField(next) ? e.text : e.auto };
      },
      "",
      [id],
    );
  }
  // Props are read before the cleanup, never in it: a cleanup sees the old values, and what is
  // worked out from them there stays (after switching documents the sheets followed the old design).
  $effect(() => {
    const mine = store;
    return () => mine.typing && untrack(() => endTyping(mine));
  });
  // Somewhere else on the screen: the words are kept
  function onfocusout() {
    setTimeout(() => {
      if (store.typing && document.activeElement !== field && !document.activeElement?.closest("[data-keep-typing]") && document.hasFocus()) endTyping();
    });
  }
  function ontypingkey(e: KeyboardEvent) {
    e.stopPropagation();
    if (e.key === "Escape" || (e.key === "Enter" && e.ctrlKey)) {
      e.preventDefault();
      endTyping();
      canvas.focus({ preventScroll: true });
    }
  }

  // ---- a picture inside its frame ----
  let ratio = $state(1);
  function startCrop(el: ImageElement) {
    const img = store.sheetEl?.querySelector<HTMLImageElement>(`[data-piece="${CSS.escape(el.id)}"] img`);
    if (!img?.naturalWidth) return;
    ratio = img.naturalWidth / img.naturalHeight;
    if (!el.crop) {
      const pad = el.pad ?? 0;
      const crop = fitCrop({ w: el.w - pad * 2, h: el.h - pad * 2 }, ratio, el.fit);
      store.preview((e) => (e.type === "image" ? { ...e, crop } : e), [el.id]);
    }
    store.cropping = el.id;
  }
  const setCrop = (crop: Crop, key = "crop") => store.cropping && store.update((e) => (e.type === "image" ? { ...e, crop } : e), key, [store.cropping]);
  function panCrop(e: PointerEvent, handle?: "nw" | "ne" | "se" | "sw") {
    e.preventDefault();
    e.stopPropagation();
    const el = cropping;
    if (!el?.crop || e.button !== 0) return;
    const start = el.crop, base = store.here;
    const a = (-(el.rot ?? 0) * Math.PI) / 180;
    const frame = { w: el.w - (el.pad ?? 0) * 2, h: el.h - (el.pad ?? 0) * 2 };
    let next = start;
    follow(
      e,
      (_, dx, dy) => {
        act = handle ? "crop" : "pan";
        const lx = ((dx * Math.cos(a) - dy * Math.sin(a)) / frame.w) * 100, ly = ((dx * Math.sin(a) + dy * Math.cos(a)) / frame.h) * 100;
        if (!handle) {
          next = keepCrop({ ...start, x: start.x + lx, y: start.y + ly });
          // The edges and the middle of the frame hold on to it a little
          for (const [p, s] of [["x", "w"], ["y", "h"]] as const) for (const to of [0, 100 - next[s], (100 - next[s]) / 2]) if (Math.abs(next[p] - to) < 1.2) next = { ...next, [p]: to };
        } else {
          const grow = (start.w + (handle.includes("e") ? lx : -lx)) / start.w;
          next = zoomCrop(start, Math.max(0.05, grow), { x: handle.includes("e") ? start.x : start.x + start.w, y: handle.includes("s") ? start.y : start.y + start.h });
        }
        store.drag(base.map((x) => (x.id === el.id ? { ...el, crop: next } : x)));
      },
      (moved, cancelled) => {
        if (moved && !cancelled) setCrop(next, "");
        else store.drag(base);
      },
    );
  }
  function onwheel(e: WheelEvent) {
    if (!cropping?.crop || !mine(e.target)) return;
    e.preventDefault();
    e.stopPropagation();
    setCrop(zoomCrop(cropping.crop, e.deltaY < 0 ? 1.08 : 1 / 1.08));
  }

  // ---- keyboard ----
  const inField = (t: EventTarget | null) => t instanceof HTMLElement && (t.isContentEditable || t.matches("input:not([type=range],[type=checkbox],[type=color]), textarea, select"));
  const free = () => !document.querySelector("[role=dialog][aria-modal=true], [role=alertdialog]");
  function onkeydown(e: KeyboardEvent) {
    if (e.defaultPrevented || inField(e.target) || !free()) return;
    const ctrl = e.ctrlKey || e.metaKey, k = e.key.toLowerCase();
    const done = (run: () => void) => {
      e.preventDefault();
      run();
    };
    if (ctrl && k === "z") return done(() => (e.shiftKey ? store.redo() : store.undo()));
    if (ctrl && k === "y") return done(() => store.redo());
    if (e.key === "Escape" && stop) return done(() => stop?.());
    if (!store.active) return;
    if (ctrl && k === "a") return done(() => store.select(store.here.filter((x) => !x.locked && x.type !== "data").map((x) => x.id)));
    if (!store.selected.length) return;
    if (e.key === "Escape") return done(() => (menu ? (menu = null) : store.cropping ? (store.cropping = null) : store.select([])));
    if (ctrl && k === "d") return done(() => cmd.duplicate(store));
    if (ctrl && k === "g") return done(() => cmd.group(store));
    if (ctrl && e.shiftKey && k === "l") return done(() => cmd.toggleLock(store));
    if (ctrl && (k === "]" || k === "[")) return done(() => cmd.order(store, k === "]" ? (e.altKey ? "front" : "forward") : e.altKey ? "back" : "backward"));
    if (e.key === "Delete" || e.key === "Backspace") return done(() => store.removeChosen());
    // From here on only when the cursor is on the sheet, not on a button or a slider
    if (document.activeElement !== canvas && document.activeElement !== document.body) return;
    if (e.key === "Enter" && store.chosen.length === 1 && !store.chosen[0].locked) return done(() => (store.cropping ? (store.cropping = null) : openInside(store.chosen[0])));
    if (e.key === "Tab" && store.here.length > 1) {
      return done(() => {
        const list = store.here.filter((x) => !x.locked).map((x) => store.real(x)).sort((p, q) => p.y - q.y || p.x - q.x);
        const at = list.findIndex((x) => x.id === store.selected[0]);
        const to = list[(at + (e.shiftKey ? -1 : 1) + list.length) % list.length];
        if (to) store.select([to.id]);
      });
    }
    const dir = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key];
    if (!dir) return;
    const step = e.shiftKey ? 5 : ctrl ? 0.2 : 1;
    done(() => {
      if (cropping?.crop) setCrop(keepCrop({ ...cropping.crop, x: cropping.crop.x + dir[0] * step, y: cropping.crop.y + dir[1] * step }));
      else cmd.nudge(store, dir[0] * step, dir[1] * step);
    });
  }
  function oncopy(e: ClipboardEvent, cut = false) {
    if (inField(e.target) || !store.selected.length || !free() || window.getSelection()?.toString()) return;
    const text = cut ? cmd.cut(store) : cmd.copy(store);
    if (!text) return;
    e.clipboardData?.setData("text/plain", text);
    e.preventDefault();
  }
  function onpaste(e: ClipboardEvent) {
    if (inField(e.target) || !store.active || !free()) return;
    const files = [...(e.clipboardData?.files ?? [])].filter((f) => f.type.startsWith("image/"));
    const text = e.clipboardData?.getData("text/plain") ?? "";
    if (files.length) onfiles?.(files, { x: page!.w / 2, y: page!.h / 2 });
    else if (cmd.readClip(text)) cmd.paste(store);
    else if (text.trim()) onpasteText?.(text.trim());
    else return;
    e.preventDefault();
  }

  // ---- files dropped on a sheet ----
  let dropping = $state(false);
  const withFiles = (e: DragEvent) => !!e.dataTransfer?.types.includes("Files");
  function ondragover(e: DragEvent) {
    if (!withFiles(e)) return;
    e.preventDefault();
    dropping = true;
    const h = hit(e.clientX, e.clientY);
    if (h && h.sheet !== store.sheetEl) work(h.sheet);
  }
  function ondrop(e: DragEvent) {
    if (!withFiles(e)) return;
    e.preventDefault();
    dropping = false;
    const h = hit(e.clientX, e.clientY);
    if (h && work(h.sheet)) onfiles?.([...e.dataTransfer!.files].filter((f) => f.type.startsWith("image/")), toMm(e));
  }
  const ondragleave = (e: DragEvent) => {
    if (!canvas.contains(e.relatedTarget as Node)) dropping = false;
  };

  $effect(() => {
    const on = [["pointerdown", onpointerdown], ["pointermove", onpointermove], ["pointerleave", onpointerleave], ["dblclick", ondblclick], ["contextmenu", oncontextmenu], ["dragover", ondragover], ["drop", ondrop], ["dragleave", ondragleave], ["wheel", onwheel]] as [string, (e: any) => void][];
    const here = canvas;
    on.forEach(([name, run]) => here.addEventListener(name, run, { passive: false }));
    return () => on.forEach(([name, run]) => here.removeEventListener(name, run));
  });

  // ---- handles ----
  const HANDLES: { at: Handle; x: number; y: number }[] = [
    { at: "nw", x: 0, y: 0 }, { at: "n", x: 0.5, y: 0 }, { at: "ne", x: 1, y: 0 }, { at: "e", x: 1, y: 0.5 },
    { at: "se", x: 1, y: 1 }, { at: "s", x: 0.5, y: 1 }, { at: "sw", x: 0, y: 1 }, { at: "w", x: 0, y: 0.5 },
  ];
  const CORNERS = [{ at: "nw", x: 0, y: 0 }, { at: "ne", x: 1, y: 0 }, { at: "se", x: 1, y: 1 }, { at: "sw", x: 0, y: 1 }] as const;
  function cursor(at: Handle, rot = 0): string {
    const turn = { n: 0, ne: 45, e: 90, se: 135, s: 180, sw: 225, w: 270, nw: 315 }[at] + rot;
    return ["ns-resize", "nesw-resize", "ew-resize", "nwse-resize"][Math.round((((turn % 180) + 180) % 180) / 45) % 4];
  }
  /** Small ones keep only the handles that do not lie on top of each other. */
  function handlesFor(w: number, h: number): Handle[] {
    const all: Handle[] = one?.type === "text" ? ["nw", "ne", "se", "sw", "e", "w"] : one ? HANDLES.map((x) => x.at) : ["nw", "ne", "se", "sw"];
    if (one?.type === "shape" && (one.shape === "rect" || one.shape === "slant") && Math.min(h, w) < 9) return h < w ? ["e", "w", ...(h > 5 ? (["s"] as const) : [])] : ["n", "s"];
    return all.filter((k) => !((k === "n" || k === "s") && w < 34) && !((k === "e" || k === "w") && h < 26 && one?.type !== "text") && !(one?.type === "text" && h < 22 && (k === "ne" || k === "sw")));
  }
  let frameBox = $derived(one ? { ...boxOf(one), rot: one.rot ?? 0 } : whole ? { ...whole, rot: 0 } : null);

  // Most printers leave the last few millimetres white. A picture or shape that goes over the
  // edge is meant to; words there are cut off.
  const SAFE = 5;
  let nearEdge = $derived.by(() => {
    if (!page || locked || typing || cropping) return false;
    const { w, h } = page;
    return boxes.some((e) => {
      if (e.type === "data") return false;
      const b = bounds(e), out = [b.x, b.y, w - b.x - b.w, h - b.y - b.h];
      if (e.type === "text") return out.some((d) => d < SAFE - 0.1);
      return (act === "move" || act === "resize") && out.every((d) => d > -0.1) && out.some((d) => d > 0.3 && d < SAFE - 0.1);
    });
  });

  // The little bar goes above what is chosen, or under it when there is no room.
  let barAt = $state.raw({ x: 0, y: 0 });
  let viewTop = $state(0);
  $effect(() => {
    const onscroll = () => (viewTop = canvas.scrollTop);
    onscroll();
    const here = canvas;
    here.addEventListener("scroll", onscroll, { passive: true });
    return () => here.removeEventListener("scroll", onscroll);
  });
  const BAR = 208;
  $effect(() => {
    if (!whole || !page) return;
    const top = whole.y * mm, bottom = (whole.y + whole.h) * mm, mid = (whole.x + whole.w / 2) * mm;
    const low = one && !one.locked && one.type !== "data" ? 48 : 14;
    const view = { from: viewTop - origin.y + 8, to: viewTop - origin.y + canvas.clientHeight - 52 };
    let y = top - 56;
    if (y < view.from) y = bottom + low;
    if (y > view.to) y = Math.max(view.from, Math.min(view.to, top + 8));
    const left = canvas.scrollLeft - origin.x + 6, right = canvas.scrollLeft - origin.x + canvas.clientWidth - BAR - 6;
    barAt = { x: Math.round(Math.max(left, Math.min(right, mid - BAR / 2))), y: Math.round(y) };
  });

  const MENU = $derived.by(() => {
    type Row = { icon: IconName; label: string; keys?: string; run: () => void; off?: boolean; danger?: boolean };
    const list = store.chosen, has = list.length > 0, plain = list.some((e) => e.type !== "data");
    const lock = has && list.every((e) => e.locked);
    const rows: (Row | null)[] = [
      { icon: "copy", label: t("Salin"), keys: "Ctrl C", off: !plain, run: () => void navigator.clipboard?.writeText(cmd.copy(store)).catch(() => {}) },
      { icon: "paste", label: t("Tempel"), keys: "Ctrl V", off: !cmd.hasClip(), run: () => cmd.paste(store) },
      { icon: "plus", label: t("Gandakan"), keys: "Ctrl D", off: !plain, run: () => cmd.duplicate(store) },
      null,
      { icon: "toFront", label: t("Paling depan"), off: !has, run: () => cmd.order(store, "front") },
      { icon: "toBack", label: t("Paling belakang"), off: !has, run: () => cmd.order(store, "back") },
      ...(list.length > 1 ? [{ icon: "group" as const, label: cmd.isGroup(store) ? t("Lepas grup") : t("Jadikan grup"), keys: "Ctrl G", run: () => cmd.group(store) }] : []),
      ...(one?.type === "image" && !one.locked ? [{ icon: "background" as const, label: t("Jadikan latar"), run: () => cmd.asBackground(store, one!.id) }] : []),
      { icon: lock ? "unlock" : "lock", label: lock ? t("Buka kunci") : t("Kunci"), off: !has, run: () => cmd.toggleLock(store) },
      null,
      { icon: "trash", label: t("Hapus", { ctx: "buang" }), keys: "Del", off: !list.some((e) => !e.locked && e.type !== "data"), danger: true, run: () => store.removeChosen() },
    ];
    return rows;
  });
</script>

<svelte:window {onkeydown} oncopy={(e) => oncopy(e)} oncut={(e) => oncopy(e, true)} {onpaste} />

{#if hover && !act}
  <div class="no-print hover" style="left: {hover.x}px; top: {hover.y}px; width: {hover.w}px; height: {hover.h}px;"></div>
{/if}

{#if page && store.active}
  <div class="no-print hands" data-hands-layer style="left: {origin.x}px; top: {origin.y}px; width: {page.w * mm}px; height: {page.h * mm}px;">
    <div class="edge" class:drop={dropping}></div>
    {#if nearEdge}
      <div class="safe" class:calm={isCalm()} style="inset: {SAFE * mm}px;"><span style="{(whole?.y ?? 0) > page.h / 2 ? 'top: 6px' : 'bottom: 6px'};">{t("Di luar garis bisa terpotong printer")}</span></div>
    {/if}

    {#if cropping?.crop}
      {@const c = cropping.crop}
      {@const pad = cropping.pad ?? 0}
      {@const fw = (cropping.w - pad * 2) * mm}
      {@const fh = (cropping.h - pad * 2) * mm}
      <div class="abs" data-hands style="left: {cropping.x * mm}px; top: {cropping.y * mm}px; width: {cropping.w * mm}px; height: {cropping.h * mm}px; transform: rotate({cropping.rot ?? 0}deg);">
        <div class="abs" style="left: {pad * mm}px; top: {pad * mm}px; width: {fw}px; height: {fh}px;">
          <div class="abs photo" role="presentation" onpointerdown={(e) => panCrop(e)} style="left: {(c.x / 100) * fw}px; top: {(c.y / 100) * fh}px; width: {(c.w / 100) * fw}px; height: {(c.h / 100) * fh}px;">
            <img src={imageUrl(cropping.src, fields, store.pictures)} alt="" draggable="false" style={cropping.flip ? "transform: scaleX(-1);" : ""} />
            {#each CORNERS as k (k.at)}
              <span class="handle round" role="presentation" onpointerdown={(e) => panCrop(e, k.at)} style="left: {k.x * 100}%; top: {k.y * 100}%; cursor: {cursor(k.at, cropping.rot)};"></span>
            {/each}
          </div>
          <div class="abs window"></div>
        </div>
      </div>
    {:else if typing}
      {@const e = typing}
      <div class="abs typing-layer" data-hands style="zoom: {scale}; width: {page.w}mm; height: {page.h}mm;">
        <div style="position: absolute; left: {e.x}mm; top: {e.y}mm; width: {e.w}mm;{e.rot ? ` transform: rotate(${e.rot}deg);` : ''}">
          <div style="{textStyle(e)} font-size: {typingSize}pt; box-sizing: border-box; text-shadow: {e.shadow ?? 'none'};">
            <!-- svelte-ignore a11y_no_static_element_interactions -->
            <div bind:this={field} class="typing" class:hug={e.fill && e.hug} contenteditable="plaintext-only" spellcheck="false" role="textbox" tabindex="0" aria-label={t("Isi teks")} onkeydown={ontypingkey} oninput={() => typed++} onfocusout={onfocusout} style="{e.fill && e.hug ? hugStyle(e) : ''} outline: {2 / scale}px solid #8b5cf6; outline-offset: {3 / scale}px;"></div>
          </div>
        </div>
      </div>
    {:else}
      {#if boxes.length > 1}
        {#each boxes as b (b.id)}
          <div class="abs thin" style="left: {b.x * mm}px; top: {b.y * mm}px; width: {b.w * mm}px; height: {b.h * mm}px; transform: rotate({b.rot ?? 0}deg);"></div>
        {/each}
      {/if}
      {#if frameBox}
        {@const f = frameBox}
        {@const w = f.w * mm}
        {@const h = f.h * mm}
        <div class="abs frame" class:locked class:group={boxes.length > 1} style="left: {f.x * mm}px; top: {f.y * mm}px; width: {w}px; height: {h}px; transform: rotate({f.rot}deg);">
          {#if !locked && (act === "" || act === "resize")}
            {@const show = handlesFor(w, h)}
            {#each HANDLES.filter((k) => show.includes(k.at)) as k (k.at)}
              <span class="handle {k.at.length === 2 ? 'round' : k.at === 'n' || k.at === 's' ? 'flat' : 'tall'}" data-hands data-handle={k.at} role="presentation" onpointerdown={(e) => startResize(e, k.at)} style="left: {k.x * 100}%; top: {k.y * 100}%; cursor: {cursor(k.at, f.rot)};"></span>
            {/each}
          {/if}
          {#if one && !locked && one.type !== "data" && (act === "" || act === "turn")}
            <button type="button" class="turn" data-hands data-still tabindex="-1" aria-label={t("Putar")} title={t("Putar")} onpointerdown={startTurn}><Icon name="turn" size={14} /></button>
          {/if}
        </div>
      {/if}
      {#if whole && act === ""}
        <div data-hands class="mini" class:calm={isCalm()} style="left: {barAt.x}px; top: {barAt.y}px;" role="toolbar" aria-label={t("Benda yang dipilih")}>
          {#if locked}
            <button type="button" onclick={() => cmd.toggleLock(store)} class="wide"><Icon name="unlock" />{t("Buka kunci")}</button>
          {:else}
            {#if boxes.length > 1}
              <button type="button" onclick={() => cmd.group(store)} class="wide"><Icon name="group" />{cmd.isGroup(store) ? t("Lepas", { ctx: "objek" }) : t("Grup", { ctx: "benda" })}</button>
            {:else if one?.type === "data"}
              <button type="button" onclick={() => onblock?.()} class="wide"><Icon name="table" />{t("Atur isi")}</button>
            {/if}
            {#if boxes.some((e) => e.type !== "data")}
              <button type="button" onclick={() => cmd.duplicate(store)} aria-label={t("Gandakan")} title={t("Gandakan (Ctrl D)")}><Icon name="copy" /></button>
            {/if}
            <button type="button" onclick={() => cmd.toggleLock(store)} aria-label={t("Kunci")} title={t("Kunci")}><Icon name="lock" /></button>
            {#if boxes.some((e) => e.type !== "data")}
              <button type="button" onclick={() => store.removeChosen()} aria-label={t("Hapus", { ctx: "buang" })} title={t("Hapus (Del)")} class="danger"><Icon name="trash" /></button>
            {/if}
          {/if}
        </div>
      {/if}
    {/if}

    {#each guides as g}
      {#if g.axis === "x"}
        <div class="guide" style="left: {g.at * mm - 0.75}px; top: {g.from * mm}px; width: 1.5px; height: {(g.to - g.from) * mm}px;"></div>
      {:else}
        <div class="guide" style="top: {g.at * mm - 0.75}px; left: {g.from * mm}px; height: 1.5px; width: {(g.to - g.from) * mm}px;"></div>
      {/if}
    {/each}
    {#if marquee}<div class="abs marquee" style="left: {marquee.x * mm}px; top: {marquee.y * mm}px; width: {marquee.w * mm}px; height: {marquee.h * mm}px;"></div>{/if}
    {#if note && whole}<div class="note" style="left: {(whole.x + whole.w / 2) * mm}px; top: {(whole.y + whole.h) * mm + 14}px;">{note}</div>{/if}
  </div>
{/if}

{#if menu}
  <button type="button" class="no-print fixed inset-0 z-40 cursor-default" data-hands data-still tabindex="-1" aria-label={t("Tutup menu")} onclick={() => (menu = null)} oncontextmenu={(e) => (e.preventDefault(), (menu = null))}></button>
  <div data-hands role="menu" tabindex="-1" in:pop class="no-print fixed z-50 w-56 p-1.5 rounded-2xl bg-[#1b1e25] border border-white/[0.14] shadow-2xl" style="left: {menu.x}px; top: {menu.y}px; transform-origin: top left;">
    {#each MENU as row}
      {#if !row}
        <div class="my-1 mx-2 border-t border-white/[0.1]"></div>
      {:else}
        <button type="button" role="menuitem" disabled={row.off} onclick={() => ((menu = null), row.run(), canvas.focus({ preventScroll: true }))} class="w-full h-9 px-2.5 rounded-lg flex items-center gap-2.5 text-sm font-semibold text-left cursor-pointer transition-colors hover:bg-white/[0.08] disabled:opacity-35 disabled:cursor-default disabled:hover:bg-transparent {row.danger ? 'text-rose-300' : 'text-zinc-100'}">
          <Icon name={row.icon} /><span class="flex-1">{row.label}</span>{#if row.keys}<span class="text-xs text-zinc-400">{row.keys}</span>{/if}
        </button>
      {/if}
    {/each}
  </div>
{/if}

<style>
  .hands {
    position: absolute;
    z-index: 15;
    pointer-events: none;
    --pick: #8b5cf6;
  }
  .hover {
    position: absolute;
    z-index: 14;
    pointer-events: none;
    box-shadow: 0 0 0 1.5px #8b5cf6;
    border-radius: 1px;
  }
  .edge {
    position: absolute;
    inset: 0;
    box-shadow: 0 0 0 2px rgb(139 92 246 / 0.75);
    border-radius: 2px;
  }
  .edge.drop {
    box-shadow: 0 0 0 4px #8b5cf6;
    background: rgb(139 92 246 / 0.14);
  }
  .safe {
    position: absolute;
    border: 1.5px dashed #f59e0b;
    border-radius: 2px;
    animation: safe-in 160ms ease-out;
  }
  .safe.calm {
    animation: none;
  }
  .safe span {
    position: absolute;
    left: 6px;
    padding: 3px 9px;
    border-radius: 8px;
    background: #f59e0b;
    color: #1c1917;
    font-size: 12.5px;
    font-weight: 700;
    white-space: nowrap;
  }
  @keyframes safe-in {
    from {
      opacity: 0;
    }
  }
  .abs {
    position: absolute;
  }
  .frame {
    box-shadow:
      0 0 0 2px var(--pick),
      0 0 0 3px rgb(255 255 255 / 0.35);
    border-radius: 1px;
  }
  .frame.locked {
    box-shadow: 0 0 0 2px #71717a;
  }
  .thin {
    box-shadow: 0 0 0 1px var(--pick);
  }
  .frame.group {
    box-shadow: none;
    outline: 2px dashed var(--pick);
  }
  .handle {
    position: absolute;
    translate: -50% -50%;
    background: #fff;
    border: 1.5px solid #6d28d9;
    box-shadow: 0 1px 4px rgb(0 0 0 / 0.35);
    pointer-events: auto;
    touch-action: none;
    transition: scale 120ms;
  }
  .handle:hover {
    scale: 1.3;
    background: #ddd6fe;
  }
  /* A larger place to grab than one sees */
  .handle::after {
    content: "";
    position: absolute;
    inset: -7px;
  }
  .round {
    width: 13px;
    height: 13px;
    border-radius: 50%;
  }
  .flat {
    width: 20px;
    height: 7px;
    border-radius: 4px;
  }
  .tall {
    width: 7px;
    height: 20px;
    border-radius: 4px;
  }
  .turn {
    position: absolute;
    left: 50%;
    top: calc(100% + 14px);
    translate: -50% 0;
    width: 26px;
    height: 26px;
    border-radius: 50%;
    background: #fff;
    color: #111;
    display: flex;
    align-items: center;
    justify-content: center;
    box-shadow: 0 1px 6px rgb(0 0 0 / 0.45);
    pointer-events: auto;
    cursor: grab;
    touch-action: none;
  }
  .turn:hover {
    background: #ddd6fe;
  }
  .mini {
    position: absolute;
    min-width: 208px;
    height: 44px;
    padding: 4px;
    display: flex;
    justify-content: center;
    gap: 2px;
    pointer-events: none;
    z-index: 3;
  }
  .mini > button {
    pointer-events: auto;
    height: 36px;
    min-width: 36px;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    background: #1b1e25;
    color: #f4f4f5;
    font-size: 13px;
    font-weight: 700;
    cursor: pointer;
    box-shadow: 0 6px 18px rgb(0 0 0 / 0.4);
    transition: background-color 120ms;
  }
  .mini > button.wide {
    padding: 0 12px;
  }
  .mini > button:first-child {
    border-radius: 12px 0 0 12px;
  }
  .mini > button:last-child {
    border-radius: 0 12px 12px 0;
  }
  .mini > button:only-child {
    border-radius: 12px;
  }
  .mini > button:hover {
    background: #343946;
  }
  .mini > button.danger {
    color: #fda4af;
  }
  .guide {
    position: absolute;
    background: #ec4899;
  }
  .marquee {
    background: rgb(139 92 246 / 0.15);
    box-shadow: 0 0 0 1px var(--pick);
  }
  .note {
    position: absolute;
    translate: -50% 0;
    padding: 3px 8px;
    border-radius: 7px;
    background: #111827;
    color: #fff;
    font: 700 12px "Inter", sans-serif;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }
  .typing-layer {
    pointer-events: none;
  }
  .typing {
    pointer-events: auto;
    white-space: pre-wrap;
    overflow-wrap: break-word;
    min-height: 1em;
    cursor: text;
    user-select: text;
  }
  .typing.hug {
    display: inline-block;
    max-width: 100%;
    box-sizing: border-box;
  }
  .photo {
    pointer-events: auto;
    cursor: move;
    touch-action: none;
  }
  .photo img {
    width: 100%;
    height: 100%;
    max-width: none;
    object-fit: cover;
    opacity: 0.4;
  }
  .window {
    inset: 0;
    pointer-events: none;
    box-shadow: 0 0 0 2px #fff, 0 0 0 4px var(--pick);
  }
</style>
