import { useState } from "react";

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

  function get<T extends Preference>(key: string, fallback: T): T {
    const value = values[key];
    return typeof value === typeof fallback ? (value as T) : fallback;
  }

  function set(key: string, value: Preference) {
    const next = { ...values, [key]: value };
    setValues(next);
    try {
      localStorage.setItem(storageKey, JSON.stringify(next));
    } catch {
      // The current UI can still reflect the selected value.
    }
  }

  return { get, set };
}
