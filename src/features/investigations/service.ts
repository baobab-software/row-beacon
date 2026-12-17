import { invoke } from "@tauri-apps/api/core";
import type { ColumnMeta, ResultData } from "../database/types";

export const statuses = [
  "open",
  "in_progress",
  "on_hold",
  "resolved",
  "archived",
] as const;
export const priorities = ["low", "medium", "high", "critical"] as const;
export const categories = [
  "Data inconsistency",
  "Missing records",
  "Duplicate records",
  "Failed transactions",
  "Application incident",
  "Data verification",
  "General investigation",
];
export type Status = (typeof statuses)[number];
export type Priority = (typeof priorities)[number];
export interface Details {
  title: string;
  description: string;
  objective: string;
  status: Status;
  priority: Priority;
  category: string;
  tags: string[];
  connectionId: string | null;
}
export interface Investigation extends Details {
  id: string;
  reference: string;
  connectionName: string | null;
  environment: string | null;
  findingCount: number;
  updatedAt: string;
}
export interface RecordRef {
  connectionId: string;
  database: string;
  schema: string;
  table: string;
  key: { column: string; value: string }[];
}
export interface Relationship {
  id: string;
  constraintName: string;
  sourceSchema: string;
  sourceTable: string;
  sourceColumns: string[];
  targetSchema: string;
  targetTable: string;
  targetColumns: string[];
}
type Source = {
  database: string;
  schema: string;
  table: string;
  offset: number;
};
export type RecordRequest =
  | (Source & {
      action: "search";
      column: string;
      value: string;
      text: boolean;
    })
  | (Source & {
      action: "timeline";
      timestamp: string;
      from?: string;
      until?: string;
      descending: boolean;
    })
  | { action: "inspect"; record: RecordRef }
  | {
      action: "related";
      record: RecordRef;
      relationshipId: string;
      incoming: boolean;
      offset: number;
    };
export interface RecordPage {
  data: ResultData & { offset: number; hasMore: boolean };
  records: (RecordRef | null)[];
  relationships: Relationship[];
}
export type EntryBody =
  | { kind: "note"; text: string }
  | { kind: "bookmark"; record: RecordRef; notes: string }
  | {
      kind: "finding";
      title: string;
      description: string;
      severity: string;
      status: string;
      references: string[];
    }
  | {
      kind: "query_bookmark";
      queryId: string;
      name: string;
      executionId: string;
    }
  | { kind: "activity"; message: string }
  | {
      kind: "query";
      name: string;
      executionId: string;
      connectionId: string;
      database: string;
      schema: string | null;
      sql: string;
      status: string;
      elapsedMs: number;
      rows: number;
      columns: ColumnMeta[];
    };
export interface Entry {
  id: string;
  body: EntryBody;
  createdAt: string;
  updatedAt: string;
}
export const investigations = {
  list: (offset: number) =>
    invoke<Investigation[]>("investigation_list", { offset }),
  async listAll() {
    const cases = new Map<string, Investigation>();
    for (let offset = 0; ; offset += 100) {
      const page = await investigations.list(offset);
      const previousSize = cases.size;
      for (const item of page) cases.set(item.id, item);
      if (page.length < 100) return [...cases.values()];
      if (cases.size === previousSize)
        throw new Error("Investigation pagination stopped advancing.");
    }
  },
  get: (id: string) => invoke<Investigation>("investigation_get", { id }),
  save: (input: Details & { id?: string }) =>
    invoke<Investigation>("investigation_save", { input }),
  remove: (id: string) =>
    invoke<void>("investigation_delete", { id, confirmed: true }),
  entries: (id: string, kind: EntryBody["kind"], offset = 0) =>
    invoke<Entry[]>("investigation_entries", { id, kind, offset }),
  saveEntry: (
    investigationId: string,
    body: EntryBody,
    id?: string,
    verify = false,
  ) =>
    invoke<string>("investigation_save_entry", {
      case: investigationId,
      id,
      body,
      verify,
    }),
  bookmarkQuery: (investigationId: string, queryId: string) =>
    invoke<void>("investigation_bookmark_query", {
      case: investigationId,
      queryId,
    }),
  deleteEntry: (investigationId: string, id: string) =>
    invoke<void>("investigation_delete_entry", { case: investigationId, id }),
  records: (investigationId: string, request: RecordRequest) =>
    invoke<RecordPage>("investigation_records", {
      case: investigationId,
      request,
    }),
};

export const label = (value: string) => value.replace(/_/g, " ");
export function recordLabel(record: RecordRef) {
  return `${record.schema}.${record.table} (${record.key.map(({ column, value }) => `${column}=${value}`).join(", ")})`;
}
