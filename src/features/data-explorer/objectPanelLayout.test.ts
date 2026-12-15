import { afterEach, describe, expect, it, vi } from "vitest";
import {
  OBJECTS_PANEL_DEFAULT_WIDTH,
  OBJECTS_PANEL_MAX_WIDTH,
  OBJECTS_PANEL_MIN_WIDTH,
  OBJECTS_PANEL_STORAGE_KEY,
  clampObjectsPanelWidth,
  readObjectsPanelWidth,
  storeObjectsPanelWidth,
} from "./objectPanelLayout";

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("objects panel width", () => {
  it("clamps to the configured bounds", () => {
    expect(clampObjectsPanelWidth(40)).toBe(OBJECTS_PANEL_MIN_WIDTH);
    expect(clampObjectsPanelWidth(9999)).toBe(OBJECTS_PANEL_MAX_WIDTH);
    expect(clampObjectsPanelWidth(300)).toBe(300);
    expect(clampObjectsPanelWidth(300.6)).toBe(301);
  });

  it("leaves room for the preview when the container is narrow", () => {
    expect(clampObjectsPanelWidth(500, 700)).toBe(380);
    expect(clampObjectsPanelWidth(500, 300)).toBe(OBJECTS_PANEL_MIN_WIDTH);
  });

  it("falls back to the default for invalid values", () => {
    expect(clampObjectsPanelWidth(Number.NaN)).toBe(
      OBJECTS_PANEL_DEFAULT_WIDTH,
    );
    expect(clampObjectsPanelWidth(Number.POSITIVE_INFINITY)).toBe(
      OBJECTS_PANEL_DEFAULT_WIDTH,
    );
  });

  it("persists and restores the width", () => {
    const values = new Map<string, string>();
    vi.stubGlobal("window", {
      localStorage: {
        getItem: (key: string) => values.get(key) ?? null,
        setItem: (key: string, value: string) => values.set(key, value),
      },
    });

    expect(readObjectsPanelWidth()).toBe(OBJECTS_PANEL_DEFAULT_WIDTH);
    storeObjectsPanelWidth(320);
    expect(values.get(OBJECTS_PANEL_STORAGE_KEY)).toBe("320");
    expect(readObjectsPanelWidth()).toBe(320);

    values.set(OBJECTS_PANEL_STORAGE_KEY, "10");
    expect(readObjectsPanelWidth()).toBe(OBJECTS_PANEL_MIN_WIDTH);
  });
});
