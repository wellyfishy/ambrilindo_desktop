import type { AppMode } from "./types";

export interface AppConnectionState {
  mode: AppMode;
  hostUrl: string;
}

function getInitialMode(): AppMode {
  if (typeof window !== "undefined" && window.sessionStorage) {
    const saved = window.sessionStorage.getItem("ambrilindo_app_mode");
    if (saved === "client" || saved === "host" || saved === "solo") {
      return saved as AppMode;
    }
  }
  return "solo";
}

/**
 * A browser device (tablet, TV) that opened this page from the host itself, e.g.
 * http://192.168.1.5:8000/scoreboard: the host is wherever the page came from.
 * (Port 1420 is the Vite dev server, which has no API.)
 */
export function servedByHost(): boolean {
  return (
    typeof window !== "undefined" &&
    !(window as any).__TAURI_INTERNALS__ &&
    /^https?:$/.test(window.location.protocol) &&
    window.location.port !== "1420"
  );
}

function getInitialHostUrl(): string {
  // Never a saved address here: the portal page used to store http://127.0.0.1:8000,
  // which on a tablet is the tablet itself (every request failed, "menyambung ulang").
  if (servedByHost()) return window.location.origin;
  if (typeof window !== "undefined" && window.sessionStorage) {
    const saved = window.sessionStorage.getItem("ambrilindo_host_url");
    if (saved) return saved;
  }
  return "http://127.0.0.1:8000";
}

export const connectionState: AppConnectionState = $state({
  mode: getInitialMode(),
  hostUrl: getInitialHostUrl(),
});
