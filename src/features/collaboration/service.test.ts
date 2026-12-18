import { beforeEach, describe, expect, it, vi } from "vitest";

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import { hub } from "./service";

describe("Hub desktop commands", () => {
  beforeEach(() => {
    invoke.mockReset();
    invoke.mockResolvedValue(null);
  });

  it("initiates device sign-in through Rust", async () => {
    await hub.start("http://localhost:3000");
    expect(invoke).toHaveBeenCalledWith("collaboration_start", {
      server: "http://localhost:3000",
    });
  });

  it("polls and opens the browser for the active attempt", async () => {
    await hub.poll("attempt-1");
    await hub.openBrowser("attempt-1");
    expect(invoke).toHaveBeenNthCalledWith(1, "collaboration_poll", {
      attemptId: "attempt-1",
    });
    expect(invoke).toHaveBeenNthCalledWith(2, "collaboration_browser", {
      attemptId: "attempt-1",
    });
  });

  it("cancels and signs out through Rust", async () => {
    await hub.cancel("attempt-1");
    await hub.disconnect();
    expect(invoke).toHaveBeenNthCalledWith(1, "collaboration_cancel", {
      attemptId: "attempt-1",
    });
    expect(invoke).toHaveBeenNthCalledWith(2, "collaboration_disconnect");
  });

  it("restores saved session state from Rust", async () => {
    await hub.status();
    expect(invoke).toHaveBeenCalledWith("collaboration_status");
  });
});
