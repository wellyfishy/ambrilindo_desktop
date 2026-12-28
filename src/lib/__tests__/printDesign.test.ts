import { beforeEach, describe, expect, it, vi } from "vitest";

const calls: { cmd: string; args: any }[] = [];
let answer: (cmd: string, args: any) => unknown = () => null;
vi.mock("$lib/api_client", () => ({
  invoke: async (cmd: string, args: any) => {
    calls.push({ cmd, args });
    return answer(cmd, args);
  },
}));

import { contrast, inkOn, mainColors } from "../print_design/colors";
import { cropInto, fitCrop, keepCrop, zoomCrop } from "../print_design/crop";
import { fillText, fromTyping, imageUrl, toTyping } from "../print_design/fields";
import { alignBy, around, bounds, resize, sized, snap, spread, turnTo } from "../print_design/geometry";
import { shape, words } from "../print_design/make";
import { SHAPES, shapePath } from "../print_design/shapes";
import { DesignStore, readDesign } from "../print_design/store.svelte";
import { TEMPLATES, designOf, paletteOf } from "../print_design/templates";
import { plainDesign, type DesignDoc, type PrintDesign } from "../print_design/types";

const sheet = { w: 210, h: 297 };
const box = (x: number, y: number, w: number, h: number, rot = 0) => ({ id: `${x}-${y}`, x, y, w, h, rot });

describe("moving and sizing", () => {
  it("takes the room of a turned element", () => {
    const b = bounds(box(0, 0, 40, 20, 90));
    expect([b.x, b.y, b.w, b.h].map((n) => Math.round(n))).toEqual([10, -10, 20, 40]);
    expect(around([box(0, 0, 10, 10), box(50, 20, 10, 10)])).toEqual({ x: 0, y: 0, w: 60, h: 30 });
  });
  it("keeps the opposite corner in its place, also when turned", () => {
    const corner = (e: ReturnType<typeof box>) => {
      const a = (e.rot * Math.PI) / 180, x = -e.w / 2, y = -e.h / 2;
      return [e.x + e.w / 2 + x * Math.cos(a) - y * Math.sin(a), e.y + e.h / 2 + x * Math.sin(a) + y * Math.cos(a)];
    };
    for (const rot of [0, 30, 90, 215]) {
      const from = box(20, 30, 40, 20, rot), to = resize(from, "se", 7, 12);
      corner(from).forEach((n, i) => expect(corner(to)[i]).toBeCloseTo(n));
    }
    const even = resize(box(0, 0, 40, 20), "se", 20, 0, true);
    expect(even.w / even.h).toBeCloseTo(2);
    expect(resize(box(0, 0, 40, 20), "w", 500, 0).w).toBe(1);
  });
  it("lines up with the middle, the edges and other elements", () => {
    expect(snap(box(84.6, 100, 40, 10), [], sheet, 1)).toMatchObject({ dx: expect.closeTo(0.4), dy: 0 });
    expect(snap(box(51, 100, 40, 10), [box(50, 10, 30, 10)], sheet, 1.5).dx).toBeCloseTo(-1);
    expect(snap(box(60, 100, 33, 10), [], sheet, 1).guides).toEqual([]);
  });
  it("lines up and spreads", () => {
    expect(alignBy([box(10, 10, 20, 10)], "center", sheet).get("10-10")).toEqual({ dx: 85, dy: 0 });
    const list = [box(0, 0, 10, 10), box(12, 0, 10, 10), box(90, 0, 10, 10)];
    expect(spread(list, "x").get("12-0")!.dx).toBeCloseTo(33);
    expect(spread(list.slice(0, 2), "x").size).toBe(0);
  });
  it("turns, and stays on the straight angles", () => {
    expect(turnTo(box(0, 0, 10, 10), 5, -20)).toBe(0);
    expect(turnTo(box(0, 0, 10, 10), 30, 6)).toBe(90);
    expect(turnTo(box(0, 0, 10, 10), 30, 6, true)).toBeGreaterThan(90);
  });
  it("makes everything in a text larger along", () => {
    const t = sized(words("A", { size: 10, pad: [1, 2], radius: 3 }), 2);
    expect([t.size, t.pad, t.radius]).toEqual([20, [2, 4], 6]);
  });
});

