import { useEffect, useRef, useState } from "react";
import { secondaryButton } from "../../components/ui/WorkspaceButtons";
import {
  Feedback,
  fieldControl,
  primaryButton,
  WorkspaceDialog,
  WorkspaceSelect,
} from "../../components/ui/WorkspaceControls";
import { cellText, ResultTable } from "../database/ResultTable";
import { operationMessage } from "../database/service";
import {
  evidence,
  sensitivities,
  sensitivityHint,
  sensitivityLabel,
  type Sensitivity,
  type SensitivitySuggestion,
} from "../evidence/service";
import {
  investigations,
  recordLabel,
  type Investigation,
  type RecordPage,
  type RecordRef,
  type RecordRequest,
} from "./service";

function recordId(record: RecordRef) {
  return JSON.stringify(record);
}

export function InvestigationRecords({
  item,
  mode,
  connected,
  databaseName,
  initial,
}: {
  item: Investigation;
  mode: "records" | "timeline";
  connected: boolean;
  databaseName: string;
  initial?: RecordRef;
}) {
  const [page, setPage] = useState<RecordPage>();
  const [request, setRequest] = useState<RecordRequest>();
  const [trail, setTrail] = useState<RecordRef[]>(initial ? [initial] : []);
  const [inspected, setInspected] = useState<RecordPage>();
  const [nodes, setNodes] = useState<RecordRef[]>(initial ? [initial] : []);
  const [edges, setEdges] = useState<
    { source: string; target: string; label: string }[]
  >([]);
  const [selected, choose] = useState<RecordRef | undefined>(initial);
  const [bookmarked, setBookmarked] = useState<string>();
  const [error, setError] = useState<string>();
  const [comparison, compare] = useState<{
    record: RecordRef;
    data: RecordPage["data"];
  }>();
  const [eventLabel, setEventLabel] = useState("");
  const [loading, setLoading] = useState(false);
  const [zoom, setZoom] = useState(1);
  const [graphSearch, setGraphSearch] = useState("");
  const [captureOpen, setCaptureOpen] = useState(false);
  const [captureTitle, setCaptureTitle] = useState("");
  const [captureDescription, setCaptureDescription] = useState("");
  const [captureSensitivity, setCaptureSensitivity] =
    useState<Sensitivity>("unclassified");
  const [suggestions, setSuggestions] = useState<SensitivitySuggestion[]>([]);
  const [capturing, setCapturing] = useState(false);
  const [notice, setNotice] = useState<string>();
  const sequence = useRef(0);

  useEffect(() => {
    if (!initial || !connected) return;
    let live = true;
    void investigations
      .records(item.id, { action: "inspect", record: initial })
      .then(
        (result) => {
          if (live) setInspected(result);
        },
        (failure) => {
          if (live)
            setError(
              operationMessage(
                failure,
                "Could not inspect the bookmarked record.",
              ),
            );
        },
      );
    return () => {
      live = false;
    };
  }, [initial, connected, item.id]);

  async function load(next: RecordRequest) {
    const revision = ++sequence.current;
    setLoading(true);
    setError(undefined);
    try {
      const loaded = await investigations.records(item.id, next);
      if (sequence.current !== revision) return;
      if (next.action === "inspect") {
        setInspected(loaded);
      } else {
        setPage(loaded);
        setRequest(next);
      }
    } catch (failure) {
      if (sequence.current === revision)
        setError(operationMessage(failure, "Could not load records."));
    } finally {
      if (sequence.current === revision) setLoading(false);
    }
  }

  function focus(record: RecordRef, append = true) {
    choose(record);
    setInspected(undefined);
    setBookmarked(undefined);
    if (append) setTrail((current) => [...current.slice(-11), record]);
    setNodes((current) =>
      current.some((node) => recordId(node) === recordId(record)) ||
      current.length >= 100
        ? current
        : [...current, record],
    );
    void load({ action: "inspect", record });
  }

  function openRecord(record: RecordRef) {
    if (request?.action === "related") {
      const from = recordId(request.record);
      const to = recordId(record);
      if (nodes.length >= 100 && !nodes.some((node) => recordId(node) === to)) {
        setError(
          "The graph has reached 100 nodes. Clear it to explore another branch.",
        );
        return;
      }
      const edge = {
        source: from,
        target: to,
        label: request.relationshipId.split("/").slice(-1).join(""),
      };
      setEdges((current) =>
        current.some(
          (item) =>
            item.source === from &&
            item.target === to &&
            item.label === edge.label,
        ) || current.length >= 200
          ? current
          : [...current, edge],
      );
    }
    focus(record);
  }

  return (
    <section className="grid gap-3">
      <form
        className="flex flex-wrap items-end gap-2"
        onSubmit={(event) => {
          event.preventDefault();
          const fields = new FormData(event.currentTarget);
          const value = (name: string) => String(fields.get(name) ?? "").trim();
          const source = {
            database: value("database"),
            schema: value("schema"),
            table: value("table"),
            offset: 0,
          };
          if (mode === "timeline") setEventLabel(value("label"));
          void load(
            mode === "timeline"
              ? {
                  ...source,
                  action: "timeline",
                  timestamp: value("column"),
                  from: value("from") || undefined,
                  until: value("until") || undefined,
                  descending: value("order") === "latest",
                }
              : {
                  ...source,
                  action: "search",
                  column: value("column"),
                  value: value("value"),
                  text: value("match") === "text",
                },
          );
        }}
      >
        <label className="grid gap-1 text-xs">
          Database
          <input
            name="database"
            required
            defaultValue={databaseName}
            className={fieldControl}
          />
        </label>
        <label className="grid gap-1 text-xs">
          Schema
          <input
            name="schema"
            required
            defaultValue="public"
            className={fieldControl}
          />
        </label>
        <label className="grid gap-1 text-xs">
          Table
          <input name="table" required className={fieldControl} />
        </label>
        <label className="grid gap-1 text-xs">
          {mode === "timeline" ? "Timestamp column" : "Matching column"}
          <input name="column" required className={fieldControl} />
        </label>
        {mode === "timeline" && (
          <>
            <label className="grid gap-1 text-xs">
              From (inclusive)
              <input type="date" name="from" className={fieldControl} />
            </label>
            <label className="grid gap-1 text-xs">
              Until (exclusive)
              <input type="date" name="until" className={fieldControl} />
            </label>
            <label className="grid gap-1 text-xs">
              Event label column
              <input name="label" className={fieldControl} />
            </label>
            <label className="grid gap-1 text-xs">
              Order
              <WorkspaceSelect name="order">
                <option value="oldest">Oldest first</option>
                <option value="latest">Newest first</option>
              </WorkspaceSelect>
            </label>
          </>
        )}
        {mode === "records" && (
          <>
            <label className="grid gap-1 text-xs">
              Value
              <input
                name="value"
                required
                maxLength={4096}
                className={fieldControl}
              />
            </label>
            <label className="grid gap-1 text-xs">
              Match
              <WorkspaceSelect name="match">
                <option value="exact">Exact</option>
                <option value="text">Contains text</option>
              </WorkspaceSelect>
            </label>
          </>
        )}
        <button
          type="submit"
          className={primaryButton}
          disabled={!connected || loading}
        >
          {mode === "timeline" ? "Load database events" : "Search table"}
        </button>
        {loading && (
          <button
            type="button"
            className={secondaryButton}
            onClick={() => {
              sequence.current++;
              setLoading(false);
            }}
          >
            Dismiss request
          </button>
        )}
      </form>
      {mode === "timeline" && (
        <p className="text-xs text-workspace-secondary">
          Dates come from the selected database column. Timestamps without a
          time zone retain their database-local value.
        </p>
      )}
      {error && <Feedback message={error} error />}
      {page && (
        <>
          <ResultTable
            key={JSON.stringify(request)}
            label={mode === "timeline" ? "Database events" : "Matching records"}
            result={page.data}
            offset={page.data.offset}
          />
          <div className="flex flex-wrap gap-1">
            {page.records.map((record, index) =>
              record ? (
                <button
                  type="button"
                  key={index}
                  onClick={() => openRecord(record)}
                  className={secondaryButton}
                >
                  {page.data.columns.some(({ name }) => name === eventLabel)
                    ? cellText(
                        page.data.rows[index][
                          page.data.columns.findIndex(
                            ({ name }) => name === eventLabel,
                          )
                        ],
                      ) || `Inspect row ${page.data.offset + index + 1}`
                    : `Inspect row ${page.data.offset + index + 1}`}
                </button>
              ) : (
                <span
                  key={index}
                  className="p-2 text-xs text-workspace-secondary"
                >
                  Row {page.data.offset + index + 1} has no supported unique key
                </span>
              ),
            )}
            {request && request.action !== "inspect" && (
              <>
                <button
                  type="button"
                  disabled={loading || request.offset === 0}
                  className={secondaryButton}
                  onClick={() =>
                    void load({
                      ...request,
                      offset: Math.max(0, request.offset - 25),
                    })
                  }
                >
                  Previous page
                </button>
                <button
                  type="button"
                  disabled={loading || !page.data.hasMore}
                  className={secondaryButton}
                  onClick={() =>
                    void load({
                      ...request,
                      offset: request.offset + page.data.rows.length,
                    })
                  }
                >
                  Next page
                </button>
              </>
            )}
          </div>
        </>
      )}
      {selected && (
        <section className="grid min-w-0 gap-3 rounded-xl border border-workspace-border bg-workspace-card p-3">
          <nav aria-label="Record breadcrumbs" className="flex flex-wrap gap-1">
            {trail.map((record, index) => (
              <button
                type="button"
                key={index}
                className={secondaryButton}
                onClick={() => {
                  setTrail(trail.slice(0, index + 1));
                  focus(record, false);
                }}
              >
                {recordLabel(record)}
              </button>
            ))}
          </nav>
          <h3 className="font-semibold">{recordLabel(selected)}</h3>
          {inspected &&
            (inspected.data.rows.length === 0 ? (
              <Feedback message="This record is no longer available." />
            ) : (
              <>
                <div className="flex gap-2">
                  <button
                    type="button"
                    className={secondaryButton}
                    onClick={() =>
                      compare({ record: selected, data: inspected.data })
                    }
                  >
                    Pin for comparison
                  </button>
                  {comparison && (
                    <button
                      type="button"
                      className={secondaryButton}
                      onClick={() => compare(undefined)}
                    >
                      Clear comparison
                    </button>
                  )}
                </div>
                {comparison &&
                  recordId(comparison.record) !== recordId(selected) && (
                    <div className="grid gap-2 text-xs">
                      <h4 className="font-semibold">
                        Pinned result · {recordLabel(comparison.record)}
                      </h4>
                      <ResultTable
                        result={comparison.data}
                        label="Pinned in-memory comparison record"
                      />
                    </div>
                  )}
                <dl className="grid grid-cols-[max-content_1fr] gap-x-3 gap-y-1 text-xs">
                  {inspected.data.columns.map((column, index) => (
                    <div className="contents" key={index}>
                      <dt className="text-workspace-secondary">
                        {column.name}
                      </dt>
                      <dd className="break-all">
                        {cellText(inspected.data.rows[0][index]) ?? "NULL"}
                      </dd>
                    </div>
                  ))}
                </dl>
                <button
                  type="button"
                  className={`w-fit ${secondaryButton}`}
                  onClick={() =>
                    void investigations
                      .saveEntry(item.id, {
                        kind: "bookmark",
                        record: selected,
                        notes: "",
                      })
                      .then(
                        () => setBookmarked(recordId(selected)),
                        (failure) =>
                          setError(
                            operationMessage(
                              failure,
                              "Could not save the bookmark.",
                            ),
                          ),
                      )
                  }
                  disabled={bookmarked === recordId(selected)}
                >
                  {bookmarked === recordId(selected)
                    ? "Bookmarked"
                    : "Bookmark live record"}
                </button>
                <button
                  type="button"
                  className={`w-fit ${secondaryButton}`}
                  onClick={() => {
                    setCaptureTitle(
                      `${selected.schema}.${selected.table} record`,
                    );
                    setCaptureDescription(
                      `Captured from ${recordLabel(selected)}.`,
                    );
                    setCaptureOpen(true);
                    setError(undefined);
                    setNotice(undefined);
                    void sensitivityHint(
                      inspected.data.columns.map(({ name }) => name),
                    ).then(
                      (hint) => {
                        setSuggestions(hint.suggestions);
                        if (hint.sensitivity)
                          setCaptureSensitivity(hint.sensitivity);
                      },
                      () => undefined,
                    );
                  }}
                >
                  Capture as evidence
                </button>
                <div className="flex flex-wrap gap-2">
                  {inspected.relationships.flatMap((edge) =>
                    ([true, false] as const)
                      .filter((incoming) =>
                        incoming
                          ? edge.targetSchema === selected.schema &&
                            edge.targetTable === selected.table
                          : edge.sourceSchema === selected.schema &&
                            edge.sourceTable === selected.table,
                      )
                      .map((incoming) => (
                        <button
                          type="button"
                          key={`${edge.id}/${incoming}`}
                          className={secondaryButton}
                          disabled={loading}
                          title={`${edge.sourceColumns.join(", ")} → ${edge.targetColumns.join(", ")}`}
                          onClick={() =>
                            void load({
                              action: "related",
                              record: selected,
                              relationshipId: edge.id,
                              incoming,
                              offset: 0,
                            })
                          }
                        >
                          {incoming ? "←" : "→"}{" "}
                          {incoming ? edge.sourceTable : edge.targetTable} ·{" "}
                          {edge.constraintName}
                        </button>
                      )),
                  )}
                </div>
              </>
            ))}
          <details open>
            <summary className="cursor-pointer text-sm font-semibold">
              Relationship graph
            </summary>
            <div className="my-2 flex flex-wrap items-center gap-2">
              <input
                value={graphSearch}
                onChange={(event) => setGraphSearch(event.target.value)}
                className={fieldControl}
                placeholder="Find a visible record"
                aria-label="Find a visible record"
              />
              <label className="flex items-center gap-2 text-xs">
                Zoom{" "}
                <input
                  type="range"
                  min="0.75"
                  max="1.75"
                  step="0.25"
                  value={zoom}
                  onChange={(event) => setZoom(Number(event.target.value))}
                />
              </label>
              <button
                type="button"
                className={secondaryButton}
                onClick={() => {
                  setNodes([selected]);
                  setEdges([]);
                }}
              >
                Clear graph
              </button>
            </div>
            <div
              className="max-h-96 overflow-auto rounded border border-workspace-border"
              tabIndex={0}
              aria-label="Scrollable relationship graph"
            >
              <div
                className="relative"
                style={{
                  width: 830 * zoom,
                  height: Math.ceil(nodes.length / 3) * 82 * zoom + 15,
                }}
              >
                <div
                  className="absolute origin-top-left"
                  style={{ transform: `scale(${zoom})` }}
                >
                  <svg
                    width={830}
                    height={Math.ceil(nodes.length / 3) * 82 + 15}
                    className="pointer-events-none absolute inset-0 text-workspace-emerald/60"
                    aria-hidden="true"
                  >
                    {edges.map((edge, index) => {
                      const a = nodes.findIndex(
                        (node) => recordId(node) === edge.source,
                      );
                      const b = nodes.findIndex(
                        (node) => recordId(node) === edge.target,
                      );
                      const x = (position: number) =>
                        (position % 3) * 270 + 130;
                      const y = (position: number) =>
                        Math.floor(position / 3) * 82 + 32;
                      return a < 0 || b < 0 ? null : a === b ? (
                        <circle
                          key={index}
                          cx={x(a)}
                          cy={y(a)}
                          r={27}
                          fill="none"
                          stroke="currentColor"
                        />
                      ) : (
                        <line
                          key={index}
                          x1={x(a)}
                          y1={y(a)}
                          x2={x(b)}
                          y2={y(b)}
                          stroke="currentColor"
                        >
                          <title>{edge.label}</title>
                        </line>
                      );
                    })}
                  </svg>
                  {nodes.map((node, index) => (
                    <button
                      type="button"
                      key={recordId(node)}
                      title={`${node.database} · ${recordLabel(node)}`}
                      aria-pressed={recordId(node) === recordId(selected)}
                      onClick={() => focus(node)}
                      style={{
                        left: (index % 3) * 270 + 12,
                        top: Math.floor(index / 3) * 82 + 12,
                      }}
                      className={`absolute w-56 truncate rounded border border-workspace-border bg-workspace-elevated p-2 text-left text-xs aria-pressed:border-workspace-accent ${!recordLabel(node).toLowerCase().includes(graphSearch.toLowerCase()) ? "opacity-35" : ""}`}
                    >
                      {recordLabel(node)}
                    </button>
                  ))}
                </div>
              </div>
            </div>
          </details>
        </section>
      )}
      {error && !captureOpen && <Feedback message={error} error />}
      {notice && !captureOpen && <Feedback message={notice} />}
      {captureOpen && selected && inspected && (
        <WorkspaceDialog
          title="Capture database record as evidence"
          description="Copies the inspected record into managed storage and records a SHA-256 digest. The stored evidence is immutable."
          close={() => !capturing && setCaptureOpen(false)}
          busy={capturing}
        >
          <form
            className="grid gap-3 p-4 text-xs"
            onSubmit={(event) => {
              event.preventDefault();
              if (!inspected.data.rows.length) return;
              setCapturing(true);
              setError(undefined);
              void evidence
                .captureRecords({
                  investigationId: item.id,
                  connectionId: selected.connectionId,
                  database: selected.database,
                  schema: selected.schema,
                  table: selected.table,
                  title: captureTitle.trim(),
                  description: captureDescription,
                  sensitivity: captureSensitivity,
                  columns: inspected.data.columns,
                  rows: inspected.data.rows,
                  truncated: false,
                })
                .then(
                  (created) => {
                    setCaptureOpen(false);
                    setNotice(`Captured ${created.reference} as evidence.`);
                  },
                  (failure) => {
                    setError(
                      operationMessage(
                        failure,
                        "Could not capture the record.",
                      ),
                    );
                  },
                )
                .finally(() => setCapturing(false));
            }}
          >
            {error && <Feedback message={error} error />}
            {suggestions.length > 0 && (
              <div className="grid gap-1 rounded-lg border border-workspace-warning/40 bg-workspace-warning/10 p-2">
                <p className="font-semibold">Sensitivity suggestions</p>
                {suggestions.map((suggestion) => (
                  <p key={`${suggestion.field}/${suggestion.category}`}>
                    <span className="font-mono">{suggestion.field}</span>:{" "}
                    {suggestion.reason}
                  </p>
                ))}
              </div>
            )}
            <label className="grid gap-1">
              Title
              <input
                required
                maxLength={200}
                className={fieldControl}
                value={captureTitle}
                onChange={(event) => setCaptureTitle(event.target.value)}
              />
            </label>
            <label className="grid gap-1">
              Description
              <textarea
                maxLength={4000}
                className={`min-h-16 ${fieldControl}`}
                value={captureDescription}
                onChange={(event) => setCaptureDescription(event.target.value)}
              />
            </label>
            <label className="grid gap-1">
              Sensitivity
              <WorkspaceSelect
                value={captureSensitivity}
                onChange={(event) =>
                  setCaptureSensitivity(event.target.value as Sensitivity)
                }
              >
                {sensitivities.map((value) => (
                  <option key={value} value={value}>
                    {sensitivityLabel(value)}
                  </option>
                ))}
              </WorkspaceSelect>
            </label>
            <div className="flex justify-end gap-2">
              <button
                type="button"
                className={secondaryButton}
                disabled={capturing}
                onClick={() => setCaptureOpen(false)}
              >
                Cancel
              </button>
              <button
                type="submit"
                className={primaryButton}
                disabled={capturing}
              >
                Capture evidence
              </button>
            </div>
          </form>
        </WorkspaceDialog>
      )}
    </section>
  );
}
