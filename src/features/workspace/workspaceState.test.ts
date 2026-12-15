import { describe, expect, it } from "vitest";
import type { ConnectionProfile, WorkspaceData } from "../database/types";
import { emptyConfig } from "../database/engines";
import { getWorkspaceOverview, toWorkspaceState } from "./workspaceState";

function profile(overrides: Partial<ConnectionProfile>): ConnectionProfile {
  return {
    id: "c1",
    workspaceId: "w1",
    name: "Primary",
    environment: "development",
    config: {
      ...emptyConfig("postgresql"),
      host: "localhost",
      database: "app",
    },
    color: null,
    description: null,
    hasSavedPassword: false,
    sessionStatus: "disconnected",
    lastConnectedAt: null,
    createdAt: "2026-01-01T00:00:00Z",
    updatedAt: "2026-01-01T00:00:00Z",
    ...overrides,
  };
}

const now = new Date("2026-06-15T12:00:00Z");

describe("workspace view state", () => {
  it("uses the workspace name from the backend", () => {
    const data = {
      workspace: {
        id: "w1",
        name: "Production Support",
        description: null,
        isDefault: true,
        createdAt: "2026-01-01T00:00:00Z",
        updatedAt: "2026-01-01T00:00:00Z",
      },
      workspaces: [],
      connections: [profile({ lastConnectedAt: "2026-06-14T12:00:00Z" })],
      recentConnections: [],
      activeSessions: [],
      queryHistory: [],
      engines: [],
    } satisfies WorkspaceData;

    const state = toWorkspaceState(data);
    expect(state.name).toBe("Production Support");
    expect(state.connections).toHaveLength(1);
    expect(state.connections[0].lastUsedAt).toBe("2026-06-14T12:00:00Z");
  });

  it("summarizes connections and recent activity", () => {
    const state = toWorkspaceState({
      workspace: {
        id: "w1",
        name: "Local",
        description: null,
        isDefault: true,
        createdAt: "2026-01-01T00:00:00Z",
        updatedAt: "2026-01-01T00:00:00Z",
      },
      workspaces: [],
      connections: [
        profile({
          id: "a",
          name: "A",
          lastConnectedAt: "2026-06-14T12:00:00Z",
        }),
        profile({
          id: "b",
          name: "B",
          lastConnectedAt: "2026-06-15T11:00:00Z",
        }),
      ],
      recentConnections: [],
      activeSessions: [],
      queryHistory: [
        { executedAt: "2026-06-02T10:00:00Z" },
        { executedAt: "2026-05-02T10:00:00Z" },
      ],
      engines: [],
    });

    const overview = getWorkspaceOverview(state, now);
    expect(overview.connectionCount).toBe(2);
    expect(overview.monthlyQueryCount).toBe(1);
    expect(overview.recentConnections[0].connection.id).toBe("b");
  });
});
