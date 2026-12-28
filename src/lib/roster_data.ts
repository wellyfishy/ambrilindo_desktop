/** Loads the Jadwal of an event the way the roster needs it (see prepareTimetable). */
import { invoke } from "$lib/api_client";
import { parseTimeToMinutes } from "$lib/auto_schedule";
import { festivalAssignments, prepareTimetable, scheduleSlots, type FestivalSlot } from "$lib/roster_adapter";
import { readRosterSettings } from "$lib/roster_settings";
import { readStartTime } from "$lib/timetable_helpers";
import type { BaganItem, EnrichedTimetableDay, FestivalRosterData, TimetableEditorData } from "$lib/types";

/** `known`: the festival roster, when the caller has just read it. */
export async function loadRosterData(eventId: number, known?: FestivalRosterData): Promise<TimetableEditorData> {
  const [data, bagans] = await Promise.all([
    invoke<TimetableEditorData>("get_timetable_editor_data", { eventId }),
    // without them the bouts are estimated from the entries
    invoke<BaganItem[]>("get_bagans", { eventId }).catch(() => [] as BaganItem[]),
  ]);
  const festival = data.festival_session ? (known ?? (await invoke<FestivalRosterData>("get_festival_roster_data", { eventId }).catch(() => null))) : null;
  return prepareTimetable(data, bagans, festival, readRosterSettings(eventId));
}

/** Tatami and order of the festival classes are those of Jadwal; true when the roster was changed for it. */
export async function syncFestivalTatamis(eventId: number, days: EnrichedTimetableDay[], known?: FestivalRosterData): Promise<boolean> {
  const festival = known ?? (await invoke<FestivalRosterData>("get_festival_roster_data", { eventId }));
  const assignments = festivalAssignments(days, festival);
  if (!assignments) return false;
  const pairings = Object.fromEntries(
    festival.sections.flatMap((s) => s.categories).map((c) => [String(c.id), c.matches.flatMap((m) => (m.ao ? [m.aka.id, m.ao.id] : [m.aka.id]))])
  );
  await invoke("save_festival_roster_state", { eventId, rosterState: { tatami_assignments: assignments, athlete_pairings: pairings, manual_order: true } });
  return true;
}

/** The festival roster in step with Jadwal, and when every class plays. Without Jadwal the roster is as it was. */
export async function followSchedule(eventId: number, festival: FestivalRosterData): Promise<{ roster: FestivalRosterData; slots: Map<number, FestivalSlot> }> {
  const { days, tatamis } = await loadRosterData(eventId, festival);
  const all = scheduleSlots(days, tatamis, parseTimeToMinutes(readStartTime(eventId)));
  const ids = new Set(festival.sections.flatMap((s) => s.categories).map((c) => c.id));
  const slots = new Map([...all].filter(([id]) => ids.has(id)));
  if (slots.size === 0 || !(await syncFestivalTatamis(eventId, days, festival))) return { roster: festival, slots };
  return { roster: await invoke<FestivalRosterData>("get_festival_roster_data", { eventId }), slots };
}
