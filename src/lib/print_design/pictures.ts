import { t } from "$lib/i18n.svelte";

/** A picture file as a data URL, not larger than paper needs. See-through parts stay. */
export function readPicture(file: File, most = 2400): Promise<{ url: string; ratio: number }> {
  return new Promise((resolve, reject) => {
    const from = URL.createObjectURL(file);
    const img = new Image();
    const end = () => URL.revokeObjectURL(from);
    img.onerror = () => {
      end();
      reject(new Error(t("Gambar ini belum bisa dibuka. Coba gambar lain.")));
    };
    img.onload = () => {
      // A drawing (SVG) may have no size of its own
      const w0 = img.naturalWidth || 1200, h0 = img.naturalHeight || 1200;
      const k = Math.min(1, most / Math.max(w0, h0));
      const c = Object.assign(document.createElement("canvas"), { width: Math.max(1, Math.round(w0 * k)), height: Math.max(1, Math.round(h0 * k)) });
      const g = c.getContext("2d");
      if (!g) return reject(new Error(t("Gambar ini belum bisa dibuka.")));
      g.imageSmoothingQuality = "high";
      g.drawImage(img, 0, 0, c.width, c.height);
      end();
      resolve({ url: c.toDataURL("image/webp", 0.92), ratio: w0 / h0 });
    };
    img.src = from;
  });
}

export function ratioOf(url: string): Promise<number> {
  return new Promise((done) => {
    const img = new Image();
    img.onload = () => done(img.naturalWidth && img.naturalHeight ? img.naturalWidth / img.naturalHeight : 1);
    img.onerror = () => done(1);
    img.src = url;
  });
}
