import { listen } from "@tauri-apps/api/event";
import { ArrowUpRight, Copy, Download, Eye, Link2 } from "lucide-react";
import { useId, useRef, useState } from "react";
import { secondaryButton } from "../../components/ui/WorkspaceButtons";
import {
  Feedback,
  WorkspaceDialog,
} from "../../components/ui/WorkspaceControls";
import { databaseService, operationMessage } from "./service";
import type { DbValue, ResultData } from "./types";

export function cellText(cell: DbValue) {
  if (cell.kind === "null") return null;
  if (cell.kind === "binary")
    return `${cell.previewBase64} · ${cell.byteLength} bytes (Base64 preview)`;
  return String(cell.value);
}

const rowHeight = 32;
const renderedRows = 50;

export interface CellAction {
  label: string;
  select: () => void;
}

export function ResultTable({
  result,
  label,
  columns = result.columns.map((_, index) => index),
  offset = 0,
  relatedColumns,
  cellActions,
}: {
  result: ResultData;
  label: string;
  columns?: number[];
  offset?: number;
  relatedColumns?: ReadonlySet<string>;
  cellActions?: (row: DbValue[], column: string) => CellAction[];
}) {
  const [start, setStart] = useState(0);
  const [selected, setSelected] = useState<number[]>([]);
  const [widths, setWidths] = useState<Record<number, number>>({});
  const [inspection, inspect] = useState<{
    cell: DbValue;
    column: string;
    actions: CellAction[];
  }>();
  const [exportId, setExportId] = useState<string>();
  const [progress, setProgress] = useState(0);
  const [notice, setNotice] = useState<{ text: string; error?: boolean }>();
  const [allColumns, setAllColumns] = useState(false);
  const exportBusy = useRef(false);
  const inspectionId = useId();

  async function copy(text: string) {
    try {
      await navigator.clipboard.writeText(text);
      setNotice({ text: "Cell copied." });
    } catch {
      setNotice({ text: "Could not copy to the clipboard.", error: true });
    }
  }

  async function exportRows(format: "csv" | "json") {
    if (exportBusy.current) return;
    exportBusy.current = true;
    const id = crypto.randomUUID();
    setExportId(id);
    setProgress(0);
    setNotice(undefined);
    let unlisten: (() => void) | undefined;
    try {
      unlisten = await listen<{ id: string; written: number; total: number }>(
        "query-export-progress",
        ({ payload }) => {
          if (payload.id === id) setProgress(payload.written);
        },
      );
      const fields = allColumns
        ? result.columns.map((_, index) => index)
        : columns;
      const selectedRows = selected.length
        ? result.rows.filter((_, index) => selected.includes(index))
        : result.rows;
      const saved = await databaseService.exportResults({
        id,
        format,
        columns: fields.map((index) => result.columns[index].name),
        rows: selectedRows.map((row) => fields.map((index) => row[index])),
      });
      if (saved) setNotice({ text: "Results exported." });
    } catch (error) {
      setNotice({
        text: operationMessage(error, "Could not export results."),
        error: true,
      });
    } finally {
      unlisten?.();
      exportBusy.current = false;
      setExportId(undefined);
    }
  }

  if (!columns.length)
    return (
      <p className="p-6 text-center text-sm text-workspace-secondary">
        No visible columns.
      </p>
    );
  const first = Math.min(start, Math.max(0, result.rows.length - 1));
  const last = Math.min(result.rows.length, first + renderedRows);

  return (
    <>
      <div className="flex flex-wrap items-center gap-2 border-b border-workspace-border p-2 text-xs">
        <span className="mr-auto text-workspace-secondary">
          {selected.length
            ? `${selected.length} selected`
            : `${result.rows.length} rows`}
        </span>
        <label className="flex items-center gap-1">
          <input
            type="checkbox"
            checked={allColumns}
            onChange={(event) => setAllColumns(event.target.checked)}
          />
          Export all columns
        </label>
        {exportId ? (
          <button
            type="button"
            className={secondaryButton}
            onClick={() =>
              void databaseService.cancelExport(exportId).catch((error) =>
                setNotice({
                  text: operationMessage(error, "Could not cancel export."),
                  error: true,
                }),
              )
            }
          >
            Cancel export · {progress} written
          </button>
        ) : (
          (["csv", "json"] as const).map((format) => (
            <button
              type="button"
              key={format}
              className={secondaryButton}
              onClick={() => void exportRows(format)}
            >
              <Download size={13} /> {format.toUpperCase()}
            </button>
          ))
        )}
      </div>
      {notice && (
        <div className="p-2">
          <Feedback message={notice.text} error={notice.error} />
        </div>
      )}
      <div
        tabIndex={0}
        aria-label={label}
        className="max-h-[min(50dvh,28rem)] overflow-auto focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-workspace-emerald"
        onScroll={(event) =>
          setStart(
            Math.max(
              0,
              Math.floor(event.currentTarget.scrollTop / rowHeight) - 5,
            ),
          )
        }
      >
        <table
          aria-label={label}
          aria-rowcount={result.rows.length + 1}
          className="min-w-full table-fixed border-separate border-spacing-0 text-left text-xs"
        >
          <thead className="sticky top-0 z-10 bg-workspace-elevated">
            <tr>
              <th
                scope="col"
                className="w-24 border-b border-workspace-border p-2"
              >
                <input
                  type="checkbox"
                  aria-label="Select all loaded rows"
                  checked={
                    result.rows.length > 0 &&
                    selected.length === result.rows.length
                  }
                  onChange={(event) =>
                    setSelected(
                      event.target.checked
                        ? result.rows.map((_, index) => index)
                        : [],
                    )
                  }
                />{" "}
                #
              </th>
              {columns.map((index) => (
                <th
                  scope="col"
                  key={index}
                  style={{
                    width: widths[index] ?? 160,
                    minWidth: widths[index] ?? 160,
                  }}
                  className="relative border-b border-workspace-border px-3 py-2 font-semibold"
                >
                  <span
                    className="flex min-w-0 items-center gap-1"
                    title={result.columns[index].typeName}
                  >
                    <span className="truncate">
                      {result.columns[index].name}
                    </span>
                    {relatedColumns?.has(result.columns[index].name) && (
                      <span
                        title="Foreign key"
                        className="shrink-0 text-workspace-emerald"
                      >
                        <Link2 size={12} aria-hidden="true" />
                        <span className="sr-only"> (foreign key)</span>
                      </span>
                    )}
                  </span>
                  <span
                    role="separator"
                    aria-orientation="vertical"
                    aria-label={`Resize ${result.columns[index].name}`}
                    className="absolute inset-y-0 right-0 w-2 cursor-col-resize touch-none hover:bg-workspace-border"
                    tabIndex={0}
                    onKeyDown={(event) => {
                      if (
                        event.key !== "ArrowLeft" &&
                        event.key !== "ArrowRight"
                      )
                        return;
                      event.preventDefault();
                      setWidths((current) => ({
                        ...current,
                        [index]: Math.min(
                          680,
                          Math.max(
                            74,
                            (current[index] ?? 160) +
                              (event.key === "ArrowRight" ? 16 : -16),
                          ),
                        ),
                      }));
                    }}
                    onPointerDown={(event) =>
                      event.currentTarget.setPointerCapture(event.pointerId)
                    }
                    onPointerMove={(event) => {
                      if (
                        !event.currentTarget.hasPointerCapture(event.pointerId)
                      )
                        return;
                      const left =
                        event.currentTarget.parentElement?.getBoundingClientRect()
                          .left ?? 0;
                      setWidths((current) => ({
                        ...current,
                        [index]: Math.min(
                          680,
                          Math.max(74, event.clientX - left),
                        ),
                      }));
                    }}
                  />
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {first > 0 && (
              <tr aria-hidden="true" style={{ height: first * rowHeight }}>
                <td colSpan={columns.length + 1} />
              </tr>
            )}
            {result.rows.slice(first, last).map((row, position) => {
              const index = first + position;
              return (
                <tr
                  key={index}
                  aria-rowindex={index + 2}
                  className="h-8 odd:bg-workspace-panel/45 hover:bg-workspace-elevated/65"
                >
                  <td className="whitespace-nowrap border-b border-workspace-border/60 px-2 text-workspace-muted">
                    <input
                      type="checkbox"
                      aria-label={`Select row ${index + offset + 1}`}
                      checked={selected.includes(index)}
                      onChange={(event) =>
                        setSelected((current) =>
                          event.target.checked
                            ? [...current, index]
                            : current.filter((item) => item !== index),
                        )
                      }
                    />{" "}
                    {index + offset + 1}
                  </td>
                  {columns.map((column) => {
                    const name = result.columns[column].name;
                    const cell = row[column];
                    const actions = cellActions?.(row, name) ?? [];
                    const direct =
                      actions.length === 1 ? actions[0] : undefined;
                    const details = () =>
                      inspect({ cell, column: name, actions });
                    return (
                      <td
                        key={column}
                        className="max-w-0 border-b border-workspace-border/60 px-3 font-mono"
                      >
                        <div className="flex min-w-0 items-center gap-1">
                          <button
                            type="button"
                            title={
                              direct?.label ??
                              (actions.length
                                ? "Choose a relationship"
                                : undefined)
                            }
                            onClick={direct?.select ?? details}
                            className={`flex min-w-0 flex-1 cursor-pointer items-center gap-1 whitespace-pre text-left ${actions.length ? "text-workspace-emerald underline underline-offset-2" : ""}`}
                          >
                            <span className="truncate">
                              {cellText(cell) ?? (
                                <span className="italic text-workspace-muted">
                                  NULL
                                </span>
                              )}
                            </span>
                            {actions.length > 0 && (
                              <ArrowUpRight
                                size={12}
                                className="shrink-0"
                                aria-hidden="true"
                              />
                            )}
                            {direct && (
                              <span className="sr-only"> {direct.label}</span>
                            )}
                          </button>
                          {direct && (
                            <button
                              type="button"
                              title={`Inspect ${name}`}
                              aria-label={`Inspect ${name}`}
                              className="shrink-0 rounded p-0.5 text-workspace-secondary hover:text-workspace-text"
                              onClick={details}
                            >
                              <Eye size={12} aria-hidden="true" />
                            </button>
                          )}
                        </div>
                      </td>
                    );
                  })}
                </tr>
              );
            })}
            {last < result.rows.length && (
              <tr
                aria-hidden="true"
                style={{ height: (result.rows.length - last) * rowHeight }}
              >
                <td colSpan={columns.length + 1} />
              </tr>
            )}
          </tbody>
        </table>
        {!result.rows.length && (
          <p className="p-6 text-center text-sm text-workspace-secondary">
            No rows returned.
          </p>
        )}
      </div>
      {inspection && (
        <WorkspaceDialog
          title={inspection.column}
          close={() => inspect(undefined)}
        >
          <div className="grid gap-3 p-4">
            <pre
              id={inspectionId}
              className="max-h-84 overflow-auto whitespace-pre-wrap break-all text-xs"
            >
              {cellText(inspection.cell) ?? "NULL"}
            </pre>
            {inspection.cell.kind === "text" && inspection.cell.truncated && (
              <p className="text-xs text-workspace-muted">
                Preview of {inspection.cell.length.toLocaleString()} UTF-8
                bytes.
              </p>
            )}
            {inspection.actions.length > 0 && (
              <div className="flex flex-wrap gap-2">
                {inspection.actions.map((action, index) => (
                  <button
                    key={index}
                    type="button"
                    className={secondaryButton}
                    onClick={() => {
                      inspect(undefined);
                      action.select();
                    }}
                  >
                    <ArrowUpRight size={14} /> {action.label}
                  </button>
                ))}
              </div>
            )}
            <button
              type="button"
              aria-describedby={inspectionId}
              className={secondaryButton}
              onClick={() => void copy(cellText(inspection.cell) ?? "NULL")}
            >
              <Copy size={14} /> Copy cell
            </button>
          </div>
        </WorkspaceDialog>
      )}
    </>
  );
}
