import { describe, expect, it } from "vitest";
import { hostIpOf, hostUrlFrom, lastHostEvent, type LastSession } from "../lastSession";
import type { DatabaseSummary } from "../types";

const db = {
  db_path: "\\\\?\\D:\\data\\db.sqlite3",
  media_path: "",
  events: [
    { id: 17, nama_event: "Terbaru" },
    { id: 9, nama_event: "Porprov" },
  ],
} as unknown as DatabaseSummary;
const session = (over: Partial<LastSession> = {}): LastSession => ({
  mode: "host", eventId: 9, eventName: "Porprov", dbPath: "D:/data/db.sqlite3", at: 1, ...over,
});

describe("lastHostEvent", () => {
  it("returns the event last used, not the newest one", () => {
    expect(lastHostEvent(session(), db)?.nama_event).toBe("Porprov");
  });
  it("ignores a deleted event, another database, a joined laptop and old sessions", () => {
    expect(lastHostEvent(session({ eventId: 3 }), db)).toBeNull();
    expect(lastHostEvent(session({ dbPath: "D:/lain/db.sqlite3" }), db)).toBeNull();
    expect(lastHostEvent(session({ mode: "client" }), db)).toBeNull();
    expect(lastHostEvent(session({ eventId: undefined }), db)).toBeNull();
    expect(lastHostEvent(session(), null)).toBeNull();
  });
});

describe("hostUrlFrom", () => {
  it("accepts an address the way people type it", () => {
    for (const typed of ["192.168.1.5", " 192.168.1.5:8000 ", "http://192.168.1.5:8000/", "http://192.168.1.5"]) {
      expect(hostUrlFrom(typed)).toBe("http://192.168.1.5:8000");
    }
    expect(hostUrlFrom("  ")).toBe("");
    expect(hostIpOf("http://192.168.1.5:8000")).toBe("192.168.1.5");
  });
});
