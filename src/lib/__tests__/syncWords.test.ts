import { describe, expect, it } from "vitest";
import { missedLabel, reasonText, rowDetail, rowState, rowTitle, stamp, syncStatus, troubleOf, type SyncNow } from "../sync_words";
import type { SyncQueueEntry } from "../types";

const calm: SyncNow = { auth: "license", blocked: null, linked: true, live: true, auto: true, waiting: 0, held: null, missed: { results: 0, categories: 0 }, sent: true };
const at = (change: Partial<SyncNow>) => {
  const { tone, title, detail, action } = syncStatus({ ...calm, ...change });
  return [tone, title, detail, action];
};
const missed = { results: 3, categories: 1 };

describe("where the event stands with the web", () => {
  it("says one thing and offers one button", () => {
    expect(at({})).toEqual(["good", "Semua sudah terkirim", "", undefined]);
    expect(at({ sent: false })).toEqual(["good", "Siap mengirim skor ke web", "", undefined]);
    expect(at({ waiting: 4 })).toEqual(["busy", "Mengirim 4 data", "", undefined]);
    expect(at({ missed })).toEqual(["warn", "3 hasil dan bagan 1 nomor tanding belum ada di web", "", "missed"]);
    expect(at({ live: false })).toEqual(["off", "Skor belum dikirim ke web", "", "live"]);
    expect(at({ live: false, missed })).toEqual(["warn", "3 hasil dan bagan 1 nomor tanding belum ada di web", "", "live"]);
    // rows of an event with live sync off are never sent, so "Kirim sekarang" would do nothing
    expect(at({ live: false, waiting: 2 })).toEqual(["warn", "2 data belum terkirim", "", "live"]);
    expect(at({ auto: false })).toEqual(["warn", "Kirim otomatis sedang mati", "", "auto"]);
    expect(at({ auto: false, waiting: 2 })).toEqual(["warn", "2 data menunggu dikirim", "", "retry"]);
  });

  it("what stands in the way comes first", () => {
    const all = { live: false, auto: false, waiting: 5, held: "HTTP 404: x", missed, blocked: "HTTP 403: dicabut" };
    expect(at({ ...all, linked: false, auth: "none" })).toEqual(["warn", "Butuh lisensi aktif untuk mengirim ke web", "5 data menunggu, tetap tersimpan", "license"]);
    expect(at({ ...all, linked: false })[3]).toBe("link");
    expect(at(all)).toEqual(["bad", "Web menolak laptop ini", "HTTP 403: dicabut", "retry"]);
    expect(at({ ...all, blocked: null })[3]).toBe("live");
    expect(at({ ...all, blocked: null, live: true })).toEqual(["bad", "Partai ini belum ada di web", "5 data menunggu", "bagan"]);
  });

  it("a held row tells why", () => {
    expect(at({ waiting: 5, held: "error sending request for url (https://www.ambrilindo.com/api/result/)" })).toEqual(["warn", "Tidak tersambung ke web", "5 data menunggu", "retry"]);
    expect(at({ waiting: 1, held: "Server web mengembalikan status HTTP 502 Bad Gateway" })).toEqual(["warn", "Web sedang sibuk atau bermasalah", "1 data menunggu", "retry"]);
    // unknown: the raw text stays in view
    expect(at({ waiting: 1, held: "HTTP 400: skor kosong" })).toEqual(["bad", "Web menolak satu data", "HTTP 400: skor kosong • 1 data menunggu", "retry"]);
  });
});

describe("words of the list", () => {
  const row = (o: Partial<SyncQueueEntry>) => ({ endpoint: "api/result/", payload: "{}", ring: null, round: null, urutan: null, score: null, winner: null, ...o }) as SyncQueueEntry;

  it("reads errors", () => {
    expect(["HTTP 404: a", "HTTP 403: b", "HTTP 503: c", "HTTP 429: d", "Koneksi timeout setelah 3.5 detik", "HTTP 400: e", "", null].map(troubleOf)).toEqual(["missing", "refused", "busy", "busy", "offline", "other", "other", "other"]);
    // an address with a port is no status
    expect(troubleOf("error sending request for url (http://127.0.0.1:8001/api/result/)")).toBe("offline");
    expect(reasonText("HTTP 400: skor kosong")).toBe("HTTP 400: skor kosong");
    expect(reasonText(null)).toBe("Web menolak data ini");
  });

  it("names every message the app sends", () => {
    expect(["api/result/", "api/final-result/", "api/reopen/", "api/status/", "api/sync/tatami-status/", "api/sync/push-bagan/", "api/baru/"].map((endpoint) => rowTitle({ endpoint, payload: "{}" }))).toEqual([
      "Hasil partai", "Juara", "Partai dibuka lagi", "Partai dimulai", "Tatami live", "Bagan", "api/baru/",
    ]);
    expect(rowTitle({ endpoint: "api/sync/push-bagan/", payload: '{"prune_categories":["A"]}' })).toBe("Bagan dihapus");
    expect(rowDetail(row({ ring: 2, round: 1, urutan: 3, score: "5 - 2", winner: "Aka (Merah)" }))).toBe("Tatami 2 • Babak 1 partai 3 • 5 - 2 • AKA menang");
    expect(rowDetail(row({}))).toBe("");
  });

  it("a row being tried again still counts as stuck", () => {
    expect(["synced", "superseded", "abandoned", "pending"].map((s) => rowState(s, null).key)).toEqual(["sent", "sent", "refused", "waiting"]);
    expect(rowState("processing", "HTTP 502").key).toBe("stuck");
    expect([rowState("synced", "HTTP 400").label, rowState("superseded", "HTTP 400").label]).toEqual(["Dilewati", "Terkirim sekaligus"]);
    expect(missedLabel({ results: 0, categories: 2 })).toBe("bagan 2 nomor tanding");
  });

  it("shows database times (UTC) as local time", () => {
    const now = new Date("2026-12-28T10:00:00Z");
    const local = (iso: string) => new Date(iso).toLocaleTimeString("id-ID", { hour: "2-digit", minute: "2-digit" });
    expect(stamp("2026-12-28 09:30:00.123", now)).toBe(local("2026-12-28T09:30:00Z"));
    expect(stamp("2026-12-28 09:30:00", now)).toBe(local("2026-12-28T09:30:00Z"));
    expect(stamp("2026-12-01 09:30:00", now)).toMatch(/^1 Des /);
    expect([stamp(null), stamp("x")]).toEqual(["", ""]);
  });
});
