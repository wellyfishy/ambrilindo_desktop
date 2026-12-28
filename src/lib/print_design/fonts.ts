import "./fonts.css";

export interface FontChoice {
  name: string;
  /** CSS font stack */
  stack: string;
  weights: number[];
  italic?: boolean;
}
const windows = (name: string, back = "sans-serif", weights = [400, 700]): FontChoice => ({ name, stack: `'${name}', ${back}`, weights, italic: true });

/** Letters that are in the app, and those that every Windows has. */
export const FONTS: FontChoice[] = [
  { name: "Inter", stack: "'Inter Cetak', 'Segoe UI', sans-serif", weights: [400, 600, 700, 800, 900], italic: true },
  { name: "Roboto", stack: "'Roboto Cetak', Arial, sans-serif", weights: [400, 500, 700, 900], italic: true },
  { name: "Oswald", stack: "'Oswald Cetak', 'Arial Narrow', sans-serif", weights: [300, 400, 500, 600, 700] },
  windows("Impact", "sans-serif", [400]),
  windows("Bahnschrift", "sans-serif", [300, 400, 600, 700]),
  windows("Arial Black", "sans-serif", [900]),
  windows("Arial"),
  windows("Segoe UI", "sans-serif", [400, 600, 700, 900]),
  windows("Franklin Gothic Medium", "sans-serif", [400]),
  windows("Trebuchet MS"),
  windows("Verdana"),
  windows("Calibri"),
  windows("Georgia", "serif"),
  windows("Cambria", "serif"),
  windows("Palatino Linotype", "serif"),
  windows("Times New Roman", "serif"),
  windows("Sylfaen", "serif", [400]),
  windows("Segoe Script", "cursive"),
  windows("Segoe Print", "cursive"),
  windows("Ink Free", "cursive", [400]),
  windows("Comic Sans MS", "cursive"),
  windows("Consolas", "monospace"),
];

/** Name of the first font of a stack, as people know it */
export const fontName = (stack: string) => {
  const first = stack.split(",")[0].replace(/["']/g, "").trim().replace(/ Cetak$/, "");
  return /^(ui-|system-ui|-apple)/.test(first) ? "Segoe UI" : first;
};
export const fontOf = (stack: string) => FONTS.find((f) => f.name === fontName(stack));
/** Next weight for the button "tebal" */
export function boldOf(stack: string, now: number): number {
  const all = fontOf(stack)?.weights ?? [400, 700];
  const regular = all.filter((w) => w < 600).at(-1) ?? all[0], bold = all.find((w) => w >= 700) ?? all.at(-1)!;
  return now >= 600 ? regular : bold;
}
/** Weight that this font has, closest to `want` */
export const weightFor = (f: FontChoice, want: number) => f.weights.reduce((a, b) => (Math.abs(b - want) < Math.abs(a - want) ? b : a));
