import type { SchemaGraphCapture, SchemaGraphObject } from "../database/types";

export type Table = SchemaGraphCapture["tables"][number];
export type Relationship = SchemaGraphCapture["relationships"][number];
export type DiagramMode = "schema" | "selected" | "related";
export type Point = { x: number; y: number };
export type TableName = Pick<SchemaGraphObject, "schema" | "name">;

export interface DiagramScope {
  mode: DiagramMode;
  schema: string;
  tables: TableName[];
}

export interface SavedDiagram {
  id: string;
  name: string;
  graph: SchemaGraphCapture;
  scope: DiagramScope;
  positions: Record<string, Point>;
  expanded: string[];
  filter: string;
  search: string;
  focus?: string;
  viewport?: DiagramViewport;
}

export type DiagramViewport = Point & { zoom: number };

export const tableWidth = 236;
export const rowHeight = 23;
export const nodeHeight = 34;
export const previewColumns = 6;
export const readableZoom = 0.95;
export const detailZoom = 0.66;
export const layoutMeasure = "rowbeacon.erd.layout";
export const definitionsMeasure = "rowbeacon.erd.definitions";

export function recordDiagramMeasure(name: string, start: number) {
  performance.clearMeasures(name);
  performance.measure(name, { start, end: performance.now() });
}

export const objectKey = (object: TableName) =>
  JSON.stringify([object.schema, object.name]);

export const edgeKey = (relationship: Relationship) =>
  JSON.stringify([objectKey(relationship.source), relationship.name]);

export function relationshipPath(
  source: Point,
  target: Point,
  isLoop: boolean,
  offset: number,
) {
  const { x, y } = source;
  const { x: endX, y: endY } = target;
  const bend = 58;
  const height = isLoop ? -120 - offset : offset;
  return `M ${x},${y} C ${x + bend},${y + height} ${endX - bend},${endY + height} ${endX},${endY}`;
}

export function mapRelationshipPaths<T>(
  edges: Relationship[],
  map: (edge: Relationship, offset: number) => T,
) {
  const counts = new Map<string, number>();
  return edges.map((edge) => {
    const pair = JSON.stringify([
      objectKey(edge.source),
      objectKey(edge.target),
    ]);
    const count = counts.get(pair) ?? 0;
    counts.set(pair, count + 1);
    return map(edge, count * 24);
  });
}

export const qualifiedName = (object: TableName) =>
  `${object.schema}.${object.name}`;

export const originLabels: Record<Relationship["origin"], string> = {
  declared: "Declared",
  inferred: "Inferred",
  user_defined: "User-defined",
  unknown: "Unknown origin",
};

export const edgeStyles: Record<
  Relationship["origin"],
  { color: string; dash?: string }
> = {
  declared: { color: "#31824b" },
  inferred: { color: "#bd721e", dash: "8 4" },
  user_defined: { color: "#8b68c8", dash: "4 3" },
  unknown: { color: "#7b8498", dash: "2 4" },
};

export function relationshipStatus(relationship: Relationship) {
  const enforcement = {
    configured: "Enforcement configured",
    not_enforced: "Not enforced",
    unknown: "Enforcement unknown",
  }[relationship.enforcement];
  const cardinality = {
    exactly_one: "1 target per source",
    zero_or_one: "0–1 targets per source",
    unknown: "Cardinality unknown",
  }[relationship.cardinality];
  return `${originLabels[relationship.origin]} · ${enforcement}${relationship.validated === false ? " · Unvalidated" : ""} · ${cardinality}`;
}

export function diagramContent(graph: SchemaGraphCapture, scope: DiagramScope) {
  const tables = new Map(
    graph.tables.map((table) => [objectKey(table.object), table]),
  );
  const wanted = new Set(
    scope.mode === "schema"
      ? tables.keys()
      : scope.tables
          .filter((table) => tables.has(objectKey(table)))
          .map(objectKey),
  );
  const includes = (object: TableName) => wanted.has(objectKey(object));
  const edges = graph.relationships.filter(({ source, target }) =>
    scope.mode === "selected"
      ? includes(source) && includes(target)
      : includes(source) || includes(target),
  );
  const nodes = new Map(
    [...tables]
      .filter(([key]) => wanted.has(key))
      .map(([key, table]) => [key, { object: table.object, table }] as const),
  ) as Map<string, { object: SchemaGraphObject; table?: Table }>;

  for (const edge of edges) {
    for (const object of [edge.source, edge.target]) {
      const key = objectKey(object);
      if (!nodes.has(key)) nodes.set(key, { object, table: tables.get(key) });
    }
  }
  return { nodes: [...nodes.values()], edges };
}

