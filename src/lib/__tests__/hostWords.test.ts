import { afterEach, describe, expect, it } from "vitest";
import rust from "../../../src-tauri/src/license.rs?raw";
import { eventStatus } from "../eventStatus";
import { hostWords, LICENSE_RS } from "../host_words";
import { LANGUAGE_LABEL, LANGUAGES, language, setLanguage, t } from "../i18n.svelte";
import type { EventOverview } from "../types";

afterEach(() => setLanguage("id"));

describe("language", () => {
  it("starts in Indonesian and changes at once", () => {
    expect(language()).toBe("id");
    expect(t("Batal", "Cancel")).toBe("Batal");
    setLanguage("en");
    expect(t("Batal", "Cancel")).toBe("Cancel");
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
  it("knows messages that license.rs really says", () => {
    const said = rust.replace(/\{\w*\}/g, "{}");
    for (const [id] of LICENSE_RS) expect(said, id).toContain(`"${id}"`);
  });
  it("keeps what differs, and leaves unknown messages alone", () => {
    const full = "Key ini sudah dipakai di 2 dari 3 komputer. Lepas lisensi dari komputer lain atau hubungi Ambrilindo.";
    expect(hostWords(full)).toBe(full);
    setLanguage("en");
    expect(hostWords(full)).toBe("This licence is already used on 2 of 3 computers. Release it from another computer or contact Ambrilindo.");
    expect(hostWords("Sesuatu yang lain")).toBe("Sesuatu yang lain");
  });
});
