import { invoke } from "./api_client";
import { readHostIp } from "./lastSession";
import type { NetworkInfo } from "./types";

/**
 * Lets other devices in, and gives the address for them: the one chosen in Pengaturan, unless that
 * network is gone today. Already running, it only gives the address.
 */
export async function startHost(): Promise<NetworkInfo> {
  const chosen = readHostIp();
  const addresses = chosen ? await invoke<{ ip: string }[]>("get_available_ips") : [];
  const selectedIp = addresses.some((a) => a.ip === chosen) ? chosen : null;
  return invoke<NetworkInfo>("start_arena_server", { selectedIp });
}