describe("picture in its frame", () => {
  it("fills the frame or shows everything, without stretching", () => {
    for (const ratio of [0.4, 1, 2.5]) {
      const cover = fitCrop({ w: 40, h: 20 }, ratio, "cover"), all = fitCrop({ w: 40, h: 20 }, ratio, "contain");
      expect(Math.min(cover.w, cover.h)).toBeCloseTo(100);
      expect(Math.max(all.w, all.h)).toBeCloseTo(100);
      for (const c of [cover, all]) expect((c.w * 40) / (c.h * 20)).toBeCloseTo(ratio);
    }
  });
  it("never leaves the frame wholly", () => {
    expect(keepCrop({ x: 400, y: -900, w: 100, h: 100 })).toMatchObject({ x: 88, y: -88 });
    const c = zoomCrop({ x: 0, y: 0, w: 100, h: 100 }, 2);
    expect(c).toMatchObject({ x: -50, y: -50, w: 200, h: 200 });
  });
  it("leaves no gap when the frame grows", () => {
    const c = cropInto({ x: 0, y: 0, w: 100, h: 100 }, { x: 0, y: 0, w: 40, h: 20 }, { x: 0, y: 0, w: 80, h: 20 });
    expect(c.x).toBeLessThanOrEqual(0);
    expect(c.x + c.w).toBeGreaterThanOrEqual(99.99);
    expect((c.w * 80) / (c.h * 20)).toBeCloseTo(2);
  });
});

describe("data of the event in texts", () => {
  const f = { text: { nama_event: "Kejurda", judul_bagan: "(001) Kata" }, image: { logo_event: null } };
  it("fills in what is known and leaves the rest", () => expect(fillText("{nama_event} {tidak_ada}", f)).toBe("Kejurda {tidak_ada}"));
  it("keeps what differs per sheet while typing", () => {
    expect(toTyping("{nama_event}: {judul_bagan}", f)).toBe("Kejurda: [Nama bagan]");
    expect(fromTyping("Kelas [Nama bagan]")).toBe("Kelas {judul_bagan}");
  });
  it("finds pictures", () => {
    expect(imageUrl("field:logo_event", f, {})).toBeNull();
    expect(imageUrl("print_design/a.png", f, { "print_design/a.png": "data:x" })).toBe("data:x");
  });
});

describe("colours", () => {
  it("can always be read", () => {
    for (const c of ["#ffffff", "#facc15", "#1d4ed8", "#0b0b0b", "#808080"]) expect(contrast(c, inkOn(c))).toBeGreaterThan(4.4);
  });
  it("takes the colours of a logo, not its white", () => {
    const px = [...Array(60).fill([255, 255, 255, 255]), ...Array(30).fill([200, 20, 20, 255]), ...Array(10).fill([20, 60, 200, 255])].flat();
    expect(mainColors(new Uint8ClampedArray(px))).toEqual(["#c81414", "#143cc8"]);
  });
});

