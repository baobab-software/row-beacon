export const OBJECTS_PANEL_MIN_WIDTH = 180;
export const OBJECTS_PANEL_MAX_WIDTH = 560;
export const OBJECTS_PANEL_DEFAULT_WIDTH = 256;
export const OBJECTS_PANEL_RESERVED_WIDTH = 320;
export const OBJECTS_PANEL_STORAGE_KEY =
  "rowbeacon.data-explorer.objects-width";

export function clampObjectsPanelWidth(
  value: number,
  containerWidth?: number,
): number {
  if (!Number.isFinite(value)) return OBJECTS_PANEL_DEFAULT_WIDTH;
  const available =
    containerWidth !== undefined && containerWidth > 0
      ? Math.max(
          OBJECTS_PANEL_MIN_WIDTH,
          containerWidth - OBJECTS_PANEL_RESERVED_WIDTH,
        )
      : OBJECTS_PANEL_MAX_WIDTH;
  const max = Math.min(OBJECTS_PANEL_MAX_WIDTH, available);
  return Math.min(Math.max(Math.round(value), OBJECTS_PANEL_MIN_WIDTH), max);
}

export function readObjectsPanelWidth(): number {
  if (typeof window === "undefined") return OBJECTS_PANEL_DEFAULT_WIDTH;
  try {
    const stored = Number(
      window.localStorage.getItem(OBJECTS_PANEL_STORAGE_KEY),
    );
    if (Number.isFinite(stored) && stored > 0) {
      return clampObjectsPanelWidth(stored);
    }
  } catch {
    // Storage may be unavailable; fall back to the default width.
  }
  return OBJECTS_PANEL_DEFAULT_WIDTH;
}

export function storeObjectsPanelWidth(width: number): void {
  if (typeof window === "undefined") return;
  try {
    window.localStorage.setItem(
      OBJECTS_PANEL_STORAGE_KEY,
      String(Math.round(width)),
    );
  } catch {
    // Layout persistence is best-effort.
  }
}
