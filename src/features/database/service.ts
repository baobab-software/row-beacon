import type { QueryDraft } from "../settings/QueryTables";
import { invoke } from "@tauri-apps/api/core";
import type {
  AppError,
  BrowseOptions,
  BrowseResult,
  DbValue,
  HistoryPreferences,
  TableStructure,
  TransactionStatus,
  ConnectionHistoryEntry,
  ConnectionInput,
  ConnectionProfile,
  DatabaseObject,
  EngineDefinition,
  ParsedConnectionUrl,
  QueryHistoryEntry,
  QueryInput,
  QueryOutput,
  SchemaGraphCapture,
  SessionInfo,
  SessionStatus,
  TestConnectionResult,
  Workspace,
  WorkspaceData,
} from "./types";

export const databaseService = {
  initialize: () => invoke<WorkspaceData>("initialize_application"),
  load: () => invoke<WorkspaceData>("load_workspace"),

  listWorkspaces: () => invoke<Workspace[]>("list_workspaces"),
  getActiveWorkspace: () => invoke<Workspace>("get_active_workspace"),
  setActiveWorkspace: (id: string) =>
    invoke<Workspace>("set_active_workspace", { id }),

  create: (input: ConnectionInput) =>
    invoke<ConnectionProfile>("create_connection", { input }),
  update: (id: string, input: ConnectionInput) =>
    invoke<ConnectionProfile>("update_connection", { id, input }),
  save: (input: ConnectionInput) =>
    invoke<ConnectionProfile>("save_connection", { input }),
  duplicate: (id: string) =>
    invoke<ConnectionProfile>("duplicate_connection", { id }),
  remove: (id: string) => invoke<void>("remove_connection", { id }),
  delete: (id: string) => invoke<void>("delete_connection", { id }),

  test: (input: {
    id?: string;
    config: ConnectionInput["config"];
    password?: string;
  }) => invoke<TestConnectionResult>("test_connection", { input }),

  open: (id: string) => invoke<SessionInfo>("open_connection", { id }),
  connect: (id: string) => invoke<SessionInfo>("connect_database", { id }),
  disconnect: (id: string) =>
    invoke<SessionInfo>("disconnect_database", { id }),
  status: (id: string) =>
    invoke<SessionStatus>("get_connection_status", { id }),
  sessions: () => invoke<SessionInfo[]>("list_active_sessions"),
  recent: (limit = 10) =>
    invoke<ConnectionHistoryEntry[]>("list_recent_connections", { limit }),

  engines: () => invoke<EngineDefinition[]>("get_database_capabilities"),
  parseUrl: (url: string) =>
    invoke<ParsedConnectionUrl>("parse_connection_url", { input: { url } }),
  credentialsAvailable: () => invoke<boolean>("check_credential_availability"),

  databases: (id: string) => invoke<string[]>("list_databases", { id }),
  schemas: (id: string, database: string) =>
    invoke<string[]>("list_schemas", { id, database }),
  objects: (
    id: string,
    database: string,
    schema: string,
    relationsOnly = false,
  ) =>
    invoke<DatabaseObject[]>("list_database_objects", {
      id,
      database,
      schema,
      relationsOnly,
    }),
  schemaGraph: (
    id: string,
    database: string,
    schema?: string,
    operationId?: string,
  ) =>
    invoke<SchemaGraphCapture>("get_schema_graph", {
      id,
      database,
      schema,
      operationId,
    }),
  preview: (
    id: string,
    database: string,
    table: DatabaseObject,
    options: BrowseOptions,
  ) =>
    invoke<BrowseResult>("preview_table", {
      id,
      request: {
        ...options,
        database,
        schema: table.schema,
        table: table.name,
      },
    }),
  structure: (id: string, database: string, table: DatabaseObject) =>
    invoke<TableStructure>("describe_table", {
      id,
      database,
      schema: table.schema,
      table: table.name,
    }),
  requiresConfirmation: (id: string, sql: string, explain: boolean) =>
    invoke<boolean>("query_needs_confirmation", { id, sql, explain }),
  run: (input: QueryInput) => invoke<QueryOutput>("run_query", { input }),
  stop: (operationId: string) => invoke<boolean>("stop_query", { operationId }),
  transaction: (
    id: string,
    database: string,
    action: "begin" | "commit" | "rollback" | "status",
  ) => invoke<TransactionStatus>("query_transaction", { id, database, action }),
  exportResults: (input: {
    id: string;
    format: "csv" | "json";
    columns: string[];
    rows: DbValue[][];
  }) => invoke<boolean>("export_results", { input }),
  cancelExport: (id: string) => invoke<void>("cancel_export", { id }),
  savedQueries: (queries?: QueryDraft[]) =>
    invoke<QueryDraft[]>("saved_queries", { queries }),
  history: (filter: {
    search: string;
    connectionId?: string;
    from?: string;
    until?: string;
    offset: number;
  }) =>
    invoke<{ rows: QueryHistoryEntry[]; total: number }>("list_query_history", {
      filter,
    }),
  deleteHistory: (id?: string) => invoke<void>("delete_query_history", { id }),
  historyPreferences: (preferences?: HistoryPreferences) =>
    invoke<HistoryPreferences>("query_history_preferences", { preferences }),
};

function asAppError(error: unknown): AppError | undefined {
  if (!error || typeof error !== "object") return undefined;
  const candidate = error as Partial<AppError>;
  if (typeof candidate.message !== "string") return undefined;
  return {
    code:
      typeof candidate.code === "string" ? candidate.code : "INTERNAL_ERROR",
    message: candidate.message,
    retryable: candidate.retryable === true,
  };
}

export function errorCode(error: unknown) {
  return asAppError(error)?.code;
}

/**
 * Tauri rejects with the serialized `AppError`. Fall back to strings so older
 * commands and unexpected panics still produce a readable message.
 */
export function operationMessage(error: unknown, fallback: string) {
  if (typeof error === "string" && error.trim()) {
    // The backend never returns raw driver messages, but guard against
    // accidentally surfacing an internal URL or stack trace.
    return error.includes("://") ? fallback : error;
  }
  return asAppError(error)?.message ?? fallback;
}
