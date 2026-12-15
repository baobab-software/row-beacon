import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { WorkspaceData } from "../database/types";

export interface StartupStage {
  id: string;
  label: string;
  status: "active" | "complete" | string;
}

/** Initializes the backend and returns the first workspace snapshot. */
export function prepareLocalStorage() {
  return invoke<WorkspaceData>("initialize_application");
}

/**
 * Subscribe to the native startup stages emitted while local storage,
 * workspaces, adapters and credentials are prepared. Returns an unlisten
 * function so the splash screen can detach cleanly.
 */
export function onStartupStage(
  handler: (stage: StartupStage) => void,
): Promise<UnlistenFn> {
  return listen<StartupStage>("startup-stage", (event) =>
    handler(event.payload),
  );
}
