import postgresql from "devicon/icons/postgresql/postgresql-original.svg?url";
import mysql from "devicon/icons/mysql/mysql-original.svg?url";
import mariadb from "devicon/icons/mariadb/mariadb-original.svg?url";
import sqlite from "devicon/icons/sqlite/sqlite-original.svg?url";
import sqlserver from "devicon/icons/microsoftsqlserver/microsoftsqlserver-original.svg?url";
import type {
  ConnectionConfig,
  Engine,
  Environment,
  ProfileInput,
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
    tls: "verify",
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

const schemes: Record<string, Engine> = {
  "postgres:": "postgresql",
  "postgresql:": "postgresql",
  "mysql:": "mysql",
  "mariadb:": "mariadb",
  "sqlite:": "sqlite",
  "sqlserver:": "sqlserver",
  "mssql:": "sqlserver",
};

export function importConnectionUrl(value: string): ProfileInput {
  const url = new URL(value.trim());
  const engine = Object.prototype.hasOwnProperty.call(schemes, url.protocol)
    ? schemes[url.protocol]
    : undefined;
  if (!engine)
    throw new Error(
      "Use a PostgreSQL, MySQL, MariaDB, SQLite or SQL Server URL.",
    );
  const config = emptyConfig(engine);
  if (engine === "sqlite") {
    if (url.hostname || !url.pathname || url.pathname === "/")
      throw new Error("Use an absolute local SQLite file URL.");
    const path = decodeURIComponent(url.pathname);
    config.filePath = /^\/[A-Za-z]:\//.test(path) ? path.slice(1) : path;
  } else {
    if (!url.hostname)
      throw new Error("The URL must contain a database hostname.");
    config.host = url.hostname;
    config.port = url.port ? Number(url.port) : config.port;
    config.username = decodeURIComponent(url.username);
    config.database = decodeURIComponent(url.pathname.replace(/^\//, ""));
    const sslMode = url.searchParams.get("sslmode")?.toLowerCase();
    if (sslMode === "disable" || url.searchParams.get("encrypt") === "false")
      config.tls = "disable";
    if (
      sslMode === "require" ||
      url.searchParams.get("trustServerCertificate") === "true"
    )
      config.tls = "require";
  }
  return {
    config,
    environment: "development",
    name: (
      config.database ||
      config.host ||
      config.filePath.split(/[\\/]/).pop() ||
      ""
    ).slice(0, 100),
    password: url.password ? decodeURIComponent(url.password) : undefined,
    rememberPassword: true,
  };
}
