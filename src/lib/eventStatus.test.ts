import { describe, expect, it } from "vitest";
import { eventStatus } from "./eventStatus";
import type { EventOverview } from "./types";

const event = (o: Partial<EventOverview>): EventOverview => ({
  event_id: 1, athletes: 0, contingents: 0, categories: 0, tatamis: 0, bagans: 0, total_matches: 0, finished_matches: 0, ...o,
});

describe("eventStatus", () => {
  it("says where the event is in one phrase", () => {
    expect(eventStatus(event({}))).toBe("Belum mulai");
    expect(eventStatus(event({ athletes: 245, bagans: 3, total_matches: 9 }))).toBe("Belum mulai");
    expect(eventStatus(event({ total_matches: 9, finished_matches: 4 }))).toBe("4 dari 9 partai");
    expect(eventStatus(event({ total_matches: 9, finished_matches: 9 }))).toBe("Sudah selesai");
  });
});
