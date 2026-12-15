export type Engine =
  "postgresql" | "mysql" | "mariadb" | "sqlite" | "sqlserver";
export type Environment =
  "development" | "testing" | "staging" | "production" | "other";
export type SslMode =
  "disable" | "prefer" | "require" | "verify-ca" | "verify-full";
export type SessionStatus =
  "disconnected" | "connecting" | "connected" | "disconnecting" | "error";

export const DEFAULT_CONNECTION_TIMEOUT_MS = 10_000;
export const DEFAULT_QUERY_TIMEOUT_MS = 30_000;

export interface ConnectionConfig {
  engine: Engine;
  host: string;
  port: number | null;
  database: string;
  username: string;
  filePath: string;
  sslMode: SslMode;
  connectionTimeoutMs: number;
  queryTimeoutMs: number;
  readOnly: boolean;
}

export interface Workspace {
  id: string;
  name: string;
  description: string | null;
  isDefault: boolean;
  createdAt: string;
  updatedAt: string;
}

export interface ConnectionProfile {
  id: string;
  workspaceId: string;
  name: string;
  environment: Environment;
  config: ConnectionConfig;
  color: string | null;
  description: string | null;
  hasSavedPassword: boolean;
  sessionStatus: SessionStatus;
  lastConnectedAt: string | null;
  createdAt: string;
  updatedAt: string;
}

export interface ConnectionInput {
  id?: string;
  workspaceId?: string;
  name: string;
  environment: Environment;
  config: ConnectionConfig;
  color?: string;
  description?: string;
  password?: string;
  rememberPassword: boolean;
}

/** @deprecated Use ConnectionInput. */
export type ProfileInput = ConnectionInput;

export interface AppError {
  code: string;
  message: string;
  retryable: boolean;
}

export interface TestConnectionResult {
  success: boolean;
  engine: Engine;
  serverVersion: string | null;
  databaseName: string | null;
  connectionLatencyMs: number;
  sslStatus: string | null;
  testedAt: string;
  error: AppError | null;
}

export interface SessionInfo {
  sessionId: string;
  connectionId: string;
  workspaceId: string;
  engine: Engine;
  connectedAt: string;
  lastActivityAt: string;
  status: SessionStatus;
  serverVersion: string | null;
  databaseName: string | null;
}

export interface ConnectionHistoryEntry {
  id: string;
  workspaceId: string;
  connectionId: string;
  connectionName: string;
  connectedAt: string;
  disconnectedAt: string | null;
  status: string;
  durationMs: number | null;
  errorCode: string | null;
}

export interface EngineCapabilities {
  supportsSsl: boolean;
  supportsSchemas: boolean;
  supportsMultipleDatabases: boolean;
  supportsConnectionUrl: boolean;
  supportsQueryCancellation: boolean;
  supportsReadOnlySessions: boolean;
  supportsTransactions: boolean;
  supportsQueryExplain: boolean;
}

export interface EngineDefinition {
  id: Engine;
  label: string;
  defaultPort: number | null;
  available: boolean;
  comingSoon: boolean;
  capabilities: EngineCapabilities;
}

export interface ParsedConnectionUrl {
  config: ConnectionConfig;
  password: string | null;
  suggestedName: string | null;
}

export interface WorkspaceData {
  workspace: Workspace;
  workspaces: Workspace[];
  connections: ConnectionProfile[];
  recentConnections: ConnectionHistoryEntry[];
  activeSessions: SessionInfo[];
  queryHistory: { executedAt: string }[];
  engines: EngineDefinition[];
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