describe("reading a design", () => {
  const docs: DesignDoc[] = ["hasil", "roster_bagan"];
  it("refuses what is not a design", () => {
    for (const x of [null, 3, "x", {}, { version: 2, pages: [] }, { version: 1 }]) expect(readDesign(x, "hasil")).toBeNull();
  });
  it("puts back pages that are missing, in their place", () => {
    const d = plainDesign("hasil");
    const got = readDesign({ version: 1, pages: d.pages.filter((p) => p.kind !== "juara") }, "hasil")!;
    expect(got.pages.map((p) => p.kind)).toEqual(d.pages.map((p) => p.kind));
  });
  it("leaves out elements that cannot be drawn or bring their own style", () => {
    const good = words("Halo");
    const bad = [null, 7, { ...good, id: "a", x: "1" }, { ...good, id: "b", text: undefined }, { ...good, id: "c", color: "red;position:fixed" }, { ...good, id: "d", fill: "url(http://x/y)" }, { ...shape("rect"), shape: "skull" }, good];
    const pages = plainDesign("hasil").pages.map((p) => (p.kind === "cover" ? { ...p, elements: [good, ...bad] } : p));
    expect(readDesign({ version: 1, pages }, "hasil")!.pages[0].elements).toEqual([good]);
  });
  it("keeps every template whole", () => {
    for (const doc of docs) for (const t of TEMPLATES.filter((t) => t.make)) {
      const d = designOf(t, doc, paletteOf("#b91c1c", "#facc15"));
      expect(readDesign(JSON.parse(JSON.stringify(d)), doc), t.name).toEqual(JSON.parse(JSON.stringify(d)));
      const kinds = d.pages.filter((p) => p.elements && !["cover", "back", "day-cover", "custom"].includes(p.kind));
      // Results never get lost: every list page still has its list, on the paper
      for (const p of kinds) {
        const list = p.elements!.filter((e) => e.type === "data");
        expect(list.length, `${t.name} ${p.kind}`).toBe(1);
        expect(list[0].x >= 5 && list[0].y >= 5 && list[0].x + list[0].w <= p.w - 5 && list[0].y + list[0].h <= p.h - 5, `${t.name} ${p.kind}`).toBe(true);
      }
    }
  });
  it("can draw every shape", () => {
    for (const s of SHAPES) expect(shapePath(s.kind, 30, 20) ?? "", s.kind).not.toMatch(/NaN|undefined/);
  });
});

describe("the open design", () => {
  let store: DesignStore;
  const names = () => store.design.pages.find((p) => p.kind === "cover")!.elements?.map((e) => (e.type === "text" ? e.text : e.type)) ?? null;
  const withText = (text: string): PrintDesign => ({ version: 1, pages: plainDesign("hasil").pages.map((p) => (p.kind === "cover" ? { ...p, elements: [words(text)] } : p)) });
  beforeEach(async () => {
    calls.length = 0;
    answer = (cmd) => (cmd === "get_print_design" ? { rev: 4, design: null, broken: false } : 5);
    store = new DesignStore(9, "hasil");
    await store.load();
  });
  it("starts as it comes and writes nothing by itself", async () => {
    expect(names()).toBeNull();
    await store.flush();
    expect(calls.some((c) => c.cmd === "save_print_design")).toBe(false);
  });
  it("goes back and forward, and saves on the revision it knows", async () => {
    store.apply(() => withText("satu"));
    store.apply(() => withText("dua"));
    store.undo();
    expect(names()).toEqual(["satu"]);
    store.redo();
    expect(names()).toEqual(["dua"]);
    expect(await store.flush()).toBe(true);
    const saves = calls.filter((c) => c.cmd === "save_print_design");
    expect(saves.map((c) => c.args.rev)).toEqual([4]);
    store.undo();
    await store.flush();
    expect(calls.at(-1)!.args.rev).toBe(5);
  });
  it("tells that another laptop was first, and does not write over it unasked", async () => {
    answer = (cmd) => {
      if (cmd === "save_print_design") throw "DESAIN_BERUBAH";
      return { rev: 8, design: null, broken: false };
    };
    store.apply(() => withText("punyaku"));
    expect(await store.flush()).toBe(false);
    expect(store.saving).toBe("conflict");
    calls.length = 0;
    await store.flush();
    expect(calls).toEqual([]);
    answer = (cmd) => (cmd === "save_print_design" ? 9 : { rev: 8, design: null, broken: false });
    await store.settle(true);
    expect(calls.at(-1)!.args.rev).toBe(8);
    expect(store.saving).toBe("saved");
  });
  it("keeps the work when saving fails", async () => {
    answer = () => { throw "disk penuh"; };
    store.apply(() => withText("jangan hilang"));
    expect(await store.flush()).toBe(false);
    expect([store.saving, store.error, store.dirty]).toEqual(["failed", "disk penuh", true]);
    expect(names()).toEqual(["jangan hilang"]);
  });
});
