import { describe, expect, it } from "vitest";
import type { DbValue, TableStructure } from "../database/types";
import {
  browsableObjectsInSchema,
  filterForRelationship,
  objectsInSchema,
} from "./relationships";

const columns = ["tenant_id", "user_id"].map((name) => ({
  name,
  typeName: "INT8",
}));

const relation: TableStructure["relationships"][number] = {
  id: "customers_user_fkey",
  constraintName: "customers_user_fkey",
  sourceSchema: "public",
  sourceTable: "customers",
  sourceColumns: ["tenant_id", "user_id"],
  targetSchema: "accounts",
  targetTable: "users",
  targetColumns: ["tenant", "id"],
};

const exactRow: DbValue[] = [
  { kind: "integer", value: "23" },
  { kind: "integer", value: "9007199254740993" },
];

describe("Data Explorer object scope", () => {
  it("includes only objects owned by the selected schema, including duplicate names", () => {
    const publicTable = { schema: "public", name: "customers", kind: "table" };
    const archivedTable = { ...publicTable, schema: "archive" };
    expect(objectsInSchema([archivedTable, publicTable], "public")).toEqual([
      publicTable,
    ]);
  });
});

it("excludes routines and sequences while retaining rows that can be browsed", () => {
  const objects = [
    { schema: "public", name: "citext", kind: "function" },
    { schema: "public", name: "armor", kind: "function" },
    { schema: "public", name: "record_audit", kind: "procedure" },
    { schema: "public", name: "customers_id_seq", kind: "sequence" },
    { schema: "public", name: "customers", kind: "table" },
    { schema: "public", name: "customer_order_summary", kind: "view" },
    { schema: "public", name: "customer_totals", kind: "materialized_view" },
    { schema: "public", name: "external_customers", kind: "foreign_table" },
  ];
  expect(
    browsableObjectsInSchema(objects, "public").map(({ name }) => name),
  ).toEqual([
    "customers",
    "customer_order_summary",
    "customer_totals",
    "external_customers",
  ]);
});

describe("Data Explorer foreign keys", () => {
  it("pairs every key part with its target column without losing integer precision", () => {
    expect(filterForRelationship(relation, columns, exactRow)).toEqual([
      { column: "tenant", operator: "eq", value: "23" },
      { column: "id", operator: "eq", value: "9007199254740993" },
    ]);
  });

  it("does not follow null, incomplete, or truncated composite keys", () => {
    expect(
      filterForRelationship(relation, columns, [{ kind: "null" }, exactRow[1]]),
    ).toBeUndefined();
    expect(
      filterForRelationship(relation, columns.slice(1), exactRow.slice(1)),
    ).toBeUndefined();
    expect(
      filterForRelationship(relation, columns, [
        exactRow[0],
        { kind: "text", truncated: true, length: 100, value: "abc" },
      ]),
    ).toBeUndefined();
  });

  it("preserves whitespace and empty text keys", () => {
    const text = (value: string): DbValue => ({
      kind: "text",
      value,
      truncated: false,
      length: value.length,
    });
    expect(
      filterForRelationship(relation, columns, [text(""), text(" user ")]),
    ).toEqual([
      { column: "tenant", operator: "eq", value: "" },
      { column: "id", operator: "eq", value: " user " },
    ]);
  });
});
