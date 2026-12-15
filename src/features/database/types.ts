export type Engine =
  "postgresql" | "mysql" | "mariadb" | "sqlite" | "sqlserver";
export type Environment =
  "development" | "testing" | "staging" | "production" | "other";
export type TlsMode = "verify" | "require" | "disable";

export interface ConnectionConfig {
  engine: Engine;
  host: string;
  port: number | null;
  database: string;
  username: string;
  filePath: string;
  tls: TlsMode;
}

export interface ConnectionProfile {
  id: string;
  name: string;
  environment: Environment;
  config: ConnectionConfig;
  createdAt: string;
  lastUsedAt: string | null;
  hasSavedPassword: boolean;
}

export interface ConnectionInput {
  id?: string;
  config: ConnectionConfig;
  password?: string;
}

export interface ProfileInput extends ConnectionInput {
  name: string;
  environment: Environment;
  rememberPassword: boolean;
}

export interface WorkspaceData {
  connections: ConnectionProfile[];
  queryHistory: { executedAt: string }[];
}

export interface DatabaseObject {
  schema: string;
  name: string;
  kind: string;
}

export interface QueryOutput {
  columns: string[];
  rows: (string | null)[][];
  affectedRows: number;
  elapsedMs: number;
  truncated: boolean;
}

export interface QueryInput {
  id: string;
  operationId: string;
  database?: string;
  schema?: string;
  sql: string;
  explain: boolean;
}
