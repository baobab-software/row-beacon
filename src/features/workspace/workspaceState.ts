import { engines } from "../database/engines";
import type { Environment, WorkspaceData } from "../database/types";

export interface ConnectionSummary {
  id: string;
  name: string;
  engine: string;
  hostname?: string;
  lastUsedAt?: string;
  environment?: Environment;
}

export interface WorkspaceState {
  name: string;
  connections: readonly ConnectionSummary[];
  queryHistory: readonly { executedAt: string }[];
  savedQueries: readonly { id: string }[];
}

export function toWorkspaceState(
  data: Omit<WorkspaceData, "queryHistory"> & {
    queryHistory: WorkspaceState["queryHistory"];
  },
): WorkspaceState {
  return {
    name: data.workspace.name,
    connections: data.connections.map(
      ({ id, name, environment, config, lastConnectedAt }) => ({
        id,
        name,
        environment,
        engine: engines[config.engine].label,
        hostname: config.engine === "sqlite" ? undefined : config.host,
        lastUsedAt: lastConnectedAt ?? undefined,
      }),
    ),
    queryHistory:
      data.queryActivity?.map((executedAt) => ({ executedAt })) ??
      data.queryHistory,
    savedQueries: [],
  };
}

export function getWorkspaceOverview(workspace: WorkspaceState, now: Date) {
  const monthStart = new Date(now.getFullYear(), now.getMonth(), 1).getTime();
  const recentConnections = workspace.connections
    .flatMap((connection) => {
      const lastUsed = Date.parse(connection.lastUsedAt ?? "");
      return Number.isFinite(lastUsed) ? [{ connection, lastUsed }] : [];
    })
    .sort((first, second) => second.lastUsed - first.lastUsed)
    .slice(0, 5);

  return {
    connectionCount: workspace.connections.length,
    savedQueryCount: workspace.savedQueries.length,
    monthlyQueryCount: workspace.queryHistory.filter(({ executedAt }) => {
      const date = Date.parse(executedAt);
      return date >= monthStart && date <= now.getTime();
    }).length,
    recentConnections,
    lastActivity: recentConnections[0]?.lastUsed,
  };
}

const relativeTime = new Intl.RelativeTimeFormat(undefined, {
  numeric: "auto",
});

export function formatActivity(timestamp: number, now: Date) {
  const minutes = Math.floor(Math.max(0, now.getTime() - timestamp) / 60_000);
  if (minutes < 1) return "Just now";
  if (minutes < 60) return relativeTime.format(-minutes, "minute");
  if (minutes < 1_440)
    return relativeTime.format(-Math.floor(minutes / 60), "hour");
  if (minutes < 10_080)
    return relativeTime.format(-Math.floor(minutes / 1_440), "day");
  if (minutes < 43_200)
    return relativeTime.format(-Math.floor(minutes / 10_080), "week");
  return new Date(timestamp).toLocaleDateString(undefined, {
    dateStyle: "medium",
  });
}
