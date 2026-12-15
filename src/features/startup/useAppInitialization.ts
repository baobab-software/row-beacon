import { useEffect, useState } from "react";
import type { WorkspaceData } from "../database/types";
import { prepareLocalStorage } from "./initialization.service";

const MINIMUM_SPLASH_DURATION_MS = 3_000;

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
    let readyTimer: number | undefined;

    function showWorkspace(data: WorkspaceData) {
      setInitialization({
        status: "ready",
        stage: "workspace",
        message: "Workspace ready",
        data,
      });
    }

    async function initialize() {
      const startedAt = performance.now();
      setInitialization({
        status: "loading",
        stage: "local-storage",
        message: "Preparing local storage…",
      });

      let data: WorkspaceData;
      try {
        data = await prepareLocalStorage();
      } catch {
        if (active) {
          setInitialization({
            status: "error",
            stage: "local-storage",
            message: "Couldn’t prepare local storage.",
          });
        }
        return;
      }

      if (!active) return;

      const remaining =
        MINIMUM_SPLASH_DURATION_MS - (performance.now() - startedAt);
      if (remaining <= 0) {
        showWorkspace(data);
        return;
      }

      setInitialization({
        status: "loading",
        stage: "workspace",
        message: "Opening workspace…",
      });
      readyTimer = window.setTimeout(() => showWorkspace(data), remaining);
    }

    // Let the webview paint the splash before invoking the native command.
    let frame = requestAnimationFrame(() => {
      frame = requestAnimationFrame(initialize);
    });

    return () => {
      active = false;
      cancelAnimationFrame(frame);
      window.clearTimeout(readyTimer);
    };
  }, [attempt]);

  function retry() {
    setAttempt((previous) => previous + 1);
  }

  return { initialization, retry };
}
