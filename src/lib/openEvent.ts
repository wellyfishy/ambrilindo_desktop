/** Which event a phone or tablet starts with when its link names none. */
export interface ListedEvent {
  id: number;
  nama_event?: string | null;
  /** Open on the main laptop right now. */
  is_open?: boolean;
}

/** The one open on the main laptop; when none is, the newest. */
export function openEvent<T extends ListedEvent>(events: readonly T[]): T | null {
  return events.find((e) => e.is_open) ?? events.reduce<T | null>((a, e) => (a && a.id > e.id ? a : e), null);
}
