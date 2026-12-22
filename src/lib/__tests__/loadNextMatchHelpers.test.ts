import { describe, expect, it } from "vitest";
import {
  buildOtherBaganScanCandidates,
  isBaganCompleted,
  rotateTatamiBaganOrder,
  sortOtherBagansByTatamiOrder,
} from "$lib/loadNextMatchHelpers";
import type { BaganItem } from "$lib/types";

function makeBagan(id: number, overrides: Partial<BaganItem> = {}): BaganItem {
  return {
    id,
    event_id: 1,
    nama_bagan: `Bagan ${id}`,
    nomor_tanding_id: id,
    tipe_tanding: "2",
    juara_1_id: null,
    juara_2_id: null,
    juara_3a_id: null,
    juara_3b_id: null,
    peringkat_5_id: null,
    peringkat_6_id: null,
    peringkat_7_id: null,
    peringkat_8_id: null,
    round_robin: false,
    pool: 1,
    kode: String(id).padStart(3, "0"),
    is_bob: false,
    has_vr: false,
    total_matches: 4,
    finished_matches: 0,
    ...overrides,
  };
}

describe("loadNextMatchHelpers", () => {
  it("detects completed bagans accurately", () => {
    expect(isBaganCompleted({ total_matches: 4, finished_matches: 4 })).toBe(true);
    expect(isBaganCompleted({ total_matches: 4, finished_matches: 3 })).toBe(false);
    expect(isBaganCompleted({ total_matches: 0, finished_matches: 0 })).toBe(false);
    expect(isBaganCompleted({ total_matches: undefined, finished_matches: undefined })).toBe(false);
  });

  it("rotates tatami schedule order starting right after current bagan", () => {
    expect(rotateTatamiBaganOrder([10, 20, 30, 40], 20)).toEqual([30, 40, 10]);
    expect(rotateTatamiBaganOrder([10, 20, 30], 99)).toEqual([10, 20, 30]);
  });

  it("sorts Bagan Lain by rotated tatami schedule order and puts unfinished before completed", () => {
    const bagans = [
      makeBagan(1, { finished_matches: 4, total_matches: 4 }), // completed, unscheduled
      makeBagan(2, { finished_matches: 0, total_matches: 4 }), // unscheduled unfinished
      makeBagan(3, { finished_matches: 1, total_matches: 4 }), // scheduled #2 after current
      makeBagan(4, { finished_matches: 0, total_matches: 4 }), // scheduled #1 after current
      makeBagan(5, { finished_matches: 2, total_matches: 4 }), // scheduled before current
    ];
    // Current bagan = 99? Suppose schedule is [5, 9, 4, 3] and current = 9
    const sorted = sortOtherBagansByTatamiOrder(bagans, [5, 9, 4, 3], 9);
    expect(sorted.map((b) => b.id)).toEqual([4, 3, 5, 2, 1]);
  });

  it("skips completed bagans when scanning candidates while keeping projected final target first", () => {
    const all = [
      makeBagan(10, { total_matches: 4, finished_matches: 4 }), // current
      makeBagan(20, { total_matches: 4, finished_matches: 4 }), // completed on schedule -> SKIP
      makeBagan(30, { total_matches: 4, finished_matches: 1 }), // next unfinished on schedule
      makeBagan(40, { total_matches: 1, finished_matches: 0 }), // projected final target
      makeBagan(50, { total_matches: 3, finished_matches: 3 }), // completed off-schedule -> SKIP
      makeBagan(60, { total_matches: 3, finished_matches: 0 }), // unfinished off-schedule
    ];
    const candidates = buildOtherBaganScanCandidates(all, [10, 20, 30], 10, 40, () => false);
    expect(candidates.map((b) => b.id)).toEqual([40, 30, 60]);
  });
});
