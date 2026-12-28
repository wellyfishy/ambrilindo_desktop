import { beforeEach, describe, expect, it, vi } from "vitest";
import { textCell } from "$lib/auto_schedule";
import { loadRosterData, syncFestivalTatamis } from "$lib/roster_data";
import type { EnrichedTimetableDay } from "$lib/types";
import { category } from "./demo_event";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("$lib/api_client", () => ({ invoke }));

const athlete = (id: number) => ({ id, nama: `A${id}` });
const festival = {
  sections: [
    { tatami_id: 1, categories: [{ id: 10, atlet_count: 3, matches: [{ aka: athlete(5), ao: athlete(3) }, { aka: athlete(4), ao: null }] }] },
    { tatami_id: 2, categories: [{ id: 11, atlet_count: 2, matches: [{ aka: athlete(8), ao: athlete(7) }] }] },
  ],
};
const day = (place: [number, number][]): EnrichedTimetableDay[] => [
  {
    id: 1, event_id: 9, order: 0, tanggal: null, label: "Day 1",
    rows: place.map(([tatami, id], i) => ({ id: i, day_id: 1, order: i, row_type: "slot", time_label: "", label_text: "", conflicts: [], cells: [{ ...textCell(tatami, tatami, ""), nomor_tanding_id: id }] })),
  },
];
const saves = () => invoke.mock.calls.filter(([command]) => command === "save_festival_roster_state");

describe("festival roster after a save of Jadwal", () => {
  beforeEach(() => {
    invoke.mockReset();
    invoke.mockImplementation(async (command: string) => (command === "get_festival_roster_data" ? structuredClone(festival) : undefined));
  });

  it("moves the class to the tatami of Jadwal and keeps every pair, the bye last", async () => {
    expect(await syncFestivalTatamis(9, day([[2, 10], [2, 11]]))).toBe(true);
    expect(saves()).toEqual([
      ["save_festival_roster_state", { eventId: 9, rosterState: { tatami_assignments: { "1": [], "2": [10, 11] }, athlete_pairings: { "10": [5, 3, 4], "11": [8, 7] }, manual_order: true } }],
    ]);
  });

  it("writes nothing when the tatamis are the same or festival is not in Jadwal", async () => {
    expect(await syncFestivalTatamis(9, day([[1, 10], [2, 11]]))).toBe(false);
    expect(await syncFestivalTatamis(9, day([]))).toBe(false);
    expect(saves()).toEqual([]);
  });

  it("takes over the order of Jadwal; what is not scheduled comes last", async () => {
    expect(await syncFestivalTatamis(9, day([[2, 11], [2, 10]]))).toBe(true);
    expect(saves()[0][1].rosterState.tatami_assignments).toEqual({ "1": [], "2": [11, 10] });
    invoke.mockClear();
    expect(await syncFestivalTatamis(9, day([[1, 11]]))).toBe(true);
    expect(saves()[0][1].rosterState.tatami_assignments).toEqual({ "1": [11, 10], "2": [] });
  });

  it("an event with festival brackets never reads the festival roster", async () => {
    invoke.mockImplementation(async (command: string) => (command === "get_bagans" ? [] : { categories: [category(1, "FESTIVAL PEMULA - KATA PUTRA", 4)], days: [], tatamis: [], festival_session: null }));
    await loadRosterData(9);
    expect(invoke.mock.calls.map(([command]) => command)).toEqual(["get_timetable_editor_data", "get_bagans"]);
  });
});
