import { invoke } from "@tauri-apps/api/core";
import type {
  ConnectionInput,
  ConnectionProfile,
  DatabaseObject,
  ProfileInput,
  QueryInput,
  QueryOutput,
  WorkspaceData,
} from "./types";

export const databaseService = {
  load: () => invoke<WorkspaceData>("load_workspace"),
  save: (input: ProfileInput) =>
    invoke<ConnectionProfile>("save_connection", { input }),
  remove: (id: string) => invoke<void>("remove_connection", { id }),
  test: (input: ConnectionInput) =>
    invoke<number>("test_connection", { input }),
  open: (id: string) => invoke<number>("open_connection", { id }),
  databases: (id: string) => invoke<string[]>("list_databases", { id }),
  objects: (id: string, database?: string) =>
    invoke<{ schemas: string[]; objects: DatabaseObject[] }>(
      "list_database_objects",
      { id, database },
    ),
  preview: (id: string, database: string | undefined, table: DatabaseObject) =>
    invoke<QueryOutput>("preview_table", {
      input: { id, database, schema: table.schema, table: table.name },
    }),
  run: (input: QueryInput) => invoke<QueryOutput>("run_query", { input }),
  stop: (operationId: string) => invoke<void>("stop_query", { operationId }),
  exportCsv: (csv: string) => invoke<boolean>("export_csv", { csv }),
};

export function operationMessage(error: unknown, fallback: string) {
  return typeof error === "string" ? error : fallback;
}
