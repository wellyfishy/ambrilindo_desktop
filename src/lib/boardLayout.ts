// How the arena scoreboard places the corners. Presentation only: AKA / AO data,
// winner codes and sync never change when the sides are swapped.

/** "stacked" = AKA above AO; "split" = AO and AKA side by side */
export type BoardLayout = "stacked" | "split";
export type BoardSide = "aka" | "ao";

export interface BoardView {
  layout: BoardLayout;
  /** Split only: AKA on the left instead of AO */
  swapped: boolean;
  /** Only this corner is on the board (e.g. while one athlete performs a kata); null = both */
  solo: BoardSide | null;
}

export const DEFAULT_BOARD_VIEW: BoardView = { layout: "split", swapped: false, solo: null };

/** Is this corner on the board? */
export function showsSide(view: BoardView, side: BoardSide): boolean {
  return view.solo === null || view.solo === side;
}

/** Corners from left to right: AO, AKA unless a split board is swapped */
export function boardSides(view: BoardView): [BoardSide, BoardSide] {
  return view.layout === "split" && view.swapped ? ["aka", "ao"] : ["ao", "aka"];
}

/** Reads the view from a live payload. Payloads built by the host do not carry these
 *  fields; those keep the view the board already has. */
export function boardViewFromPayload(data: any, current: BoardView): BoardView {
  const layout = data?.boardLayout === "split" || data?.boardLayout === "stacked" ? data.boardLayout : current.layout;
  const swapped = typeof data?.boardSwapped === "boolean" ? data.boardSwapped : current.swapped;
  const solo = data?.boardSolo === "aka" || data?.boardSolo === "ao" || data?.boardSolo === null ? data.boardSolo : current.solo;
  return layout === current.layout && swapped === current.swapped && solo === current.solo ? current : { layout, swapped, solo };
}

const storageKey = (tatami: number) => `ambrilindo.boardView.${tatami}`;

/** The view last chosen for this tatami on this device. Solo is never remembered: a board
 *  must not open with one athlete missing. */
export function loadBoardView(tatami: number): BoardView {
  try {
    const raw = JSON.parse(localStorage.getItem(storageKey(tatami)) || "null");
    return raw && typeof raw === "object"
      ? boardViewFromPayload({ boardLayout: raw.layout, boardSwapped: raw.swapped }, DEFAULT_BOARD_VIEW)
      : DEFAULT_BOARD_VIEW;
  } catch {
    return DEFAULT_BOARD_VIEW;
  }
}

export function saveBoardView(tatami: number, view: BoardView): void {
  try {
    localStorage.setItem(storageKey(tatami), JSON.stringify({ layout: view.layout, swapped: view.swapped }));
  } catch {}
}
