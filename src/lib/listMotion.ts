import { deal, isCalm } from "./motion";

/** Why the rows of a list changed: another view (filter, sort, page), typing in the search, or the data itself. */
export type RowChange = "view" | "search" | "data";

export interface RowPlan {
  /** Arrive one after the other. */
  deal: number[];
  /** Appear quickly where they are. */
  fade: number[];
  /** Are shown once more while they leave. */
  leave: number[];
  /** The other rows travel to their new place. */
  slide: boolean;
}

/** What moves when the rows of a list go from `before` to `after` (ids, top to bottom). */
export function rowPlan(before: number[], after: number[], change: RowChange): RowPlan {
  const had = new Set(before);
  const has = new Set(after);
  const added = after.filter((id) => !had.has(id));
  const gone = before.filter((id) => !has.has(id));
  if (change === "view") return { deal: after, fade: [], leave: [], slide: false };
  if (change === "search") return { deal: [], fade: added, leave: [], slide: false };
  if (added.length > 3) return { deal: added, fade: [], leave: [], slide: false };
  return { deal: [], fade: added, leave: gone.length <= 3 ? gone : [], slide: gone.length <= 3 };
}

const SPRING = "cubic-bezier(0.25, 1.3, 0.4, 1)";

type Known = Map<number, { el: HTMLTableRowElement; top: number; height: number }>;
type Frame = { left: number; top: number; bottom: number; width: number; columns: number[]; className: string };

/**
 * Rows of a table that come, go and travel. Put it on a box that stays when the table goes (empty
 * list), with the scroller marked `data-scroll` and every row `data-row={id}`. `view` is anything
 * that names what is shown (filter, sort, page), `search` the text typed: typing never moves rows.
 */
