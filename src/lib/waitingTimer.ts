import { t } from "$lib/i18n.svelte";

export interface WaitingTimerPreset {
  minutes: number;
  durationMs: number;
  label: string;
  boardLabel: string;
}

export const WAITING_TIMER_PRESETS: readonly WaitingTimerPreset[] = [
  { minutes: 1, durationMs: 60_000, label: "1m", get boardLabel() { return t("1 MENIT"); } },
  { minutes: 1.5, durationMs: 90_000, label: "1.5m", get boardLabel() { return t("1,5 MENIT"); } },
  { minutes: 2, durationMs: 120_000, label: "2m", get boardLabel() { return t("2 MENIT"); } },
  { minutes: 2.5, durationMs: 150_000, label: "2.5m", get boardLabel() { return t("2,5 MENIT"); } },
  { minutes: 3, durationMs: 180_000, label: "3m", get boardLabel() { return t("3 MENIT"); } },
] as const;

/** Kumite medical time: whole minutes only (1, 2, 3). */
export const MEDICAL_TIMER_PRESETS: readonly WaitingTimerPreset[] = WAITING_TIMER_PRESETS.filter((p) =>
  Number.isInteger(p.minutes)
);

/** Formats countdown duration cleanly for scoreboard eyebrow labels ("35 DETIK", "1.5 MENIT", "3 MENIT"). */
export function formatCountdownDurationLabel(durationMs: number): string {
  const safeMs = Math.max(0, Number(durationMs) || 0);
  if (safeMs >= 60_000 && safeMs % 30_000 === 0) {
    const mins = safeMs / 60_000;
    const text = Number.isInteger(mins) ? String(mins) : mins.toFixed(1);
    return t("{n} MENIT", { n: text });
  }
  return t("{n} DETIK", { n: Math.round(safeMs / 1000) });
}

/** Formats remaining milliseconds as M:SS (rounded up, e.g. 90_000 -> "1:30", 0 -> "0:00"). */
export function formatMinutesSeconds(ms: number): string {
  const totalSec = Math.max(0, Math.ceil(ms / 1000));
  const m = Math.floor(totalSec / 60);
  const s = totalSec % 60;
  return `${m}:${String(s).padStart(2, "0")}`;
}
