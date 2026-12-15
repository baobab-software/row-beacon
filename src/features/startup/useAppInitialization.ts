import { useEffect, useState } from "react";
import type { WorkspaceData } from "../database/types";
import {
  onStartupStage,
  prepareLocalStorage,
  type StartupStage,
} from "./initialization.service";

export type InitializationState = (
  | { status: "loading"; stage: "launch" | "local-storage" | "workspace" }
  | { status: "error"; stage: "local-storage" }
  | { status: "ready"; stage: "workspace"; data: WorkspaceData }
) & { message: string };

export function useAppInitialization() {
  const [initialization, setInitialization] = useState<InitializationState>({
    status: "loading",
    stage: "launch",
    message: "Starting RowBeacon…",
  });
  const [attempt, setAttempt] = useState(0);

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;

    async function initialize() {
      setInitialization({
        status: "loading",
        stage: "local-storage",
        message: "Preparing local storage…",
      });

      try {
        unlisten = await onStartupStage((stage: StartupStage) => {
          if (!active || stage.status !== "active") return;
          setInitialization((current) =>
            current.status === "loading"
              ? { ...current, message: `${stage.label}…` }
              : current,
          );
        });
      } catch {
        // Stage events are a progressive enhancement; initialization still
        // works if the event bridge is unavailable.
      }

      let data: WorkspaceData;
      try {
        data = await prepareLocalStorage();
      } catch {
        if (active) {
          setInitialization({
            status: "error",
            stage: "local-storage",
            message:
              "Couldn’t prepare local storage. Check the application data directory and retry.",
          });
        }
        return;
      }

      if (!active) return;
      setInitialization({
        status: "ready",
        stage: "workspace",
        message: "Workspace ready",
        data,
      });
    }

    // Let the webview paint the splash before invoking the native command.
    let frame = requestAnimationFrame(() => {
      frame = requestAnimationFrame(initialize);
    });

    return () => {
      active = false;
      cancelAnimationFrame(frame);
      unlisten?.();
    };
  }, [attempt]);

  function retry() {
    setAttempt((previous) => previous + 1);
  }

  return { initialization, retry };
}
