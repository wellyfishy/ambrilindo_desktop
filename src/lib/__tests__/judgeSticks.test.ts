import { describe, expect, it } from "vitest";
import { classifyStickEvent, rowsFromStickLogs, StickTracker, type StickState } from "../judgeSticks";
import type { StickLogEntry } from "../types";

describe("judgeSticks classification & history persistence", () => {
  it("records a single-judge non-scoring press while timer is running", () => {
    let lastState: StickState | null = null;
    const tracker = new StickTracker((s) => (lastState = s));
    expect(tracker.press("a")).toBe(true); // J1 AKA YUKO
    expect(lastState).not.toBeNull();
    const classified = classifyStickEvent(lastState!, { timerRunning: true });
    expect(classified).not.toBeNull();
    expect(classified!.mode).toBe("match");
    expect(classified!.result).toBe("1 JURI");
    expect(classified!.tone).toBe("none");
    expect(classified!.lastPress).toEqual({ judge: 1, side: "aka", level: 1, key: "a" });
    expect(classified!.votes[0]).toEqual({ side: "aka", level: 1, key: "a" });
    tracker.dispose();
  });

  it("records a single-judge press during YAME (timer paused)", () => {
    let lastState: StickState | null = null;
    const tracker = new StickTracker((s) => (lastState = s));
    tracker.press("l"); // J2 AO IPPON
    const classified = classifyStickEvent(lastState!, { timerRunning: false });
    expect(classified!.mode).toBe("yame");
    expect(classified!.result).toBe("1 JURI");
    expect(classified!.lastPress).toEqual({ judge: 2, side: "ao", level: 3, key: "l" });
    tracker.dispose();
  });

  it("records every press during Uji Stick (checkMode)", () => {
    let lastState: StickState | null = null;
    const tracker = new StickTracker((s) => (lastState = s));
    tracker.press("c"); // J1 AKA IPPON
    const classified = classifyStickEvent(lastState!, { checkMode: true, timerRunning: false });
    expect(classified).not.toBeNull();
    expect(classified!.mode).toBe("check");
    expect(classified!.result).toBe("UJI · J1 AKA IPPON");
    expect(classified!.tone).toBe("aka");
    expect(classified!.votes[0]).toEqual({ side: "aka", level: 3, key: "c" });
    expect(classified!.votes[1]).toBeNull();
    tracker.dispose();
  });

  it("records consensus scoring and split non-scoring multi-judge exchanges", () => {
    let lastState: StickState | null = null;
    const tracker = new StickTracker((s) => (lastState = s));
    tracker.press("a"); // J1 AKA 1
    tracker.press("j"); // J2 AO 1 (split, no score)
    const split = classifyStickEvent(lastState!, { timerRunning: true });
    expect(split!.result).toBe("BERBEDA");
    expect(split!.tone).toBe("none");

    tracker.press("o"); // J3 AKA 3 -> AKA gets YUKO (1 + 3)
    const scored = classifyStickEvent(lastState!, { timerRunning: true });
    expect(scored!.result).toBe("AKA YUKO");
    expect(scored!.tone).toBe("aka");
    tracker.dispose();
  });

  it("reconstructs distinct Uji Stick rows and collapsed match exchanges from DB logs", () => {
    const entries: StickLogEntry[] = [
      // Newest first (id DESC, matching get_stick_logs)
      {
        id: 12,
        event_id: 1,
        bagan_id: 2,
        detail_bagan_id: 50,
        tatami_number: 1,
        session_id: "s1",
        incident_id: 2,
        mode: "match",
        match_clock: "01:40.00",
        wall_time: "22:10:05",
        timer_running: true,
        judge: 2,
        side: "aka",
        level: 2,
        key_char: "h",
        votes_json: JSON.stringify([{ side: "aka", level: 1, key: "a" }, { side: "aka", level: 2, key: "h" }, null, null]),
        result: "AKA YUKO",
        tone: "aka",
      },
      {
        id: 11,
        event_id: 1,
        bagan_id: 2,
        detail_bagan_id: 50,
        tatami_number: 1,
        session_id: "s1",
        incident_id: 2,
        mode: "match",
        match_clock: "01:40.20",
        wall_time: "22:10:04",
        timer_running: true,
        judge: 1,
        side: "aka",
        level: 1,
        key_char: "a",
        votes_json: JSON.stringify([{ side: "aka", level: 1, key: "a" }, null, null, null]),
        result: "1 JURI",
        tone: "none",
      },
      {
        id: 10,
        event_id: 1,
        bagan_id: 2,
        detail_bagan_id: 50,
        tatami_number: 1,
        session_id: "s1",
        incident_id: 1,
        mode: "check",
        match_clock: "02:00.00",
        wall_time: "22:09:02",
        timer_running: false,
        judge: 1,
        side: "ao",
        level: 1,
        key_char: "d",
        votes_json: JSON.stringify([{ side: "ao", level: 1, key: "d" }, null, null, null]),
        result: "UJI · J1 AO YUKO",
        tone: "ao",
      },
      {
        id: 9,
        event_id: 1,
        bagan_id: 2,
        detail_bagan_id: 50,
        tatami_number: 1,
        session_id: "s1",
        incident_id: 1,
        mode: "check",
        match_clock: "02:00.00",
        wall_time: "22:09:01",
        timer_running: false,
        judge: 1,
        side: "aka",
        level: 1,
        key_char: "a",
        votes_json: JSON.stringify([{ side: "aka", level: 1, key: "a" }, null, null, null]),
        result: "UJI · J1 AKA YUKO",
        tone: "aka",
      },
    ];

    const rows = rowsFromStickLogs(entries);
    // Match exchange collapses ids 12+11 into 1 row; both check presses stay distinct!
    expect(rows.length).toBe(3);
    expect(rows[0].result).toBe("AKA YUKO");
    expect(rows[1].result).toBe("UJI · J1 AO YUKO");
    expect(rows[2].result).toBe("UJI · J1 AKA YUKO");
  });
});
