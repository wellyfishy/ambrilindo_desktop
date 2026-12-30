import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { reason } from "../eventData.svelte";
import { setLanguage } from "../i18n.svelte";
import { errorText, isLicenseError } from "../license.svelte";
import { isPanelConflict, panelConflictText } from "../refereeSeats";
import { reasonText, troubleOf } from "../sync_words";

beforeEach(() => setLanguage("en"));
afterEach(() => setLanguage("id"));

describe("errors in English", () => {
  it("are recognised by what the main program said, not by what is shown", () => {
    const locked = "Modul Drawing terkunci: belum ada lisensi. Buka menu Lisensi untuk aktivasi.";
    expect(isLicenseError(locked)).toBe(true);
    expect(isLicenseError({ message: locked })).toBe(true);
    expect(errorText(locked)).toBe("Module Drawing is locked: no licence yet. Open Licence to activate one.");

    const conflict = "KONFLIK_PANEL: Panel partai ini baru saja diubah dari perangkat lain. Data terbaru sudah dimuat, silakan ulangi perubahan.";
    expect(isPanelConflict(conflict)).toBe(true);
    expect(panelConflictText(conflict)).toMatch(/^The referees of this bout were just changed/);

    expect(troubleOf("Gagal menghubungkan ke server web: error sending request")).toBe("offline");
    expect(reasonText("HTTP 404: Partai tidak ditemukan")).not.toMatch(/Partai/);
    expect(reason("Perintah destruktif massal hanya bisa dijalankan langsung dari laptop Host / Solo.")).toBe("This can only be done on the main laptop.");
  });
});

describe("the language in the address of a QR code", () => {
  it("does not undo what is chosen on the phone", async () => {
    const saved = new Map<string, string>();
    const address = { href: "http://192.168.1.5:8000/?tatami=2&lang=en", get search() { return new URL(this.href).search; } };
    vi.stubGlobal("location", address);
    vi.stubGlobal("localStorage", { getItem: (k: string) => saved.get(k) ?? null, setItem: (k: string, v: string) => saved.set(k, v) });
    vi.stubGlobal("history", { state: null, replaceState: (_: unknown, __: string, url: URL) => (address.href = String(url)) });
    const load = async () => (vi.resetModules(), await import("../i18n.svelte"));

    const phone = await load();
    expect(phone.language()).toBe("en");
    phone.setLanguage("id");
    expect(address.search).toBe("?tatami=2");
    expect((await load()).language()).toBe("id");
    vi.unstubAllGlobals();
  });
});
