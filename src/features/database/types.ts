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
  capabilities: EngineCapabilities | null;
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
  supportsInvestigations: boolean;
  supportsVerification: boolean;
  supportsAutomation: boolean;
  supportsSchemaGraph: boolean;
}

export interface EngineDefinition {
  id: Engine;
  label: string;
  defaultPort: number | null;
  available: boolean;
  comingSoon: boolean;
  capabilities: EngineCapabilities;
  dialect: "postgresql" | "mysql" | "mariadb" | null;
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
  queryHistory: QueryHistoryEntry[];
  queryActivity?: string[];
  engines: EngineDefinition[];
}

export interface DatabaseObject {
  id?: string;
  schema: string;
  name: string;
  kind: string;
  detail?: string | null;
}

export interface QueryHistoryEntry {
  id: string;
  connectionId: string | null;
  connectionName: string | null;
  database: string | null;
  schema: string | null;
  sql: string;
  executedAt: string;
  elapsedMs: number;
  status: string;
  returnedRows: number;
  affectedRows: number;
  errorCode: string | null;
}

export interface HistoryPreferences {
  enabled: boolean;
  maxEntries: number;
  retentionDays: number;
  includeCounts: boolean;
}

export type DbValue =
  | { kind: "null" }
  | { kind: "bool"; value: boolean }
  | { kind: "binary"; byteLength: number; previewBase64: string }
  | { kind: "text"; value: string; truncated: boolean; length: number }
  | { kind: "other"; value: string; typeName: string }
  | {
      kind:
        | "integer"
        | "float"
        | "decimal"
        | "json"
        | "timestamp"
        | "date"
        | "time"
        | "uuid";
      value: string;
    };

export interface ColumnMeta {
  name: string;
  typeName: string;
}

export interface ResultData {
  columns: ColumnMeta[];
  rows: DbValue[][];
  elapsedMs: number;
}

export interface StatementResult extends ResultData {
  index: number;
  affectedRows: number;
  truncated: boolean;
  command: string;
}

export interface QueryOutput extends ResultData {
  executionId: string;
  provenance?: {
    connectionId: string;
    database: string;
    schema: string | null;
    environment: Environment;
    executedAt: string;
    explained: boolean;
  };
  statements: StatementResult[];
  affectedRows: number;
  truncated: boolean;
}

export interface QueryInput {
  investigationId?: string;
  investigationQueryName?: string;
  id: string;
  executionId: string;
  database?: string;
  schema?: string;
  sql: string;
  explain: boolean;
  confirmed?: boolean;
  maxRows?: number;
  timeoutMs?: number;
}

export interface BrowseOptions {
  offset?: number;
  limit?: number;
  filters?: {
    column: string;
    operator: "contains" | "eq" | "is_null" | "is_not_null";
    value?: string;
  }[];
  sort?: { column: string; descending: boolean }[];
}

export interface BrowseResult extends ResultData {
  offset: number;
  limit: number;
  hasMore: boolean;
}

export interface TransactionStatus {
  active: boolean;
  database: string | null;
  readOnly: boolean;
  aborted: boolean;
}

export interface SchemaGraphObject {
  engine: Engine;
  database: string;
  schema: string;
  name: string;
  kind: string;
}

export interface SchemaGraphCapture {
  connectionId: string;
  engine: Engine;
  database: string;
  schema: string | null;
  capturedAt: string;
  tables: {
    object: SchemaGraphObject;
    columns: { name: string; dataType: string; nullable: boolean }[];
    keys: { name: string; kind: "primary_key" | "unique"; columns: string[] }[];
  }[];
  relationships: {
    name: string;
    source: SchemaGraphObject;
    target: SchemaGraphObject;
    columns: { source: string; target: string }[];
    origin: "declared" | "inferred" | "user_defined" | "unknown";
    enforcement: "configured" | "not_enforced" | "unknown";
    validated: boolean | null;
    cardinality: "exactly_one" | "zero_or_one" | "unknown";
  }[];
}

export interface TableStructure {
  object: { database: string; schema: string; name: string; kind: string };
  columns: {
    name: string;
    dataType: string;
    nullable: boolean;
    defaultValue: string | null;
    isPrimaryKey: boolean;
  }[];
  constraints: { name: string; kind: string; definition: string }[];
  indexes: { name: string; definition: string }[];
  relationships: {
    id: string;
    constraintName: string;
    sourceSchema: string;
    sourceTable: string;
    sourceColumns: string[];
    targetSchema: string;
    targetTable: string;
    targetColumns: string[];
  }[];
  statistics: {
    estimatedRows: number | null;
    totalBytes: number | null;
    lastAnalyze: string | null;
  };
  definition: string | null;
}
