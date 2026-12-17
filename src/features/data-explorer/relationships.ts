import type {
  BrowseOptions,
  ColumnMeta,
  DatabaseObject,
  DbValue,
  TableStructure,
} from "../database/types";

export type Relationship = TableStructure["relationships"][number];
export type RelationshipFilters = NonNullable<BrowseOptions["filters"]>;

const browsableKinds = new Set([
  "table",
  "foreign_table",
  "view",
  "materialized_view",
]);

export function isBrowsableObject(object: Pick<DatabaseObject, "kind">) {
  return browsableKinds.has(object.kind);
}

export function browsableObjectsInSchema(
  objects: DatabaseObject[],
  schema: string,
) {
  return objectsInSchema(objects, schema).filter(isBrowsableObject);
}

export function objectsInSchema<T extends Pick<DatabaseObject, "schema">>(
  objects: T[],
  schema: string,
) {
  return schema
    ? objects.filter((object) => object.schema === schema)
    : objects;
}

function exactKeyValue(cell: DbValue | undefined) {
  if (!cell || cell.kind === "null" || cell.kind === "binary") return undefined;
  if (cell.kind === "text" && cell.truncated) return undefined;
  if (cell.kind === "json" || cell.kind === "other") return undefined;
  const value = String(cell.value);
  if (value.includes("\0") || new TextEncoder().encode(value).length > 4096)
    return undefined;
  return value;
}

export function filterForRelationship(
  relationship: Relationship,
  columns: ColumnMeta[],
  row: DbValue[],
): RelationshipFilters | undefined {
  const { sourceColumns, targetColumns } = relationship;
  if (
    !sourceColumns.length ||
    sourceColumns.length !== targetColumns.length ||
    sourceColumns.length > 16
  ) {
    return undefined;
  }

  const filters: RelationshipFilters = [];
  for (const [index, source] of sourceColumns.entries()) {
    const cell = row[columns.findIndex(({ name }) => name === source)];
    const value = exactKeyValue(cell);
    if (value === undefined) return undefined;
    filters.push({ column: targetColumns[index], operator: "eq", value });
  }
  return filters;
}

export function referencesFrom(
  object: Pick<DatabaseObject, "schema" | "name">,
  relationship: Relationship,
) {
  return (
    relationship.sourceSchema === object.schema &&
    relationship.sourceTable === object.name
  );
}
