import { invoke } from "./api_client";

/** The copy of the database, made from the top bar or from "Cadangan & Reset": one state for both. */
export const backup = $state<{ busy: "" | "here" | "elsewhere"; /** Last copy made since the app was opened. */ path: string }>({ busy: "", path: "" });

/** Copies the database beside the original. Throws when it fails. */
export async function backupNow(): Promise<string> {
  backup.path = await invoke<string>("backup_database");
  return backup.path;
}

/** `elsewhere`: Windows asks where, for example a flash disk. False: nothing was saved. */
export async function makeBackup(where: "here" | "elsewhere" = "here"): Promise<boolean> {
  if (backup.busy) return false;
  backup.busy = where;
  try {
    if (where === "here") return !!(await backupNow());
    const path = await invoke<string | null>("backup_database_to_file");
    if (path) backup.path = path;
    return !!path;
  } finally {
    backup.busy = "";
  }
}

export const fileName = (path: string) => path.split(/[\\/]/).pop() || path;
