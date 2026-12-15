import { invoke } from "@tauri-apps/api/core";
import { databaseService } from "../database/service";

export async function prepareLocalStorage() {
  await invoke<void>("prepare_local_storage");
  return databaseService.load();
}