export type DiagramContent = ReturnType<typeof diagramContent>;

export function indexDiagram(content: DiagramContent) {
  const tables = new Map(
    content.nodes.map((node) => [objectKey(node.object), node]),
  );
  const relationships = new Map(
    content.edges.map((edge) => [edgeKey(edge), edge]),
  );
  const neighbors = new Map<string, Set<string>>();
  const incident = new Map<string, Relationship[]>();
  const foreignColumns = new Map<string, Set<string>>();
  for (const edge of content.edges) {
    const source = objectKey(edge.source);
    const target = objectKey(edge.target);
    for (const [from, to] of source === target
      ? [[source, target]]
      : [
          [source, target],
          [target, source],
        ]) {
      const adjacent = neighbors.get(from) ?? new Set<string>();
      adjacent.add(to);
      neighbors.set(from, adjacent);
      const edges = incident.get(from) ?? [];
      edges.push(edge);
      incident.set(from, edges);
    }
    if (edge.origin === "declared") {
      const columns = foreignColumns.get(source) ?? new Set<string>();
      edge.columns.forEach(({ source }) => columns.add(source));
      foreignColumns.set(source, columns);
    }
  }
  const search = [...tables.entries()]
    .map(([id, node]) => ({
      id,
      object: node.object,
      name: node.object.name.toLowerCase(),
      qualified: qualifiedName(node.object).toLowerCase(),
    }))
    .sort(
      (a, b) =>
        a.name.localeCompare(b.name) || a.qualified.localeCompare(b.qualified),
    );
  return {
    content,
    tables,
    relationships,
    neighbors,
    incident,
    foreignColumns,
    search,
  };
}

export type DiagramIndex = ReturnType<typeof indexDiagram>;

export function searchTables(index: DiagramIndex, input: string) {
  const query = input.trim().toLowerCase();
  if (!query) return index.search;
  const matches = index.search.filter(({ qualified }) =>
    qualified.includes(query),
  );
  return matches.sort(
    (a, b) =>
      Number(b.name === query) - Number(a.name === query) ||
      Number(b.name.startsWith(query)) - Number(a.name.startsWith(query)),
  );
}

export function diagramView(
  index: DiagramIndex,
  schema: string,
  focus?: string,
) {
  const nearby =
    focus && index.tables.has(focus)
      ? new Set([focus, ...(index.neighbors.get(focus) ?? [])])
      : undefined;
  if (!schema && !nearby) return index.content;
  const visible = index.content.nodes.filter(({ object }) =>
    nearby ? nearby.has(objectKey(object)) : object.schema === schema,
  );
  const ids = new Set(visible.map(({ object }) => objectKey(object)));
  return {
    nodes: visible,
    edges: index.content.edges.filter(
      ({ source, target }) =>
        ids.has(objectKey(source)) && ids.has(objectKey(target)),
    ),
  };
}

export function columnKeys(
  table: Table | undefined,
  foreign: ReadonlySet<string> | undefined,
) {
  const keys = new Map<string, string[]>();
  function add(column: string, label: string) {
    const current = keys.get(column) ?? [];
    if (!current.includes(label)) keys.set(column, [...current, label]);
  }
  for (const key of table?.keys ?? []) {
    for (const column of key.columns)
      add(column, key.kind === "primary_key" ? "PK" : "UQ");
  }
  for (const column of foreign ?? []) add(column, "FK");
  return keys;
}

export function canvasColumns(
  table: Table | undefined,
  incident: Relationship[] | undefined,
  id: string,
  expanded: boolean,
) {
  const columns = table?.columns ?? [];
  if (expanded || columns.length <= previewColumns) return columns;
  const linked = new Set<string>();
  for (const edge of incident ?? []) {
    for (const pair of edge.columns) {
      if (objectKey(edge.source) === id) linked.add(pair.source);
      if (objectKey(edge.target) === id) linked.add(pair.target);
    }
  }
  const names = new Set(
    columns
      .filter(({ name }) => linked.has(name))
      .slice(0, previewColumns)
      .map(({ name }) => name),
  );
  for (const { name } of columns) {
    if (names.size >= previewColumns) break;
    names.add(name);
  }
  return columns.filter(({ name }) => names.has(name));
}

