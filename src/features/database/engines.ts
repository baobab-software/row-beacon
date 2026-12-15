import postgresql from "devicon/icons/postgresql/postgresql-original.svg?url";
import mysql from "devicon/icons/mysql/mysql-original.svg?url";
import mariadb from "devicon/icons/mariadb/mariadb-original.svg?url";
import sqlite from "devicon/icons/sqlite/sqlite-original.svg?url";
import sqlserver from "devicon/icons/microsoftsqlserver/microsoftsqlserver-original.svg?url";
import { databaseService } from "./service";
import {
  DEFAULT_CONNECTION_TIMEOUT_MS,
  DEFAULT_QUERY_TIMEOUT_MS,
  type ConnectionConfig,
  type ConnectionInput,
  type Engine,
  type Environment,
} from "./types";

export const engines = {
  postgresql: { label: "PostgreSQL", port: 5432, logo: postgresql },
  mysql: { label: "MySQL", port: 3306, logo: mysql },
  mariadb: { label: "MariaDB", port: 3306, logo: mariadb },
  sqlite: { label: "SQLite", port: null, logo: sqlite },
  sqlserver: { label: "Microsoft SQL Server", port: 1433, logo: sqlserver },
} satisfies Record<
  Engine,
  { label: string; port: number | null; logo: string }
>;

export const engineOptions = Object.keys(engines) as Engine[];

/**
 * Only engines with a registered, exercised adapter may be used to create
 * connections. The rest stay visible so the roadmap is clear, but the backend
 * rejects them as unsupported.
 */
export const availableEngines: readonly Engine[] = ["postgresql"];

export function engineAvailable(engine: Engine) {
  return availableEngines.includes(engine);
}

export const environments = {
  development: {
    label: "Development",
    style: "bg-workspace-emerald/12 text-workspace-emerald",
  },
  testing: {
    label: "Testing",
    style: "bg-workspace-elevated text-workspace-secondary",
  },
  staging: {
    label: "Staging",
    style: "bg-workspace-warning/12 text-workspace-warning",
  },
  production: {
    label: "Production",
    style: "bg-workspace-destructive/12 text-workspace-destructive",
  },
  other: {
    label: "Other",
    style: "bg-workspace-elevated text-workspace-secondary",
  },
} satisfies Record<Environment, { label: string; style: string }>;

export const environmentOptions = Object.keys(environments) as Environment[];

export function emptyConfig(engine: Engine = "postgresql"): ConnectionConfig {
  return {
    engine,
    port: engines[engine].port,
    host: "",
    username: "",
    database: "",
    filePath: "",
    sslMode: "verify-full",
    connectionTimeoutMs: DEFAULT_CONNECTION_TIMEOUT_MS,
    queryTimeoutMs: DEFAULT_QUERY_TIMEOUT_MS,
    readOnly: false,
  };
}

export function connectionLocation(config: ConnectionConfig) {
  if (config.engine === "sqlite") return config.filePath || "Local file";
  const host =
    config.host.includes(":") && !config.host.startsWith("[")
      ? `[${config.host}]`
      : config.host;
  const port = config.port ?? engines[config.engine].port;
  return `${host}${port ? `:${port}` : ""}${config.database ? `/${config.database}` : ""}`;
}

/**
 * Connection URLs are parsed by the backend so credentials are decoded with
 * the same rules that the adapter uses, and unsupported parameters are
 * rejected before a password ever reaches local storage.
 */
export async function importConnectionUrl(
  value: string,
): Promise<ConnectionInput> {
  const parsed = await databaseService.parseUrl(value);
  return {
    config: parsed.config,
    environment: "development",
    name: (
      parsed.suggestedName ||
      parsed.config.database ||
      parsed.config.host ||
      ""
    ).slice(0, 100),
    password: parsed.password ?? undefined,
    rememberPassword: true,
  };
}
