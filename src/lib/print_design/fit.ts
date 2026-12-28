import { tick } from "svelte";

/** Makes a text smaller until it fits in its box: `maxLines` lines, and no word wider than the box. */
export interface FitText {
  /** pt */
  size: number;
  line: number;
  maxLines?: number;
  /** Room above and under the words together, mm */
  pad?: number;
  /** The whole look and the words: a new style takes the size of the letters away again. */
  key: string;
}

export function fitText(node: HTMLElement, params: FitText) {
  let now = params;
  let gone = false;
  function fit() {
    if (gone) return;
    node.style.fontSize = `${now.size}pt`;
    if (!now.maxLines) return;
    for (let size = now.size, turn = 0; turn < 40; turn++) {
      const px = size / 0.75;
      if (node.offsetHeight - ((now.pad ?? 0) * 96) / 25.4 <= (now.maxLines + 0.4) * px * now.line && node.scrollWidth <= node.clientWidth + 1) return;
      size *= 0.96;
      node.style.fontSize = `${size}pt`;
    }
  }
  fit();
  // Another width of the letters once the font is there
  void document.fonts?.ready.then(fit);
  return {
    update(next: FitText) {
      now = next;
      fit();
      // The new style and the new width may come after this
      void tick().then(fit);
    },
    destroy() {
      gone = true;
    },
  };
}
