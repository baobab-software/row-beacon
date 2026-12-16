import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";

const storageKey = "rowbeacon.settings.preferences";
type Preference = string | boolean | number;

function readPreferences(): Record<string, unknown> {
  try {
    const stored: unknown = JSON.parse(
      localStorage.getItem(storageKey) ?? "{}",
    );
    if (stored && typeof stored === "object" && !Array.isArray(stored))
      return stored as Record<string, unknown>;
  } catch {
    // Use defaults when preferences are unavailable.
  }
  return {};
}

export function useSettingsPreferences() {
  const [values, setValues] = useState(readPreferences);
  const pending = useRef(Promise.resolve());
  const revision = useRef(0);

  useEffect(() => {
    let live = true;
    void invoke<Record<string, Preference> | null>(
      "application_preferences",
    ).then(
      (stored) => {
        if (live && stored && revision.current === 0) setValues(stored);
      },
      () => {
        // Local preferences remain usable if the database cannot be opened.
      },
    );
    return () => {
      live = false;
    };
  }, []);

  function get<T extends Preference>(key: string, fallback: T): T {
    const value = values[key];
    return typeof value === typeof fallback ? (value as T) : fallback;
  }

  function set(key: string, value: Preference) {
    const next = { ...values, [key]: value };
    revision.current++;
    setValues(next);
    pending.current = pending.current.then(async () => {
      await invoke("application_preferences", { settings: next }).catch(
        () => undefined,
      );
    });
    try {
      localStorage.setItem(storageKey, JSON.stringify(next));
    } catch {
      // The current UI can still reflect the selected value.
    }
  }

  return { get, set };
}
