/** Loads the Jadwal of an event the way the roster needs it (see prepareTimetable). */
import { invoke } from "$lib/api_client";
import { festivalAssignments, prepareTimetable } from "$lib/roster_adapter";
import { readRosterSettings } from "$lib/roster_settings";
import type { BaganItem, EnrichedTimetableDay, FestivalRosterData, TimetableEditorData } from "$lib/types";

export async function loadRosterData(eventId: number): Promise<TimetableEditorData> {
  const [data, bagans] = await Promise.all([
    invoke<TimetableEditorData>("get_timetable_editor_data", { eventId }),
    // without them the bouts are estimated from the entries
    invoke<BaganItem[]>("get_bagans", { eventId }).catch(() => [] as BaganItem[]),
  ]);
  const festival = data.festival_session ? await invoke<FestivalRosterData>("get_festival_roster_data", { eventId }).catch(() => null) : null;
  return prepareTimetable(data, bagans, festival, readRosterSettings(eventId));
}

/** The festival roster has its own tatami per class; after a save it follows Jadwal. */
export async function syncFestivalTatamis(eventId: number, days: EnrichedTimetableDay[]): Promise<boolean> {
  const festival = await invoke<FestivalRosterData>("get_festival_roster_data", { eventId });
  const assignments = festivalAssignments(days, festival);
  if (!assignments) return false;
  const pairings = Object.fromEntries(
    festival.sections.flatMap((s) => s.categories).map((c) => [String(c.id), c.matches.flatMap((m) => (m.ao ? [m.aka.id, m.ao.id] : [m.aka.id]))])
  );
  await invoke("save_festival_roster_state", { eventId, rosterState: { tatami_assignments: assignments, athlete_pairings: pairings } });
  return true;
}
