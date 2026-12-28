/**
 * Paper of the booklet. One set of rules for the preview's own print and for the PDF: every sheet
 * is a whole page without margins, the white around the content belongs to the sheet itself.
 */
export const BOOK_PRINT_CSS = `
  @page cover-sheet { size: 297mm 166.95mm; margin: 0; }
  @page portrait-sheet { size: 210mm 297mm; margin: 0; }
  @page landscape-sheet { size: 297mm 210mm; margin: 0; }
  @media print {
    .booklet-page { display: block !important; break-inside: avoid !important; break-after: page !important; margin: 0 !important; padding: 0 !important; width: auto !important; }
    .booklet-page.size-cover { page: cover-sheet !important; }
    .booklet-page.size-portrait { page: portrait-sheet !important; }
    .booklet-page.size-landscape { page: landscape-sheet !important; }
    /* A hair lower than the paper: a sheet that is exactly as high spills an empty page. */
    .booklet-page.size-cover .sheet { height: 166.92mm !important; }
    .booklet-page.size-portrait .sheet { height: 296.8mm !important; }
    .booklet-page.size-landscape .sheet { height: 209.8mm !important; }
    .booklet-page .sheet { box-shadow: none !important; margin: 0 !important; border-radius: 0 !important; }
    /* Nothing follows the last page: a forced break there gives an empty one. */
    .booklet-page.last { break-after: auto !important; }
  }
`;
