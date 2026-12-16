import { useEffect, useState } from "react";
import { Feedback } from "../../components/ui/WorkspaceControls";
import { databaseService, operationMessage } from "../database/service";
import type { DatabaseObject, TableStructure } from "../database/types";

export function TableInspector({
  id,
  database,
  object,
}: {
  id: string;
  database: string;
  object: DatabaseObject;
}) {
  const [structure, setStructure] = useState<TableStructure>();
  const [error, setError] = useState<string>();
  const [version, setVersion] = useState(0);

  useEffect(() => {
    let live = true;
    void databaseService.structure(id, database, object).then(
      (data) => {
        if (live) {
          setStructure(data);
          setError(undefined);
        }
      },
      (failure) => {
        if (live)
          setError(operationMessage(failure, "Could not read table metadata."));
      },
    );
    return () => {
      live = false;
    };
  }, [id, database, object, version]);

  if (error)
    return (
      <div className="grid gap-2 p-3">
        <Feedback message={error} error />
        <button
          type="button"
          className="w-fit text-xs text-workspace-emerald"
          onClick={() => {
            setError(undefined);
            setVersion(version + 1);
          }}
        >
          Retry
        </button>
      </div>
    );
  if (!structure)
    return (
      <p role="status" className="p-4 text-sm text-workspace-secondary">
        Reading table structure…
      </p>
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
              {["Column", "Type", "Nullable", "Default"].map((name) => (
                <th scope="col" key={name} className="p-2">
                  {name}
                </th>
              ))}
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
