import { describe, expect, it } from "vitest";
import {
  A4_LANDSCAPE_WIDTH_PX,
  buildBookletJumpItems,
  computeBookletPreviewScale,
} from "$lib/bookletPreview";

describe("bookletPreview scaling", () => {
  it("scales down in Fit mode when the preview pane is narrower than an A4 landscape sheet", () => {
    // Typical #cetak preview pane inside 1440px window with both sidebars open (~840px)
    const scale = computeBookletPreviewScale({
      canvasWidthPx: 840,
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
          widestSheetPx: A4_LANDSCAPE_WIDTH_PX,
      })
    ).toBe(1);

    expect(
      computeBookletPreviewScale({
        canvasWidthPx: 200,
          widestSheetPx: A4_LANDSCAPE_WIDTH_PX,
      })
    ).toBe(0.25);
  });
});

describe("buildBookletJumpItems", () => {
  it("follows the order of the pages, the brackets in their place", () => {
    const items = buildBookletJumpItems(
      [
        { id: "page-cover", kind: "cover" },
        { id: "page-own", kind: "custom", name: "Sambutan" },
        { id: "page-daftar-juara", kind: "juara" },
        { id: "page-bracket", kind: "bracket" },
        { id: "page-back-cover", kind: "back" },
      ],
      [
        { id: "page-g-1-1", label: "Hari 1, Tatami 1", isGroup: true },
        { id: "page-bagan-42", label: "002 KUMITE -67 KG" },
      ],
    );
    expect(items.map((i) => i.id)).toEqual(["page-cover", "page-own", "page-daftar-juara", "page-g-1-1", "page-bagan-42", "page-back-cover"]);
    expect(items[1].label).toBe("Sambutan");
    expect(items[2].label).toBe("Juara per bagan");
  });
});