/** Order related tables together, seeding each component with its most connected table. */
export function layoutDiagram(
  nodes: DiagramContent["nodes"],
  neighbors?: DiagramIndex["neighbors"],
  previous: Record<string, Point> = {},
): Record<string, Point> {
  const ids = nodes.map(({ object }) => objectKey(object));
  if (ids.every((id) => previous[id])) {
    return ids.length === Object.keys(previous).length
      ? previous
      : Object.fromEntries(ids.map((id) => [id, previous[id]]));
  }
  const start = performance.now();
  const compare = (a: string, b: string) =>
    (neighbors?.get(b)?.size ?? 0) - (neighbors?.get(a)?.size ?? 0) ||
    a.localeCompare(b);
  ids.sort(compare);
  const remaining = new Set(ids);
  const ordered: string[] = [];
  for (const id of ids) {
    if (!remaining.delete(id)) continue;
    const queue = [id];
    for (let cursor = 0; cursor < queue.length; cursor++) {
      const next = queue[cursor];
      ordered.push(next);
      for (const neighbor of [...(neighbors?.get(next) ?? [])].sort(compare)) {
        if (remaining.delete(neighbor)) queue.push(neighbor);
      }
    }
  }

  const columns = Math.max(1, Math.ceil(Math.sqrt(ordered.length * 0.8)));
  const positions: Record<string, Point> = {};
  const preserved: Point[] = [];
  for (const id of ordered) {
    if (!previous[id]) continue;
    positions[id] = previous[id];
    preserved.push(previous[id]);
  }
  let slot = 0;
  for (const id of ordered) {
    if (positions[id]) continue;
    let point: Point;
    do {
      point = {
        x: 32 + (slot % columns) * 338,
        y: 35 + Math.floor(slot / columns) * 224,
      };
      slot++;
    } while (
      preserved.some(
        ({ x, y }) =>
          Math.abs(point.x - x) < tableWidth + 20 &&
          Math.abs(point.y - y) < 186,
      )
    );
    positions[id] = point;
  }
  recordDiagramMeasure(layoutMeasure, start);
  return positions;
}

export function restoreViewport(workspace: string, diagram: SavedDiagram) {
  try {
    const value = JSON.parse(
      localStorage.getItem(viewportKey(workspace, diagram.id)) ?? "null",
    ) as DiagramViewport | null;
    if (
      value &&
      Number.isFinite(value.x) &&
      Number.isFinite(value.y) &&
      value.zoom >= 0.06 &&
      value.zoom <= 2
    )
      return value;
  } catch {
    // The saved diagram still opens when webview storage is unavailable.
  }
  return diagram.viewport;
}

function viewportKey(workspace: string, id: string) {
  return `rowbeacon.erd.viewport.${JSON.stringify([workspace, id])}`;
}

export function rememberViewport(
  workspace: string,
  id: string,
  viewport: DiagramViewport,
) {
  try {
    localStorage.setItem(viewportKey(workspace, id), JSON.stringify(viewport));
  } catch {
    // The viewport remains available for the current session and snapshot.
  }
}

function storageKey(workspace: string, connection: string) {
  return `rowbeacon.erd.v1.${JSON.stringify([workspace, connection])}`;
}

export function readDiagrams(
  workspace: string,
  connection: string,
): SavedDiagram[] {
  const raw = localStorage.getItem(storageKey(workspace, connection));
  if (!raw) return [];
  const value: SavedDiagram[] = JSON.parse(raw);
  return value.filter(({ graph }) => graph.connectionId === connection);
}

export function writeDiagrams(
  workspace: string,
  connection: string,
  diagrams: SavedDiagram[],
) {
  localStorage.setItem(
    storageKey(workspace, connection),
    JSON.stringify(diagrams),
  );
}

export function erdHref(
  connection: string,
  database: string,
  scope: DiagramScope,
) {
  return `#/erd?${new URLSearchParams({
    connection,
    database,
    schema: scope.schema,
    mode: scope.mode,
    tables: JSON.stringify(scope.tables),
  })}`;
}

export function routeParams(hash: string) {
  return new URLSearchParams(hash.split("?")[1]);
}

export function explorerHref(connection: string, object: SchemaGraphObject) {
  return `#/data-explorer?${new URLSearchParams({
    connection,
    database: object.database,
    schema: object.schema,
    table: object.name,
    kind: object.kind,
  })}`;
}
