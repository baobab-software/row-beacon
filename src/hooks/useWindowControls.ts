import { isTauri } from "@tauri-apps/api/core";
import { useCallback, useEffect, useState } from "react";
import {
  closeCurrentWindow,
  isCurrentWindowMaximized,
  minimizeCurrentWindow,
  onCurrentWindowResized,
  startCurrentWindowDragging,
  toggleCurrentWindowMaximize,
} from "../lib/tauri/window";

export function useWindowControls() {
  const available = isTauri();
  const [maximized, setMaximized] = useState(false);
  const [error, setError] = useState<string>();

  const reportFailure = useCallback((message: string, failure: unknown) => {
    console.error(message, failure);
    setError(message);
  }, []);

  useEffect(() => {
    if (!available) return;

    let active = true;
    let unlisten: (() => void) | undefined;

    const syncMaximized = async () => {
      try {
        const nextMaximized = await isCurrentWindowMaximized();
        if (active) setMaximized(nextMaximized);
      } catch (failure) {
        if (active)
          reportFailure("Could not read the maximized window state.", failure);
      }
    };

    void syncMaximized();
    void onCurrentWindowResized(() => {
      void syncMaximized();
    })
      .then((stopListening) => {
        if (active) unlisten = stopListening;
        else stopListening();
      })
      .catch((failure: unknown) => {
        if (active)
          reportFailure("Could not listen for window changes.", failure);
      });

    return () => {
      active = false;
      unlisten?.();
    };
  }, [available, reportFailure]);

  const minimize = useCallback(async () => {
    if (!available) return;
    try {
      await minimizeCurrentWindow();
      setError(undefined);
    } catch (failure) {
      reportFailure("Could not minimize the application window.", failure);
    }
  }, [available, reportFailure]);

  const toggleMaximize = useCallback(async () => {
    if (!available) return;
    try {
      await toggleCurrentWindowMaximize();
      const nextMaximized = await isCurrentWindowMaximized();
      setMaximized(nextMaximized);
      setError(undefined);
    } catch (failure) {
      reportFailure(
        "Could not maximize or restore the application window.",
        failure,
      );
    }
  }, [available, reportFailure]);

  const close = useCallback(async () => {
    if (!available) return;
    try {
      await closeCurrentWindow();
      setError(undefined);
    } catch (failure) {
      reportFailure("Could not close the application window.", failure);
    }
  }, [available, reportFailure]);

  const startDragging = useCallback(async () => {
    if (!available) return;
    try {
      await startCurrentWindowDragging();
    } catch (failure) {
      reportFailure("Could not move the application window.", failure);
    }
  }, [available, reportFailure]);

  return {
    available,
    maximized,
    error,
    minimize,
    toggleMaximize,
    close,
    startDragging,
  };
}
