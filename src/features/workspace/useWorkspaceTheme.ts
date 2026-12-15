import { useState, useSyncExternalStore } from "react";

export type WorkspaceTheme = "dark" | "light";
export type WorkspaceThemePreference = WorkspaceTheme | "system";
const storageKey = "rowbeacon.workspace.theme";
const systemQuery = "(prefers-color-scheme: dark)";

function readTheme(): WorkspaceThemePreference {
  try {
    const saved = localStorage.getItem(storageKey);
    return saved === "light" || saved === "system" ? saved : "dark";
  } catch {
    return "dark";
  }
}

function subscribeToSystemTheme(onChange: () => void) {
  const query = window.matchMedia(systemQuery);
  query.addEventListener("change", onChange);
  return () => query.removeEventListener("change", onChange);
}

function getSystemTheme(): WorkspaceTheme {
  return window.matchMedia(systemQuery).matches ? "dark" : "light";
}

export function useWorkspaceTheme() {
  const [themePreference, setPreference] = useState(readTheme);
  const systemTheme = useSyncExternalStore(
    subscribeToSystemTheme,
    getSystemTheme,
  );
  const theme = themePreference === "system" ? systemTheme : themePreference;

  function setTheme(next: WorkspaceThemePreference) {
    setPreference(next);
    try {
      localStorage.setItem(storageKey, next);
    } catch {
      // The theme remains usable when the webview cannot persist preferences.
    }
  }

  return {
    theme,
    themePreference,
    setTheme,
    toggleTheme: () => setTheme(theme === "dark" ? "light" : "dark"),
  };
}
