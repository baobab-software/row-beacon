import { ArrowUpRight } from "lucide-react";
import { secondaryButton } from "../../components/ui/WorkspaceButtons";
import type { TableStructure } from "../database/types";
import { referencesFrom } from "./relationships";

export function TableInspector({
  structure,
  openRelated,
}: {
  structure: TableStructure;
  openRelated: (schema: string, table: string) => void;
}) {
  const outgoing = structure.relationships.filter((relationship) =>
    referencesFrom(structure.object, relationship),
  );
  return (
    <div className="grid gap-4 p-4 text-xs">
      <div>
        <h3 className="text-base font-semibold">
          {structure.object.schema}.{structure.object.name}
        </h3>
        <p className="text-workspace-secondary">
          {structure.object.kind.replace(/_/g, " ")} ·{" "}
          {structure.statistics.estimatedRows?.toLocaleString() ?? "Unknown"}{" "}
          estimated rows
          {structure.statistics.totalBytes !== null &&
            ` · ${structure.statistics.totalBytes.toLocaleString()} bytes`}
          {structure.statistics.lastAnalyze &&
            ` · analyzed ${structure.statistics.lastAnalyze}`}
        </p>
      </div>
      <div className="overflow-x-auto">
        <h4 className="mb-2 font-semibold">Columns</h4>
        <table className="w-full text-left">
          <thead className="bg-workspace-elevated">
            <tr>
              {["Column", "Type", "Nullable", "Default", "References"].map(
                (name) => (
                  <th scope="col" key={name} className="p-2">
                    {name}
                  </th>
                ),
              )}
            </tr>
          </thead>
          <tbody>
            {structure.columns.map((column) => (
              <tr
                key={column.name}
                className="border-b border-workspace-border"
              >
                <td className="p-2">
                  {column.name}
                  {column.isPrimaryKey && " · PK"}
                </td>
                <td className="p-2 font-mono">{column.dataType}</td>
                <td className="p-2">{column.nullable ? "Yes" : "No"}</td>
                <td className="p-2 font-mono">{column.defaultValue ?? "—"}</td>
                <td className="p-2 font-mono">
                  {outgoing
                    .filter((item) => item.sourceColumns.includes(column.name))
                    .map((item) => (
                      <button
                        key={item.id}
                        type="button"
                        className={`mr-1 mb-1 ${secondaryButton}`}
                        onClick={() =>
                          openRelated(item.targetSchema, item.targetTable)
                        }
                      >
                        <ArrowUpRight size={12} aria-hidden="true" />
                        {item.targetSchema}.{item.targetTable}.
                        {
                          item.targetColumns[
                            item.sourceColumns.indexOf(column.name)
                          ]
                        }
                      </button>
                    ))}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      {(
        [
          ["Constraints", structure.constraints],
          ["Indexes", structure.indexes],
        ] as const
      ).map(([label, items]) => (
        <div key={label}>
          <h4 className="mb-2 font-semibold">{label}</h4>
          {items.length ? (
            <ul className="grid gap-1">
              {items.map((item) => (
                <li
                  key={item.name}
                  className="rounded border border-workspace-border p-2"
                >
                  <strong>{item.name}</strong>{" "}
                  <code className="break-all text-workspace-secondary">
                    {item.definition}
                  </code>
                </li>
              ))}
            </ul>
          ) : (
            <p className="text-workspace-muted">None</p>
          )}
        </div>
      ))}
      <div>
        <h4 className="mb-2 font-semibold">Relationships</h4>
        {structure.relationships.length ? (
          <ul className="grid gap-1">
            {structure.relationships.map((item) => (
              <li
                key={item.id}
                className="rounded border border-workspace-border p-2"
              >
                <strong>{item.constraintName}</strong>
                <p className="mt-1 break-all font-mono text-workspace-secondary">
                  {item.sourceSchema}.{item.sourceTable} (
                  {item.sourceColumns.join(", ")}) → {item.targetSchema}.
                  {item.targetTable} ({item.targetColumns.join(", ")})
                </p>
                <button
                  type="button"
                  className={`mt-2 ${secondaryButton}`}
                  onClick={() => {
                    const fromHere = referencesFrom(structure.object, item);
                    openRelated(
                      fromHere ? item.targetSchema : item.sourceSchema,
                      fromHere ? item.targetTable : item.sourceTable,
                    );
                  }}
                >
                  <ArrowUpRight size={12} aria-hidden="true" />
                  {referencesFrom(structure.object, item)
                    ? "Open referenced table"
                    : "Open referencing table"}
                </button>
              </li>
            ))}
          </ul>
        ) : (
          <p className="text-workspace-muted">None</p>
        )}
      </div>
      {structure.definition && (
        <div>
          <h4 className="mb-2 font-semibold">Definition</h4>
          <pre className="overflow-auto whitespace-pre-wrap rounded bg-workspace-elevated p-3">
            {structure.definition}
          </pre>
        </div>
      )}
    </div>
  );
}
