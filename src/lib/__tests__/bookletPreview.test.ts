import { describe, expect, it } from "vitest";
import {
  A4_LANDSCAPE_WIDTH_PX,
  A4_PORTRAIT_WIDTH_PX,
  buildBookletJumpItems,
  computeBookletPreviewScale,
  widestVisibleSheetPx,
} from "$lib/bookletPreview";

describe("bookletPreview scaling", () => {
  it("scales down in Fit mode when the preview pane is narrower than an A4 landscape sheet", () => {
    // Typical #cetak preview pane inside 1440px window with both sidebars open (~840px)
    const scale = computeBookletPreviewScale({
      canvasWidthPx: 840,
      zoomMode: "fit",
      widestSheetPx: A4_LANDSCAPE_WIDTH_PX,
      horizontalPaddingPx: 52,
    });
    expect(scale).toBeGreaterThan(0.65);
    expect(scale).toBeLessThan(0.75);
    // Scaled width must fit cleanly inside available width (840 - 52 = 788px)
    expect(A4_LANDSCAPE_WIDTH_PX * scale).toBeLessThanOrEqual(789);
  });

  it("caps Fit mode at 1.0 on wide displays and enforces minimum floor on tiny panes", () => {
    expect(
      computeBookletPreviewScale({
        canvasWidthPx: 1600,
        zoomMode: "fit",
        widestSheetPx: A4_LANDSCAPE_WIDTH_PX,
      })
    ).toBe(1);

    expect(
      computeBookletPreviewScale({
        canvasWidthPx: 200,
        zoomMode: "fit",
        widestSheetPx: A4_LANDSCAPE_WIDTH_PX,
      })
    ).toBe(0.25);
  });

  it("honors explicit fixed zoom presets", () => {
    expect(
      computeBookletPreviewScale({
        canvasWidthPx: 800,
        zoomMode: "75",
        widestSheetPx: A4_LANDSCAPE_WIDTH_PX,
      })
    ).toBe(0.75);
    expect(
      computeBookletPreviewScale({
        canvasWidthPx: 800,
        zoomMode: "85",
        widestSheetPx: A4_LANDSCAPE_WIDTH_PX,
      })
    ).toBe(0.85);
    expect(
      computeBookletPreviewScale({
        canvasWidthPx: 800,
        zoomMode: "100",
        widestSheetPx: A4_LANDSCAPE_WIDTH_PX,
      })
    ).toBe(1);
  });

  it("picks 210mm portrait width only when portrait view has no 16:9 covers", () => {
    expect(
      widestVisibleSheetPx({
        mode: "hasil",
        viewFilter: "portrait",
        coverEnabled: false,
        penutupEnabled: false,
      })
    ).toBe(A4_PORTRAIT_WIDTH_PX);

    expect(
      widestVisibleSheetPx({
        mode: "hasil",
        viewFilter: "portrait",
        coverEnabled: true,
        penutupEnabled: false,
      })
    ).toBe(A4_LANDSCAPE_WIDTH_PX);

    expect(
      widestVisibleSheetPx({
        mode: "roster_bagan",
        viewFilter: "portrait",
        coverEnabled: false,
        penutupEnabled: false,
      })
    ).toBe(A4_LANDSCAPE_WIDTH_PX);
  });
});

describe("buildBookletJumpItems", () => {
  it("omits portrait recap and back cover in roster_bagan mode and labels cover as 16:9", () => {
    const items = buildBookletJumpItems({
      mode: "roster_bagan",
      coverEnabled: true,
      penutupEnabled: true,
      hasRoster: true,
      lampiran: [{ kind: "bracket", id: "page-bagan-10", label: "(001) KATA PUTRA" }],
    });
    expect(items.map((i) => i.id)).toEqual(["page-cover", "page-roster", "page-bagan-10"]);
    expect(items[0].badge).toBe("16:9");
  });

  it("places Sampul Penutup after Daftar Juara and before Roster & Lampiran Bagan in hasil mode", () => {
    const items = buildBookletJumpItems({
      mode: "hasil",
      coverEnabled: true,
      penutupEnabled: true,
      hasRoster: true,
      lampiran: [
        { kind: "cover", key: "g-1-1", title: "DAY 1 - TATAMI 1" },
        { kind: "bracket", id: "page-bagan-42", label: "(002) KUMITE -67 KG" },
      ],
    });
    expect(items.map((i) => i.id)).toEqual([
      "page-cover",
      "page-klasemen",
      "page-daftar-juara",
      "page-back-cover",
      "page-roster",
      "page-g-1-1",
      "page-bagan-42",
    ]);
    expect(items[0].badge).toBe("16:9");
    expect(items[1].badge).toBe("PORTRAIT");
    expect(items[3].badge).toBe("16:9");
    expect(items[4].badge).toBe("LANDSCAPE");
  });
});
