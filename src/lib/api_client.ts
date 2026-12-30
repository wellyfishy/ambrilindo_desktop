import { t } from "./i18n.svelte";
import { invoke as tauriInvoke } from "@tauri-apps/api/core";
import type { AppMode } from "./types";
import { connectionState, servedByHost, type AppConnectionState } from "./connectionState.svelte";

export { connectionState, type AppConnectionState };

export function setConnectionConfig(mode: AppMode, hostUrl?: string) {
  connectionState.mode = mode;
  if (servedByHost()) {
    // a page served by the host always talks to that host
    connectionState.hostUrl = window.location.origin;
  } else if (hostUrl) {
    let clean = hostUrl.trim().replace(/\/$/, "");
    if (!clean.startsWith("http://") && !clean.startsWith("https://")) {
      clean = "http://" + clean;
    }
    connectionState.hostUrl = clean;
  }
  if (typeof window !== "undefined" && window.sessionStorage) {
    window.sessionStorage.setItem("ambrilindo_app_mode", connectionState.mode);
    window.sessionStorage.setItem("ambrilindo_host_url", connectionState.hostUrl);
  }
}

export function getConnectionConfig(): AppConnectionState {
  return { ...connectionState };
}

function hasTauri(): boolean {
  return typeof window !== "undefined" && !!(window as any).__TAURI_INTERNALS__;
}

/** True for windows of the host/solo desktop app itself (not an operator tambahan). */
export function isHostUi(): boolean {
  return hasTauri() && !isClientMode();
}

/** Base URL of the Axum host this window should talk to over HTTP/WS. */
export function getHostBaseUrl(): string {
  const raw = connectionState.hostUrl?.trim();
  if (raw) return raw.replace(/\/$/, "");
  if (servedByHost()) return window.location.origin.replace(/\/$/, "");
  return "";
}

/**
 * Adds `hostUrl=` to an app path when this window is an operator tambahan, so a
 * window it opens keeps talking to the host instead of falling back to local mode.
 */
export function withHostParam(path: string): string {
  if (!isClientMode()) return path;
  const sep = path.includes("?") ? "&" : "?";
  return `${path}${sep}hostUrl=${encodeURIComponent(getHostBaseUrl())}`;
}

/**
 * Commands that act on this machine's own windows and monitors. They always run on
 * the local desktop app, even for an operator tambahan; the window they open is
 * told the host URL so it talks to the host.
 */
const LOCAL_WINDOW_COMMANDS = new Set([
  "open_control_panel_window",
  "open_festival_control_panel",
  "close_control_panel_window",
  "project_scoreboard",
  "close_scoreboard",
  "get_available_monitors",
  "get_running_scoreboards",
  "play_buzzer",
  // "Simpan PDF": the save dialog and Edge run on this computer, not on the host
  "choose_pdf_save_path",
  "export_html_to_pdf",
  "save_design_file",
]);

export function isClientMode(): boolean {
  if (connectionState.mode === "client") return true;
  if (typeof window !== "undefined" && !(window as any).__TAURI_INTERNALS__) return true;
  return false;
}

/** Commands that change which category plays on which day and tatami. */
const SCHEDULE_COMMANDS = new Set([
  "save_timetable_data",
  "reset_timetable",
  "add_timetable_day",
  "delete_timetable_day",
  "delete_tatami",
  "update_tatami_number",
  "reset_total_tournament",
]);

/**
 * Universal IPC & REST transport client. A command that changes the schedule tells this window at
 * once (`ambrilindo:timetable_updated`), whichever screen it came from; the host tells the others.
 */
export async function apiCall<T = any>(
  command: string,
  args: Record<string, any> = {}
): Promise<T> {
  const result = await send<T>(command, args);
  if (SCHEDULE_COMMANDS.has(command) && typeof window !== "undefined") {
    window.dispatchEvent(new CustomEvent("ambrilindo:timetable_updated"));
  }
  return result;
}

/**
 * In Solo / Host mode with Tauri available: invokes local Rust IPC commands.
 * In Client mode or browser mode: proxies requests over HTTP to Axum server at hostUrl.
 */
async function send<T = any>(
  command: string,
  args: Record<string, any> = {}
): Promise<T> {
  // Special handling for media URLs on client machines
  if (command === "get_media_data_url" && isClientMode()) {
    const rel = args?.relativePath || args?.relative_path || "";
    if (!rel) return null as T;
    if (rel.startsWith("/img/") || rel.startsWith("http://") || rel.startsWith("https://") || rel.startsWith("data:")) {
      return rel as T;
    }
    const clean = rel.replace(/^[/\\]+/, "");
    return `${connectionState.hostUrl}/media/${clean}` as T;
  }

  // If local Tauri IPC is active and not running as LAN client, invoke directly
  if (!isClientMode() && hasTauri()) {
    return await tauriInvoke<T>(command, args);
  }

  // Operator tambahan with the desktop app: window/monitor commands run locally.
  // Note: notify_match_running is deferred until ControlPanelView claims the tatami.
  if (hasTauri() && LOCAL_WINDOW_COMMANDS.has(command)) {
    return await tauriInvoke<T>(command, { ...args, hostUrl: getHostBaseUrl() });
  }

  return remoteCall<T>(command, args);
}

