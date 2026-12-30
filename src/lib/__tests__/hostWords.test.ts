import { afterEach, describe, expect, it } from "vitest";
import { eventStatus } from "../eventStatus";
import { hostWords } from "../host_words";
import messages from "../lang/host.en.json";
import { LANGUAGE_LABEL, LANGUAGES, language, setLanguage, t } from "../i18n.svelte";
import type { EventOverview } from "../types";

afterEach(() => setLanguage("id"));

describe("language", () => {
  it("starts in Indonesian and changes at once", () => {
    expect(language()).toBe("id");
    expect(t("Batal")).toBe("Batal");
    setLanguage("en");
    expect(t("Batal")).toBe("Cancel");
    expect(eventStatus({ total_matches: 1200, finished_matches: 4 } as EventOverview)).toBe("4 of 1,200 bouts");
  });
  it("names the languages in English, whatever is chosen", () => {
    for (const lang of ["id", "en"] as const) {
      setLanguage(lang);
      expect([LANGUAGE_LABEL, ...LANGUAGES.map((l) => l.label)]).toEqual(["Language", "Indonesian", "English"]);
    }
  });
});

describe("hostWords", () => {
  it("knows messages that the main program really says", () => {
    const files = import.meta.glob<string>("../../../src-tauri/src/*.rs", { query: "?raw", import: "default", eager: true });
    const pages = import.meta.glob<string>(["../bracket_layout.ts", "../components/ControlPanelView.svelte"], { query: "?raw", import: "default", eager: true }); // names the scoring panel sends
    const said = [...Object.values(files), ...Object.values(pages)].join("\n").replace(/\\\r?\n\s*/g, "").replaceAll('\\"', '"').replace(/\{[\w:?]*\}/g, "{}").replace(/ {2,}/g, " ");
    // written by the licence server (backend/views/license_api.py), or put together from two pieces
    const elsewhere = /^(Format data|Key |Lisensi ini sudah dicabut|Lisensi sudah expired|Server lisensi belum|Terlalu banyak|Komputer ini tidak lagi|HTTP \{\}: |Modul |Berhasil menarik|\{\} \{\} antrean)/;
    const gone = Object.keys(messages).filter((id) => !elsewhere.test(id) && !said.includes(id));
    expect(gone).toEqual([]);
  });
  it("translates what is inside a message, and keeps the detail of a failure", () => {
    setLanguage("en");
    expect(hostWords("Penghapusan di web belum selesai, jadi event ini belum dihapus. Web tidak bisa dihubungi. Periksa internet, lalu coba lagi.")).toBe("Deleting on the website is not finished, so this event is not deleted. The website cannot be reached. Check the internet and try again.");
    expect(hostWords("Modul Drawing terkunci: belum ada lisensi. Buka menu Lisensi untuk aktivasi.")).toBe("Module Drawing is locked: no licence yet. Open Licence to activate one.");
    expect(hostWords("Gagal memuat revisi: disk I/O error")).toBe("This did not work: disk I/O error");
  });
  it("keeps what differs, and leaves unknown messages alone", () => {
    const full = "Key ini sudah dipakai di 2 dari 3 komputer. Lepas lisensi dari komputer lain atau hubungi Ambrilindo.";
    expect(hostWords(full)).toBe(full);
    setLanguage("en");
    expect(hostWords(full)).toBe("This licence is already used on 2 of 3 computers. Release it from another computer or contact Ambrilindo.");
    expect(hostWords("Sesuatu yang lain")).toBe("Sesuatu yang lain");
  });
});
