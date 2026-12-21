import { describe, expect, it } from "vitest";
import { appendAdminScoreEntry, createAdminScoreEntry } from "../scoringHistory";
import {
  WAITING_TIMER_PRESETS,
  formatCountdownDurationLabel,
  formatMinutesSeconds,
} from "../waitingTimer";

describe("waitingTimer", () => {
  it("exposes exact presets for 1, 1.5, 2, 2.5, and 3 minutes", () => {
    expect(WAITING_TIMER_PRESETS.map((p) => p.minutes)).toEqual([1, 1.5, 2, 2.5, 3]);
    expect(WAITING_TIMER_PRESETS.map((p) => p.durationMs)).toEqual([
      60_000, 90_000, 120_000, 150_000, 180_000,
    ]);
  });

  it("formats duration labels for whole minutes, half minutes, and seconds", () => {
    expect(formatCountdownDurationLabel(35_000)).toBe("35 DETIK");
    expect(formatCountdownDurationLabel(60_000)).toBe("1 MENIT");
    expect(formatCountdownDurationLabel(90_000)).toBe("1.5 MENIT");
    expect(formatCountdownDurationLabel(120_000)).toBe("2 MENIT");
    expect(formatCountdownDurationLabel(150_000)).toBe("2.5 MENIT");
    expect(formatCountdownDurationLabel(180_000)).toBe("3 MENIT");
  });

  it("formats remaining milliseconds as M:SS rounded up", () => {
    expect(formatMinutesSeconds(90_000)).toBe("1:30");
    expect(formatMinutesSeconds(89_001)).toBe("1:30");
    expect(formatMinutesSeconds(89_000)).toBe("1:29");
    expect(formatMinutesSeconds(150_000)).toBe("2:30");
    expect(formatMinutesSeconds(0)).toBe("0:00");
    expect(formatMinutesSeconds(-500)).toBe("0:00");
  });
});

describe("scoringHistory", () => {
  it("prepends newest entries first and caps list length", () => {
    let list = appendAdminScoreEntry(
      [],
      createAdminScoreEntry({
        id: "e1",
        matchClock: "01:55",
        wallTime: "14:00:01",
        side: "aka",
        action: "+1 YUKO",
        snapshot: "AKA 1 – 0 AO",
      }),
      2
    );
    list = appendAdminScoreEntry(
      list,
      createAdminScoreEntry({
        id: "e2",
        matchClock: "01:40",
        wallTime: "14:00:16",
        side: "ao",
        action: "+2 WAZA-ARI",
        snapshot: "AKA 1 – 2 AO",
      }),
      2
    );
    list = appendAdminScoreEntry(
      list,
      createAdminScoreEntry({
        id: "e3",
        matchClock: "01:20",
        wallTime: "14:00:36",
        side: "neutral",
        action: "Reset Partai",
        snapshot: "AKA 0 – 0 AO",
      }),
      2
    );

    expect(list.map((e) => e.id)).toEqual(["e3", "e2"]);
  });
});
