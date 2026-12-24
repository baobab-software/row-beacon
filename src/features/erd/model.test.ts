import { describe, expect, it } from "vitest";
import { largeGraph } from "../../../tests/erdFixture";
import type { SchemaGraphCapture } from "../database/types";
import { diagramExportData, mermaidDiagram, svgDiagram } from "./exportDiagram";
import {
  diagramContent,
  edgeKey,
  layoutDiagram,
  objectKey,
  diagramView,
  indexDiagram,
  searchTables,
  type SavedDiagram,
} from "./model";

const first = {
  engine: "postgresql",
  database: "fixture",
  schema: "sales",
  kind: "table",
  name: 'orders "A"',
} as const;
const second = { ...first, schema: "accounts", name: "<customers>" };
const root = { ...first, name: "join_table" };
const relationship: SchemaGraphCapture["relationships"][number] = {
  name: "join_orders",
  source: root,
  target: first,
  columns: [
    { source: "order", target: "id" },
    { source: "line", target: "line" },
  ],
  cardinality: "exactly_one",
  enforcement: "configured",
  origin: "declared",
  validated: true,
};
const graph: SchemaGraphCapture = {
  connectionId: "fixture-profile",
  engine: "postgresql",
  database: "fixture",
  schema: "sales",
  capturedAt: "2026-01-01T00:00:00Z",
  tables: [first, root].map((object) => ({ object, columns: [], keys: [] })),
  relationships: [
    relationship,
    { ...relationship, name: "join_customer", target: second },
    {
      ...relationship,
      name: "prior",
      source: first,
      target: first,
      origin: "inferred",
      enforcement: "unknown",
      cardinality: "unknown",
    },
  ],
};
const diagram: SavedDiagram = {
  id: "fixture",
  name: "Fixture",
  graph,
  scope: { mode: "schema", schema: "sales", tables: [] },
  positions: {},
  expanded: [],
  search: "",
  filter: "",
};

describe("schema diagram scope", () => {
  it("preserves the junction table, cross-schema endpoint, self edge, and ordered pairs", () => {
    const result = diagramContent(graph, diagram.scope);
    expect(
      result.nodes.find(({ object }) => object === second)?.table,
    ).toBeUndefined();
    expect(result.edges.map(edgeKey)).toHaveLength(3);
    expect(result.edges.map(({ target }) => target)).toEqual([
      first,
      second,
      first,
    ]);
    expect(result.edges[0].columns.map(({ source }) => source)).toEqual([
      "order",
      "line",
    ]);
    expect(Object.keys(layoutDiagram(result.nodes))).toHaveLength(3);
  });

  it("keeps selected tables in scope and expands only immediate relationships", () => {
    const scope = {
      mode: "selected",
      schema: "sales",
      tables: [first],
    } as const;
    const selected = diagramContent(graph, { ...scope, tables: [first] });
    expect(selected.nodes.map(({ object }) => objectKey(object))).toEqual([
      objectKey(first),
    ]);
    expect(selected.edges.map(({ name }) => name)).toEqual(["prior"]);
    const nearby = diagramContent(graph, {
      ...scope,
      mode: "related",
      tables: [first],
    });
    expect(nearby.edges.map(({ name }) => name)).toEqual([
      "join_orders",
      "prior",
    ]);
    const index = indexDiagram(diagramContent(graph, diagram.scope));
    expect(
      searchTables(index, "customers").map(({ object }) => object),
    ).toEqual([second]);
    expect(
      diagramView(index, "sales").nodes.map(({ object }) => object),
    ).not.toContain(second);
    expect(
      diagramView(index, "sales", objectKey(root)).nodes.map(
        ({ object }) => object,
      ),
    ).toContain(second);
  });
});

describe("schema diagram exports", () => {
  it("draws distinct paths for multiple references between the same endpoints", () => {
    const svg = svgDiagram({
      ...diagram,
      graph: {
        ...graph,
        relationships: [
          relationship,
          { ...relationship, name: "second_join_orders" },
        ],
      },
    }).svg;
    const paths = [...svg.matchAll(/<path d="(M [^"]+)"[^>]*marker-end/g)];
    expect(paths).toHaveLength(2);
    expect(paths[0][1]).not.toEqual(paths[1][1]);
  });

  it("retains typed provenance and relationship origin and escapes catalog names", () => {
    expect(diagramExportData(diagram).provenance.connectionId).toBe(
      "fixture-profile",
    );
    expect(diagramExportData(diagram).relationships[2].origin).toBe("inferred");
    const svg = svgDiagram(diagram).svg;
    expect(svg).toContain("&lt;customers&gt;");
    expect(svg).not.toContain("<customers>");
    expect(svg).toContain("Inferred");
    expect(mermaidDiagram(diagram)).toContain("#60;customers#62;");
    expect(mermaidDiagram(diagram)).toContain("fixture-profile");
  });
});

it("lays out the stress fixture deterministically and retains moved tables on refresh", () => {
  const fixture = largeGraph(graph, 500, 1500);
  const content = diagramContent(fixture, {
    mode: "schema",
    schema: "",
    tables: [],
  });
  const index = indexDiagram(content);
  const positions = layoutDiagram(content.nodes, index.neighbors);
  expect(Object.keys(positions)).toHaveLength(500);
  expect(
    new Set(Object.values(positions).map(({ x, y }) => `${x}:${y}`)).size,
  ).toBe(500);
  expect(layoutDiagram(content.nodes, index.neighbors)).toEqual(positions);
  expect(layoutDiagram(content.nodes, index.neighbors, positions)).toBe(
    positions,
  );
  const moved = objectKey(fixture.tables[3].object);
  const refreshed = layoutDiagram(content.nodes, index.neighbors, {
    ...positions,
    [moved]: { x: 10000, y: 10 },
  });
  expect(refreshed[moved]).toEqual({ x: 10000, y: 10 });
});
