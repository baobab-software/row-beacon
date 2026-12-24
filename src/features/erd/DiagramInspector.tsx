import { PanelRightClose, Table2 } from "lucide-react";
import { useId, useMemo, useState, type ReactNode } from "react";
import {
  IconButton,
  secondaryButton,
} from "../../components/ui/WorkspaceButtons";
import {
  columnKeys,
  previewColumns,
  edgeKey,
  edgeStyles,
  explorerHref,
  objectKey,
  originLabels,
  qualifiedName,
  relationshipStatus,
  type DiagramIndex,
  type Relationship,
} from "./model";

type Tab = "Columns" | "Relationships";

export function DiagramInspector({
  index,
  tableId,
  relationshipId,
  connectionId,
  focused,
  expanded,
  toggleExpanded,
  focusTable,
  jump,
  selectRelationship,
  collapse,
  investigation,
}: {
  index: DiagramIndex;
  tableId: string;
  relationshipId: string;
  connectionId: string;
  focused: boolean;
  expanded: boolean;
  toggleExpanded: () => void;
  focusTable: () => void;
  jump: (id: string) => void;
  selectRelationship: (id: string) => void;
  collapse: () => void;
  investigation: ReactNode;
}) {
  const [tab, setTab] = useState<Tab>("Columns");
  const tabs = useId();
  const selected = index.tables.get(tableId);
  const edges = index.incident.get(tableId) ?? [];
  const activeTab = relationshipId ? "Relationships" : tab;
  const keys = useMemo(
    () => columnKeys(selected?.table, index.foreignColumns.get(tableId)),
    [selected?.table, index.foreignColumns, tableId],
  );

  function renderRelationship(edge: Relationship) {
    const id = edgeKey(edge);
    const fromHere = objectKey(edge.source) === tableId;
    const related = fromHere ? edge.target : edge.source;
    return (
      <li
        key={id}
        className={`rounded border border-workspace-border p-2 ${relationshipId === id ? "bg-workspace-elevated" : ""}`}
      >
        <button
          className="w-full break-all text-left font-semibold"
          aria-pressed={relationshipId === id}
          onClick={() => selectRelationship(id)}
        >
          {edge.name}
        </button>
        <p className="my-0.5 break-all text-workspace-secondary">
          {relationshipStatus(edge)}
        </p>
        <ul className="break-all font-mono">
          {edge.columns.map(({ source, target }, position) => (
            <li key={position}>
              {source} → {target}
            </li>
          ))}
        </ul>
        <button
          className={`${secondaryButton} mt-1 break-all`}
          onClick={() => jump(objectKey(related))}
        >
          {qualifiedName(related)}
        </button>
      </li>
    );
  }

  return (
    <aside className="erd-inspector text-xs" aria-label="Diagram inspector">
      <div className="mb-2 flex items-center justify-between">
        <h2 className="text-sm font-semibold">Table details</h2>
        <IconButton
          icon={PanelRightClose}
          label="Collapse inspector"
          onClick={collapse}
        />
      </div>
      {selected ? (
        <>
          <div className="flex items-start gap-2 py-1">
            <Table2 size={16} className="mt-0.5 shrink-0" aria-hidden="true" />
            <div className="min-w-0">
              <h3 className="break-all text-sm font-semibold">
                {selected.object.name}
              </h3>
              <p className="break-all text-workspace-secondary">
                {selected.object.schema}
              </p>
            </div>
          </div>
          <div
            role="tablist"
            aria-label="Table metadata"
            className="my-2 flex gap-1 border-b border-workspace-border pb-1"
            onKeyDown={(event) => {
              if (
                !["ArrowLeft", "ArrowRight", "Home", "End"].includes(event.key)
              )
                return;
              event.preventDefault();
              const next =
                event.key === "Home"
                  ? "Columns"
                  : event.key === "End"
                    ? "Relationships"
                    : activeTab === "Columns"
                      ? "Relationships"
                      : "Columns";
              setTab(next);
              if (next === "Columns") selectRelationship("");
              document.getElementById(`${tabs}-${next}`)?.focus();
            }}
          >
            {(["Columns", "Relationships"] as const).map((name) => (
              <button
                key={name}
                id={`${tabs}-${name}`}
                role="tab"
                type="button"
                aria-selected={activeTab === name}
                aria-controls={`${tabs}-panel`}
                tabIndex={activeTab === name ? 0 : -1}
                className="rounded-md px-2.5 py-1.5 font-semibold aria-selected:bg-workspace-accent/25"
                onClick={() => {
                  setTab(name);
                  if (name === "Columns") selectRelationship("");
                }}
              >
                {name}
              </button>
            ))}
          </div>
          <div
            role="tabpanel"
            tabIndex={0}
            id={`${tabs}-panel`}
            aria-labelledby={`${tabs}-${activeTab}`}
          >
            {activeTab === "Columns" ? (
              selected.table ? (
                <div className="overflow-hidden rounded-md border border-workspace-border">
                  <table className="w-full table-fixed text-left">
                    <thead className="bg-workspace-elevated">
                      <tr>
                        <th className="px-2 py-1.5">Column</th>
                        <th className="px-2 py-1.5">Type</th>
                        <th className="w-14 px-2 py-1.5">Key</th>
                      </tr>
                    </thead>
                    <tbody>
                      {selected.table.columns.map((column) => (
                        <tr
                          key={column.name}
                          className="border-t border-workspace-border font-mono"
                        >
                          <td
                            className="break-all px-2 py-1.5"
                            title={column.nullable ? "Nullable" : "Required"}
                          >
                            {column.name}
                          </td>
                          <td className="break-all px-2 py-1.5 text-workspace-secondary">
                            {column.dataType}
                          </td>
                          <td className="px-2 py-1.5">
                            <span className="erd-key">
                              {keys.get(column.name)?.join("/") ?? "–"}
                            </span>
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              ) : (
                <p className="text-workspace-secondary">
                  Column metadata is outside this capture’s schema scope.
                </p>
              )
            ) : edges.length ? (
              <ul className="grid gap-1">{edges.map(renderRelationship)}</ul>
            ) : (
              <p className="text-workspace-secondary">
                No captured relationships.
              </p>
            )}
          </div>
          <div className="erd-actions mt-2 flex flex-wrap gap-1">
            <button
              className={secondaryButton}
              aria-pressed={focused}
              onClick={focusTable}
            >
              {focused ? "Exit table focus" : "Focus on this table"}
            </button>
            {(selected.table?.columns.length ?? 0) > previewColumns && (
              <button
                className={secondaryButton}
                aria-pressed={expanded}
                onClick={toggleExpanded}
              >
                {expanded ? "Collapse canvas columns" : "Expand canvas columns"}
              </button>
            )}
            <a
              className={secondaryButton}
              href={explorerHref(connectionId, selected.object)}
            >
              Open table details
            </a>
          </div>
        </>
      ) : (
        <p className="py-2 text-workspace-secondary">
          Select a table to inspect its columns and relationships.
        </p>
      )}
      <section
        className="my-3 grid gap-2 border-y border-workspace-border py-3"
        aria-label="Relationship legend"
      >
        <h3 className="font-semibold">Relationship legend</h3>
        <ul className="grid grid-cols-2 gap-1.5">
          {(Object.keys(originLabels) as Relationship["origin"][]).map(
            (origin) => (
              <li
                key={origin}
                className="flex items-center gap-1.5 text-workspace-secondary"
              >
                <svg width="20" height="8" aria-hidden="true">
                  <path
                    d="M0 4h20"
                    strokeWidth="2"
                    stroke={edgeStyles[origin].color}
                    strokeDasharray={edgeStyles[origin].dash}
                  />
                </svg>
                {originLabels[origin]}
              </li>
            ),
          )}
        </ul>
      </section>
      {investigation}
    </aside>
  );
}
