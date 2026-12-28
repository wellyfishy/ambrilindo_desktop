import { getConnectionConfig, withVenuePin } from "./api_client";

/**
 * Calls back when contingents or perguruan change, here or on another laptop. Without `type`:
 * any change of the event's master data made on this laptop.
 */
export function onMasterData(type: "contingent_updated" | "perguruan_updated" | null, cb: () => void): () => void {
  let stopped = false;
  let unlisten: (() => void) | null = null;
  let socket: WebSocket | null = null;

  if (typeof window !== "undefined" && "__TAURI_INTERNALS__" in window) {
    import("@tauri-apps/api/event")
      .then(({ listen }) => listen<{ type?: string } | null>("master_data_updated", (e) => (!type || !e.payload?.type || e.payload.type === type) && cb()))
      .then((stop) => (stopped ? stop() : (unlisten = stop)))
      .catch((err) => console.warn("master_data_updated:", err));
  }
  if (type) {
    try {
      const { hostUrl } = getConnectionConfig();
      const host = hostUrl.replace(/^http/, "ws").replace(/\/$/, "");
      socket = new WebSocket(withVenuePin(`${host}/ws/master-data/0`));
      socket.onmessage = (e) => {
        try {
          if (JSON.parse(e.data).type === type) cb();
        } catch {
          // Not one of ours.
        }
      };
    } catch (err) {
      console.warn("ws/master-data:", err);
    }
  }
  return () => {
    stopped = true;
    unlisten?.();
    socket?.close();
  };
}
