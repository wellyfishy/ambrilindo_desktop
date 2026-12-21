import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { venueFetch, withVenuePin, setVenuePin, getVenuePin, setConnectionConfig } from "../api_client";

describe("venueFetch & Venue PIN helpers", () => {
  const originalWindow = globalThis.window;
  const originalFetch = globalThis.fetch;

  beforeEach(() => {
    const store = new Map<string, string>();
    (globalThis as any).window = {
      location: {
        origin: "http://192.168.1.50:8000",
        protocol: "http:",
        port: "8000",
        search: "",
      },
      sessionStorage: {
        getItem: (k: string) => store.get(k) ?? null,
        setItem: (k: string, v: string) => store.set(k, v),
        removeItem: (k: string) => store.delete(k),
      },
    };
    setConnectionConfig("client", "http://192.168.1.50:8000");
    setVenuePin(null);
  });

  afterEach(() => {
    (globalThis as any).window = originalWindow;
    globalThis.fetch = originalFetch;
    vi.restoreAllMocks();
  });

  it("resolves relative paths against host base URL and omits X-Venue-Pin when unset", async () => {
    const mockFetch = vi.fn().mockResolvedValue(new Response(JSON.stringify({ ok: true }), { status: 200 }));
    globalThis.fetch = mockFetch as any;

    await venueFetch("/api/events", { cache: "no-store" });

    expect(mockFetch).toHaveBeenCalledTimes(1);
    const [calledUrl, calledInit] = mockFetch.mock.calls[0];
    expect(calledUrl).toBe("http://192.168.1.50:8000/api/events");
    expect((calledInit.headers as Headers).has("X-Venue-Pin")).toBe(false);
  });

  it("attaches X-Venue-Pin header when Venue PIN is stored in sessionStorage", async () => {
    setVenuePin("654321");
    expect(getVenuePin()).toBe("654321");

    const mockFetch = vi.fn().mockResolvedValue(new Response(JSON.stringify({ ok: true }), { status: 200 }));
    globalThis.fetch = mockFetch as any;

    await venueFetch("/api/tatamis/17", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: "{}",
    });

    const [calledUrl, calledInit] = mockFetch.mock.calls[0];
    expect(calledUrl).toBe("http://192.168.1.50:8000/api/tatamis/17");
    const headers = calledInit.headers as Headers;
    expect(headers.get("X-Venue-Pin")).toBe("654321");
    expect(headers.get("Content-Type")).toBe("application/json");
  });

  it("appends ?pin= or &pin= cleanly without duplicating existing pin param", () => {
    expect(withVenuePin("http://192.168.1.50:8000/jury/1/", "123456")).toBe(
      "http://192.168.1.50:8000/jury/1/?pin=123456"
    );
    expect(withVenuePin("http://192.168.1.50:8000/control-panel?tatami=1", "123456")).toBe(
      "http://192.168.1.50:8000/control-panel?tatami=1&pin=123456"
    );
    expect(withVenuePin("http://192.168.1.50:8000/jury/1/?pin=999999", "123456")).toBe(
      "http://192.168.1.50:8000/jury/1/?pin=999999"
    );
    expect(withVenuePin("http://192.168.1.50:8000/jury/1/", null)).toBe(
      "http://192.168.1.50:8000/jury/1/"
    );
  });
});