export function listRows(node: HTMLElement, params: { view: string; search: string }) {
  let shown = params;
  let change: RowChange = "data";
  let known: Known = new Map();
  let frame: Frame | null = null;
  let scrollTop = 0;
  let body: Element | null = null;

  const scroller = () => node.querySelector<HTMLElement>("[data-scroll]");

  /** Where the rows are now. */
  function look() {
    known = new Map();
    const box = scroller();
    const table = box?.querySelector("table");
    if (!box || !table) return;
    for (const el of box.querySelectorAll<HTMLTableRowElement>("tr[data-row]")) known.set(Number(el.dataset.row), { el, top: el.offsetTop, height: el.offsetHeight });
    const r = box.getBoundingClientRect();
    frame = { left: r.left, top: r.top, bottom: r.bottom, width: table.offsetWidth, columns: [...table.querySelectorAll("th")].map((th) => th.offsetWidth), className: table.className };
    scrollTop = box.scrollTop;
  }

  // A row that wraps to two lines, or another window size.
  const resized = new ResizeObserver(look);

  /** The dead row is shown once more, in a table of its own with the same columns. */
  function leave(row: { el: HTMLTableRowElement; top: number; height: number }, at: Frame, scrolled: number) {
    const top = at.top + row.top - scrolled;
    if (top + row.height > at.bottom || top < at.top) return;
    const table = document.createElement("table");
    table.className = at.className;
    table.inert = true;
    table.setAttribute("aria-hidden", "true");
    table.style.cssText = `position: fixed; left: ${at.left}px; top: ${top}px; width: ${at.width}px; height: ${row.height}px; z-index: 5; pointer-events: none; background: #181a20`;
    const columns = document.createElement("colgroup");
    for (const width of at.columns) columns.append(Object.assign(document.createElement("col"), { style: `width: ${width}px` }));
    row.el.removeAttribute("data-row");
    const tbody = document.createElement("tbody");
    tbody.append(row.el);
    table.append(columns, tbody);
    document.body.append(table);
    table.animate({ backgroundColor: ["rgb(136 19 55 / 0.55)", "rgb(136 19 55 / 0.2)"], opacity: [1, 0], translate: ["0px 0px", "-56px 0px"] }, { duration: 190, easing: "ease-in", fill: "forwards" });
    // Not when the animation ends: a hidden window does not report that.
    setTimeout(() => table.remove(), 190);
  }

  function run() {
    const why = change;
    change = "data";
    const before = known;
    const oldFrame = frame;
    const oldScroll = scrollTop;
    const box = scroller();
    if (box && why !== "data") box.scrollTop = 0;
    look();
    const tbody = box?.querySelector("tbody") ?? null;
    if (tbody !== body) {
      resized.disconnect();
      if (tbody) resized.observe(tbody);
      body = tbody;
    }
    if (isCalm()) return;
    const plan = rowPlan([...before.keys()], [...known.keys()], why);
    if (oldFrame) for (const id of plan.leave) if (!before.get(id)!.el.isConnected) leave(before.get(id)!, oldFrame, oldScroll);
    if (!box) return;
    const visible = (id: number) => {
      const row = known.get(id)!;
      return row.top + row.height > scrollTop && row.top < scrollTop + box.clientHeight;
    };
    deal(plan.deal.filter(visible).map((id) => known.get(id)!.el), { y: 24, within: box });
    for (const id of plan.fade.filter(visible)) known.get(id)!.el.animate({ opacity: [0, 1] }, { duration: 140 });
    if (!plan.slide) return;
    for (const [id, now] of known) {
      const old = before.get(id);
      if (!old || !visible(id)) continue;
      const d = Math.max(-240, Math.min(240, old.top - oldScroll - (now.top - scrollTop)));
      if (Math.abs(d) > 1) now.el.animate({ translate: [`0px ${d}px`, "0px 0px"] }, { duration: 300, easing: SPRING });
    }
  }

  // Runs after Svelte has changed everything and before the browser paints, so nothing flashes.
  const changed = new MutationObserver(() => {
    const rows = [...node.querySelectorAll<HTMLElement>("[data-scroll] tr[data-row]")];
    const ids = [...known.keys()];
    if (change === "data" && rows.length === ids.length && rows.every((el, i) => Number(el.dataset.row) === ids[i])) return;
    run();
  });
  look();
  changed.observe(node, { childList: true, subtree: true });
  const onScroll = (e: Event) => {
    if (e.target instanceof Element && e.target.matches("[data-scroll]")) scrollTop = e.target.scrollTop;
  };
  node.addEventListener("scroll", onScroll, { capture: true, passive: true });

  return {
    update(next: { view: string; search: string }) {
      const why = next.view !== shown.view ? "view" : next.search !== shown.search ? "search" : null;
      shown = next;
      if (!why) return;
      change = why;
      // Another filter with the same rows changes nothing in the page, so nobody else calls run().
      queueMicrotask(() =>
        queueMicrotask(() => {
          if (change !== "data") run();
        }),
      );
    },
    destroy() {
      changed.disconnect();
      resized.disconnect();
      node.removeEventListener("scroll", onScroll, true);
    },
  };
}

/** Brings a row into view and lights it up: this is the one that was just saved. */
export function showRow(node: HTMLElement, id: number) {
  const box = node.querySelector<HTMLElement>("[data-scroll]");
  const row = box?.querySelector<HTMLTableRowElement>(`tr[data-row="${id}"]`);
  if (!box || !row) return;
  const head = box.querySelector("thead")?.offsetHeight ?? 0;
  if (row.offsetTop - head < box.scrollTop || row.offsetTop + row.offsetHeight > box.scrollTop + box.clientHeight) {
    box.scrollTop = row.offsetTop - (box.clientHeight - row.offsetHeight) / 2;
  }
  row.animate({ backgroundColor: ["rgb(16 185 129 / 0.38)", "rgb(16 185 129 / 0.38)", "rgb(16 185 129 / 0)"], offset: [0, 0.35, 1] }, { duration: 1500, easing: "ease-out" });
  if (!isCalm()) row.animate({ translate: ["-18px 0px", "0px 0px"] }, { duration: 320, easing: SPRING });
}
