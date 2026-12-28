/**
 * The design that is open: what is on it, what is chosen, undo and redo, and saving by itself.
 * A design is never changed in place, so a step back is just the object from before.
 */
import { invoke } from "$lib/api_client";
import { reason } from "$lib/eventData.svelte";
import { resolveMediaLogos } from "$lib/media_helper";
import { SHAPES } from "./shapes";
import { takeOver } from "./takeover";
import { PX_PER_MM, newId, plainDesign, type DesignDoc, type DesignElement, type DesignPage, type PageKind, type PrintDesign } from "./types";

export interface ActiveSheet { page: string; index: number }
const STEPS = 120;

/** Every sheet of a list has to change along with the first one: the rows move. */
const TOGETHER: PageKind[] = ["klasemen-kontingen", "klasemen-perguruan", "juara", "roster"];

const isNumber = (n: unknown): n is number => typeof n === "number" && Number.isFinite(n);
/** An element that can be drawn: a file from elsewhere may hold anything. */
function sound(e: DesignElement): boolean {
  if (!e || typeof e !== "object" || typeof e.id !== "string" || ![e.x, e.y, e.w, e.h].every(isNumber)) return false;
  // These go into the style of the sheet
  const looks = { ...e, text: "", auto: "", src: "", name: "", ...(e.type === "data" ? e.style : {}) } as Record<string, unknown>;
  if (Object.values(looks).some((v) => typeof v === "string" && /[;{}<]|url\(/i.test(v))) return false;
  if (e.type === "text") return typeof e.text === "string" && typeof e.font === "string" && typeof e.color === "string" && isNumber(e.size) && e.size > 0 && isNumber(e.line);
  if (e.type === "image") return typeof e.src === "string" && (!e.crop || [e.crop.x, e.crop.y, e.crop.w, e.crop.h].every(isNumber));
  if (e.type === "shape") return SHAPES.some((s) => s.kind === e.shape);
  return e.type === "data";
}

/** What a file says, made safe: pages that always exist are there once, numbers are numbers. */
export function readDesign(raw: unknown, doc: DesignDoc): PrintDesign | null {
  const found = raw as PrintDesign | null;
  if (!found || found.version !== 1 || !Array.isArray(found.pages)) return null;
  const plain = plainDesign(doc);
  const seen = new Set<string>();
  const pages: DesignPage[] = [];
  for (const p of found.pages) {
    const known = plain.pages.find((q) => q.kind === p?.kind);
    if (!p || (!known && p.kind !== "custom") || !isNumber(p.w) || !isNumber(p.h)) continue;
    const id = known ? known.id : String(p.id);
    if (seen.has(id)) continue;
    seen.add(id);
    const ids = new Set<string>();
    const elements = Array.isArray(p.elements)
      ? p.elements.filter((e) => sound(e) && !ids.has(e.id) && ids.add(e.id))
      : null;
    pages.push({ ...p, id, elements: elements ?? (p.kind === "custom" ? [] : null) });
  }
  plain.pages.forEach((p, i) => {
    if (seen.has(p.id)) return;
    const before = plain.pages.slice(0, i).findLast((q) => seen.has(q.id));
    pages.splice(before ? pages.findIndex((q) => q.id === before.id) + 1 : 0, 0, p);
    seen.add(p.id);
  });
  return { version: 1, pages };
}

export class DesignStore {
  readonly eventId: number;
  readonly doc: DesignDoc;
  design = $state.raw<PrintDesign>({ version: 1, pages: [] });
  loading = $state<"loading" | "ready" | "failed">("loading");
  /** "conflict" = saved on another laptop in the meantime. */
  saving = $state<"idle" | "waiting" | "saving" | "saved" | "failed" | "conflict">("idle");
  error = $state("");
  /** The file could not be read; the document is as it comes. */
  broken = $state(false);
  pictures = $state.raw<Record<string, string>>({});

  active = $state.raw<ActiveSheet | null>(null);
  selected = $state.raw<string[]>([]);
  /** The text that is being typed in */
  typing = $state<string | null>(null);
  /** The picture that is moved inside its frame */
  cropping = $state<string | null>(null);
  /** Elements of a sheet that drew itself until somebody touched it. */
  #taken = $state.raw<{ page: string; index: number; elements: DesignElement[] } | null>(null);
  /** While something is dragged: only the sheet under the hand. */
  #draft = $state.raw<{ page: string; index: number; elements: DesignElement[] } | null>(null);

  #undo = $state.raw<PrintDesign[]>([]);
  #redo = $state.raw<PrintDesign[]>([]);
  #lastKey = "";
  #lastAt = 0;
  #rev = 0;
  #dirty = false;
  #timer: ReturnType<typeof setTimeout> | undefined;
  #line: Promise<boolean> = Promise.resolve(true);
  /** Covers that were switched off before there was an editor. */
  #hidden: PageKind[];

  constructor(eventId: number, doc: DesignDoc, hidden: PageKind[] = []) {
    this.eventId = eventId;
    this.doc = doc;
    this.#hidden = hidden;
    this.design = this.plain();
  }

  plain(): PrintDesign {
    const p = plainDesign(this.doc);
    return { ...p, pages: p.pages.map((q) => (this.#hidden.includes(q.kind) ? { ...q, hidden: true } : q)) };
  }
  forgetHidden() {
    this.#hidden = [];
  }

  async load(): Promise<void> {
    this.loading = "loading";
    try {
      const got = await invoke<{ rev: number; design: unknown; broken: boolean }>("get_print_design", { eventId: this.eventId, doc: this.doc });
      const design = got.design ? readDesign(got.design, this.doc) : null;
      this.#rev = got.rev;
      this.broken = got.broken || (!!got.design && !design);
      this.design = design ?? this.plain();
      this.#undo = [];
      this.#redo = [];
      this.#dirty = false;
      this.saving = "idle";
      this.error = "";
      this.deselect();
      this.loading = "ready";
      void this.fetchPictures();
    } catch (err) {
      this.error = reason(err);
      this.loading = "failed";
    }
  }

  /** Addresses of the stored pictures on the sheets. */
  async fetchPictures(extra: PrintDesign[] = []) {
    const paths = new Set<string>();
    for (const d of [this.design, ...extra]) for (const p of d.pages) for (const e of p.elements ?? []) if (e.type === "image" && !/^(field:|img:|data:|https?:|\/img\/)/.test(e.src)) paths.add(e.src);
    const missing = [...paths].filter((p) => !this.pictures[p]);
    if (missing.length) {
      const got = await resolveMediaLogos(missing);
      this.pictures = { ...this.pictures, ...Object.fromEntries(missing.filter((p) => got[p]).map((p) => [p, got[p]])) };
    }
  }

  // ---- what is on a sheet ----
  page(id: string | undefined): DesignPage | undefined {
    return this.design.pages.find((p) => p.id === id);
  }
  elements(page: DesignPage, index: number): DesignElement[] | null {
    const d = this.#draft;
    if (d && d.page === page.id && d.index === index) return d.elements;
    return this.settled(page, index);
  }
  /** Without what is being dragged right now. */
  settled(page: DesignPage, index = 0): DesignElement[] | null {
    if (page.elements) return page.elements;
    const t = this.#taken;
    return t && t.page === page.id && (t.index === index || TOGETHER.includes(page.kind)) ? t.elements : null;
  }
  get activePage(): DesignPage | undefined {
    return this.page(this.active?.page);
  }
  /** Elements of the sheet that is worked on */
  get here(): DesignElement[] {
    const p = this.activePage;
    return (p && this.active && this.elements(p, this.active.index)) || [];
  }
  get chosen(): DesignElement[] {
    const ids = new Set(this.selected);
    return this.here.filter((e) => ids.has(e.id));
  }

  /** The sheet that is worked on, as it is drawn now */
  get sheetEl(): HTMLElement | null {
    return this.active ? document.querySelector<HTMLElement>(`[data-sheet="${this.active.page}:${this.active.index}"]`) : null;
  }
  /** An element with the height it really has: a text is as high as its lines. */
  real<T extends DesignElement>(e: T): T {
    if (e.type !== "text") return e;
    const el = this.sheetEl?.querySelector<HTMLElement>(`[data-piece="${CSS.escape(e.id)}"]`);
    return el && el.offsetHeight ? { ...e, h: el.offsetHeight / PX_PER_MM } : e;
  }

  // ---- choosing ----
  activate(page: string, index: number) {
    if (this.active?.page === page && this.active.index === index) return;
    if (this.#taken && this.#taken.page !== page) this.#taken = null;
    else if (this.#taken) this.#taken = { ...this.#taken, index };
    this.#draft = null;
    this.selected = [];
    this.typing = null;
    this.cropping = null;
    this.active = { page, index };
  }
  /** Makes a sheet the one that is worked on; one that drew itself becomes loose parts. */
  open(sheet: HTMLElement): boolean {
    const [id, index] = (sheet.dataset.sheet ?? "").split(":");
    const p = this.page(id);
    if (!p || this.loading !== "ready") return false;
    this.activate(id, Number(index));
    if (!this.settled(p, Number(index))) this.take(takeOver(sheet, p));
    return true;
  }
  /** The sheet that is worked on, or else the one that is most in view. */
  openInView(): boolean {
    const view = document.querySelector('[aria-label="Lembar cetak"]')?.getBoundingClientRect() ?? { top: 0, bottom: window.innerHeight };
    const seenOf = (el: HTMLElement) => {
      const r = el.getBoundingClientRect();
      return Math.min(r.bottom, view.bottom) - Math.max(r.top, view.top);
    };
    let best: HTMLElement | null = null, most = 0;
    for (const el of document.querySelectorAll<HTMLElement>(".booklet-workspace-container [data-sheet]")) {
      const seen = seenOf(el);
      if (seen > most) [best, most] = [el, seen];
    }
    const now = this.sheetEl;
    if (now && seenOf(now) > most * 0.6 && this.settled(this.activePage!, this.active!.index)) return true;
    return !!best && this.open(best);
  }
  /** Id of what should be opened: a text to type in, a picture to move in its frame. */
  ask = $state<string | null>(null);

  take(elements: DesignElement[]) {
    if (this.active && !this.activePage?.elements) this.#taken = { ...this.active, elements };
  }
  select(ids: string[]) {
    this.selected = ids;
    if (this.typing && !ids.includes(this.typing)) this.typing = null;
    if (this.cropping && !ids.includes(this.cropping)) this.cropping = null;
  }
  deselect() {
    this.selected = [];
    this.typing = null;
    this.cropping = null;
    this.#draft = null;
    this.#taken = null;
  }
  /** The event data changed: a sheet that draws itself is read again when it is touched. */
  dropTaken() {
    if (this.#taken && !this.#draft && !this.activePage?.elements) this.deselect();
  }

  // ---- changing ----
  drag(elements: DesignElement[] | null) {
    this.#draft = elements && this.active ? { ...this.active, elements } : null;
  }
  /** `key`: steps with the same key shortly after each other are one step back. */
  apply(change: (d: PrintDesign) => PrintDesign, key = "") {
    const next = change(this.design);
    this.#draft = null;
    if (next === this.design) return;
    const now = Date.now();
    if (!(key && key === this.#lastKey && now - this.#lastAt < 1200)) this.#undo = [...this.#undo.slice(-STEPS + 1), this.design];
    this.#lastKey = key;
    this.#lastAt = now;
    this.#redo = [];
    this.design = next;
    this.#changed();
  }
  setPage(id: string, patch: Partial<DesignPage>, key = "") {
    this.apply((d) => ({ ...d, pages: d.pages.map((p) => (p.id === id ? { ...p, ...patch } : p)) }), key);
  }
  setElements(elements: DesignElement[], key = "") {
    if (this.active) this.setPage(this.active.page, { elements }, key);
  }
  /** Changes the chosen elements, or those with these ids. */
  update(change: (e: DesignElement) => DesignElement, key = "", ids: string[] = this.selected) {
    const set = new Set(ids);
    if (set.size) this.setElements(this.here.map((e) => (set.has(e.id) ? change(e) : e)), key && `${key}:${ids.join()}`);
  }
  /** Same, but only to look at: nothing is saved until `update`. */
  preview(change: (e: DesignElement) => DesignElement, ids: string[] = this.selected) {
    const set = new Set(ids);
    const from = this.#draft ? (this.activePage?.elements ?? this.#taken?.elements ?? []) : this.here;
    this.drag(from.map((e) => (set.has(e.id) ? change(e) : e)));
  }
  add(elements: DesignElement[]) {
    this.setElements([...this.here, ...elements]);
    this.select(elements.map((e) => e.id));
  }
  removeChosen() {
    const gone = new Set(this.chosen.filter((e) => !e.locked && e.type !== "data").map((e) => e.id));
    if (!gone.size) return;
    this.setElements(this.here.filter((e) => !gone.has(e.id)));
    this.select([]);
  }
  /** Copies with names of their own; groups stay together. */
  copies(list: DesignElement[], by = 0): DesignElement[] {
    const groups = new Map<string, string>();
    return list
      .filter((e) => e.type !== "data")
      .map((e) => {
        if (e.group && !groups.has(e.group)) groups.set(e.group, newId("g"));
        return { ...e, id: newId(e.type), x: e.x + by, y: e.y + by, locked: undefined, group: e.group ? groups.get(e.group) : undefined };
      });
  }

  // ---- back and forth ----
  get canUndo() {
    return this.#undo.length > 0;
  }
  get canRedo() {
    return this.#redo.length > 0;
  }
  undo() {
    this.#step(true);
  }
  redo() {
    this.#step(false);
  }
  #step(back: boolean) {
    const from = back ? this.#undo : this.#redo;
    const to = from[from.length - 1];
    if (!to) return;
    if (back) {
      this.#undo = from.slice(0, -1);
      this.#redo = [...this.#redo, this.design];
    } else {
      this.#redo = from.slice(0, -1);
      this.#undo = [...this.#undo, this.design];
    }
    this.#lastKey = "";
    this.#draft = null;
    this.typing = null;
    this.cropping = null;
    this.design = to;
    if (this.active && !this.activePage) {
      this.active = null;
      this.deselect();
    }
    const there = new Set(this.here.map((e) => e.id));
    this.selected = this.selected.filter((id) => there.has(id));
    void this.fetchPictures();
    this.#changed();
  }

  // ---- saving ----
  get dirty() {
    return this.#dirty;
  }
  #changed() {
    this.#dirty = true;
    this.broken = false;
    if (this.saving !== "conflict") this.saving = "waiting";
    clearTimeout(this.#timer);
    this.#timer = setTimeout(() => void this.flush(), 800);
  }
  /** Writes what is not saved yet. False when that failed. */
  flush(): Promise<boolean> {
    clearTimeout(this.#timer);
    this.#line = this.#line.then(() => this.#save());
    return this.#line;
  }
  async #save(): Promise<boolean> {
    if (!this.#dirty) return true;
    if (this.saving === "conflict") return false;
    this.saving = "saving";
    try {
      await this.#storePictures();
      const design = this.design;
      this.#dirty = false;
      this.#rev = await invoke<number>("save_print_design", { eventId: this.eventId, doc: this.doc, design, rev: this.#rev });
      this.error = "";
      if (!this.#dirty) this.saving = "saved";
      return true;
    } catch (err) {
      this.#dirty = true;
      const why = reason(err);
      if (why.includes("DESAIN_BERUBAH")) this.saving = "conflict";
      else {
        this.saving = "failed";
        this.error = why;
      }
      return false;
    }
  }
  /** Two laptops: takes the other design, or writes this one over it. */
  async settle(mine: boolean) {
    if (!mine) return this.load();
    const got = await invoke<{ rev: number }>("get_print_design", { eventId: this.eventId, doc: this.doc });
    this.#rev = got.rev;
    this.saving = "waiting";
    await this.flush();
  }
  /** Not saved and left on purpose. */
  abandon() {
    clearTimeout(this.#timer);
    this.#dirty = false;
  }

  /** Pictures from before the editor lie in the text of the design: they get a file. */
  async #storePictures() {
    const inside = new Set<string>();
    for (const p of this.design.pages) for (const e of p.elements ?? []) if (e.type === "image" && e.src.startsWith("data:")) inside.add(e.src);
    for (const data of inside) {
      const path = await this.storePicture(data);
      const swap = (d: PrintDesign): PrintDesign => ({ ...d, pages: d.pages.map((p) => (p.elements?.some((e) => e.type === "image" && e.src === data) ? { ...p, elements: p.elements.map((e) => (e.type === "image" && e.src === data ? { ...e, src: path } : e)) } : p)) });
      this.design = swap(this.design);
      this.#undo = this.#undo.map(swap);
      this.#redo = this.#redo.map(swap);
    }
  }
  async storePicture(data: string): Promise<string> {
    const path = await invoke<string>("save_print_picture", { data });
    this.pictures = { ...this.pictures, [path]: this.pictures[path] ?? data };
    return path;
  }
}