/** Reads the optional Venue PIN (from `?pin=` URL query or sessionStorage). */
export function getVenuePin(): string {
  if (typeof window === "undefined") return "";
  try {
    const params = new URLSearchParams(window.location.search);
    const fromUrl = params.get("pin")?.trim();
    if (fromUrl) {
      window.sessionStorage?.setItem("ambrilindo_venue_pin", fromUrl);
      return fromUrl;
    }
    return window.sessionStorage?.getItem("ambrilindo_venue_pin") || "";
  } catch {
    return "";
  }
}

export function setVenuePin(pin: string | null) {
  if (typeof window === "undefined" || !window.sessionStorage) return;
  if (pin && pin.trim()) {
    window.sessionStorage.setItem("ambrilindo_venue_pin", pin.trim());
  } else {
    window.sessionStorage.removeItem("ambrilindo_venue_pin");
  }
}

/** Appends `?pin=` or `&pin=` to a URL/path when a Venue PIN is active (or provided). */
export function withVenuePin(url: string, pinOverride?: string | null): string {
  const pin = (pinOverride !== undefined ? pinOverride : getVenuePin())?.trim() || "";
  if (!pin || /[?&]pin=/.test(url)) return url;
  return `${url}${url.includes("?") ? "&" : "?"}pin=${encodeURIComponent(pin)}`;
}

/**
 * Fetch wrapper for arena host REST endpoints (`/api/...`).
 * Resolves relative paths against `getHostBaseUrl()` and attaches `X-Venue-Pin`
 * automatically whenever a Venue PIN is active in URL query or sessionStorage.
 */
export async function venueFetch(pathOrUrl: string, init: RequestInit = {}): Promise<Response> {
  const url = /^https?:\/\//i.test(pathOrUrl)
    ? pathOrUrl
    : `${getHostBaseUrl()}${pathOrUrl.startsWith("/") ? "" : "/"}${pathOrUrl}`;
  const headers = new Headers(init.headers);
  const pin = getVenuePin();
  if (pin && !headers.has("X-Venue-Pin")) {
    headers.set("X-Venue-Pin", pin);
  }
  return fetch(url, { ...init, headers });
}

/** The host laptop is off, or this one is not on its Wi-Fi. */
const hostAway = () => t("Laptop utama tidak terhubung. Cek Wi-Fi dan laptop utamanya.", "The main laptop is not connected. Check the Wi-Fi and the main laptop.");

/** Calls the host's universal RPC dispatcher over HTTP with a 15-second timeout. */
async function remoteCall<T = any>(command: string, args: Record<string, any> = {}): Promise<T> {
  const base = getHostBaseUrl();
  const url = `${base}/api/command/${command}`;
  const ctrl = new AbortController();
  const timer = setTimeout(() => ctrl.abort(), 15000);
  const pin = getVenuePin();
  const headers: Record<string, string> = {
    "Content-Type": "application/json",
    Accept: "application/json",
  };
  if (pin) {
    headers["X-Venue-Pin"] = pin;
  }

  let res: Response;
  try {
    res = await fetch(url, {
      method: "POST",
      headers,
      body: JSON.stringify(args || {}),
      signal: ctrl.signal,
    });
  } catch (err: any) {
    if (err?.name === "AbortError") {
      throw new Error(t("Laptop utama terlalu lama menjawab. Coba lagi.", "The main laptop took too long to answer. Try again."));
    }
    // the browser only says "Failed to fetch"
    throw err instanceof TypeError ? new Error(hostAway()) : err;
  } finally {
    clearTimeout(timer);
  }

  if (!res.ok) {
    let errMsg = `HTTP ${res.status}: ${res.statusText}`;
    try {
      const errJson = await res.json();
      if (errJson.message) {
        errMsg = errJson.message;
      }
    } catch {}
    throw new Error(errMsg);
  }

  const json = await res.json();
  if (json.status === "error") {
    throw new Error(json.message || t("Laptop utama tidak bisa menjalankan ini.", "The main laptop cannot do this."));
  }

  return json.data as T;
}

/** Whether the host's API answers (operator tambahan: is the LAN host still there?). */
export async function isHostReachable(timeoutMs = 3000): Promise<boolean> {
  const ctrl = new AbortController();
  const timer = setTimeout(() => ctrl.abort(), timeoutMs);
  try {
    const res = await fetch(`${getHostBaseUrl()}/api/health`, { signal: ctrl.signal, cache: "no-store" });
    return res.ok;
  } catch {
    return false;
  } finally {
    clearTimeout(timer);
  }
}

// Export as both apiCall and invoke drop-in replacement
export { apiCall as invoke };
