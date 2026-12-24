import type { SchemaGraphCapture } from "../src/features/database/types";

export function largeGraph(
  graph: SchemaGraphCapture,
  tableCount: number,
  edgeCount: number,
): SchemaGraphCapture {
  const tables = Array.from({ length: tableCount }, (_, i) => ({
    ...graph.tables[0],
    object: {
      ...graph.tables[0].object,
      schema: i % 2 ? "sales" : "public",
      name: i < 2 ? "shared" : `table_${String(i).padStart(3, "0")}`,
    },
    columns: [
      { name: "id", dataType: "uuid", nullable: false },
      { name: "tenant_id", dataType: "uuid", nullable: false },
      { name: "parent_id", dataType: "uuid", nullable: true },
    ],
  }));
  const relationships = Array.from({ length: edgeCount }, (_, i) => {
    const source = i < 90 ? i % 15 : 15 + (i % (tableCount - 16));
    const target =
      i < 90
        ? (source + 1 + Math.floor(i / 15)) % 15
        : (source + 1 + Math.floor(i / tableCount)) % (tableCount - 1);
    return {
      ...graph.relationships[0],
      name: `link_${i}`,
      source: tables[source].object,
      target: tables[target].object,
      columns:
        i % 4
          ? [{ source: "parent_id", target: "id" }]
          : [
              { source: "parent_id", target: "id" },
              { source: "tenant_id", target: "tenant_id" },
            ],
      origin: (["declared", "inferred", "user_defined", "unknown"] as const)[
        i % 4
      ],
    };
  });
  return { ...graph, tables, relationships };
}
