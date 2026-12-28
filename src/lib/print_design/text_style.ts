import type { TextElement } from "./types";

/** Look of a text, for the sheet and for the box somebody types in. */
export function textStyle(e: TextElement): string {
  const back = e.fill && !e.hug ? ` background: ${e.fill}; padding: ${e.pad?.[0] ?? 0}mm ${e.pad?.[1] ?? 0}mm; border-radius: ${e.radius ?? 0}mm;` : "";
  return (
    `font-family: ${e.font.replace(/"/g, "'")}; font-weight: ${e.weight}; line-height: ${e.line}; color: ${e.color}; text-align: ${e.align}; --sh: ${e.shadow ?? "none"};` +
    (e.italic ? " font-style: italic;" : "") +
    (e.underline ? " text-decoration: underline;" : "") +
    (e.spacing ? ` letter-spacing: ${e.spacing}em;` : "") +
    (e.caps ? " text-transform: uppercase;" : "") +
    back
  );
}
/** Background that goes around the words only */
export const hugStyle = (e: TextElement) => `background: ${e.fill}; padding: ${e.pad?.[0] ?? 0}mm ${e.pad?.[1] ?? 0}mm; border-radius: ${e.radius ?? 0}mm;`;
