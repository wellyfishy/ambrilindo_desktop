import { canon } from "$lib/category_name";
import { t } from "$lib/i18n.svelte";

/**
 * Order of the drawing ceremony: kata perorangan → kata beregu → kumite → kumite beregu.
 * Inside a group: age class (pra-usia dini … senior), putra before putri, lighter before
 * heavier (+84 after -84), then name.
 */
export interface OrderableCategory {
  nama_nomor_tanding: string;
  is_kumite: boolean;
  is_beregu: boolean;
}

const AGE_TIERS: [RegExp, number][] = [
  [/\bPRA[-\s]?USIA\s+DINI\b/, 0],
  [/\bUSIA\s+DINI\b/, 1],
  [/\bPRA[-\s]?PEMULA\b/, 2],
  [/\bPEMULA\b/, 3],
  [/\bKADET\b/, 4],
  [/\bJUNIOR\b/, 5],
  [/\b(?:U[-\s]?21|UNDER\s+21)\b/, 6],
  [/\bSENIOR\b/, 7],
];

export function drawingGroup(c: OrderableCategory): number {
  if (!c.is_kumite) return c.is_beregu ? 1 : 0;
  return c.is_beregu ? 3 : 2;
}

export const drawingGroupLabel = (group: number): string => [t("KATA PERORANGAN"), t("KATA BEREGU"), t("KUMITE PERORANGAN"), t("KUMITE BEREGU")][group];

function ageRank(name: string): number {
  const up = canon(name);
  for (const [pattern, tier] of AGE_TIERS) {
    if (pattern.test(up)) return tier;
  }
  return AGE_TIERS.length;
}

function weightRank(name: string): number {
  const up = canon(name);
  const m = up.match(/([-+])\s*(\d+(?:[.,]\d+)?)\s*KG/);
  if (!m) {
    return /\bOPEN\b|\bBEBAS\b/.test(up) ? 9999 : 9998;
  }
  const w = parseFloat(m[2].replace(",", "."));
  return m[1] === "+" ? w + 0.5 : w;
}

function genderRank(name: string): number {
  const up = canon(name);
  if (/\b(?:PUTRA|PA)\b/.test(up)) return 0;
  if (/\b(?:PUTRI|PI)\b/.test(up)) return 1;
  return 2;
}

export function sortForDrawing<T extends OrderableCategory>(cats: T[]): T[] {
  return [...cats].sort(
    (a, b) =>
      drawingGroup(a) - drawingGroup(b) ||
      ageRank(a.nama_nomor_tanding) - ageRank(b.nama_nomor_tanding) ||
      genderRank(a.nama_nomor_tanding) - genderRank(b.nama_nomor_tanding) ||
      weightRank(a.nama_nomor_tanding) - weightRank(b.nama_nomor_tanding) ||
      a.nama_nomor_tanding.localeCompare(b.nama_nomor_tanding)
  );
}

// ---- Live drawing progress (to continue a stopped ceremony later) ----------------
export interface LiveDrawingProgress {
  /** category ids in ceremony order, as started */
  ids: number[];
  /** how many of them are already drawn */
  next: number;
  at: number;
}

function activeDbScope(): string {
  try {
    return sessionStorage.getItem("ambrilindo_db_scope") || "default";
  } catch {
    return "default";
  }
}

const progressKey = (eventId: number) => `ambrilindo.liveDrawing.progress.${activeDbScope()}.${eventId}`;

export function saveLiveProgress(eventId: number, cats: { id: number }[], next: number) {
  try {
    localStorage.setItem(progressKey(eventId), JSON.stringify({ ids: cats.map((c) => c.id), next, at: Date.now() }));
  } catch {}
}

export function loadLiveProgress(eventId: number): LiveDrawingProgress | null {
  try {
    const p = JSON.parse(localStorage.getItem(progressKey(eventId)) || "null");
    if (p && Array.isArray(p.ids) && typeof p.next === "number" && p.next < p.ids.length) return p;
  } catch {}
  return null;
}

export function clearLiveProgress(eventId: number) {
  try {
    localStorage.removeItem(progressKey(eventId));
  } catch {}
}
