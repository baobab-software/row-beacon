import { useEffect, useState } from "react";
import { secondaryButton } from "../../components/ui/WorkspaceButtons";
import {
  Feedback,
  Field,
  fieldControl,
  primaryButton,
  WorkspaceDialog,
  WorkspaceSelect,
} from "../../components/ui/WorkspaceControls";
import { useDatabaseWorkspace } from "../database/context";
import { databaseService, operationMessage } from "../database/service";
import {
  datasetComparison,
  snapshotLabel,
  snapshots,
  type ComparisonOptions,
  type ComparisonSummary,
  type DatasetComparison,
  type DatasetSource,
  type SnapshotSummary,
} from "./service";

interface TableDraft {
  connectionId: string;
  database: string;
  schema: string;
  table: string;
  keyColumn: string;
  columns: string;
  keyFilter: string;
  filterByKey: boolean;
}
interface SourceDraft {
  kind: "table" | "snapshot";
  table: TableDraft;
  snapshotId: string;
}

function sourceSummary(source: DatasetSource) {
  return source.kind === "snapshot"
    ? `Snapshot ${source.snapshotId.slice(0, 8)}`
    : `${source.schema}.${source.table} (${source.columns.join(", ")})`;
}

export function DatasetCompare() {
  const workspace = useDatabaseWorkspace();
  const [items, setItems] = useState<SnapshotSummary[]>([]);
  const [history, setHistory] = useState<ComparisonSummary[]>([]);
  const [baseline, setBaseline] = useState<SourceDraft>({
    kind: "table",
    table: {
      connectionId: "",
      database: "",
      schema: "public",
      table: "",
      keyColumn: "",
      columns: "",
      keyFilter: "",
      filterByKey: false,
    },
    snapshotId: "",
  });
  const [followup, setFollowup] = useState<SourceDraft>({
    kind: "table",
    table: {
      connectionId: "",
      database: "",
      schema: "public",
      table: "",
      keyColumn: "",
      columns: "",
      keyFilter: "",
      filterByKey: false,
    },
    snapshotId: "",
  });
  const [normalization, setNormalization] =
    useState<ComparisonOptions["normalization"]>("exact");
  const [ignoreColumns, setIgnoreColumns] = useState("");
  const [result, setResult] = useState<DatasetComparison>();
  const [error, setError] = useState<string>();
  const [busy, setBusy] = useState(false);
  const [version, update] = useState(0);
  const [deleting, remove] = useState<ComparisonSummary>();
  const available = workspace.profiles.filter(
    ({ config }) =>
      config.readOnly &&
      workspace.engineCapabilities(config.engine)?.supportsVerification,
  );

  function failure(error: unknown) {
    setError(
      operationMessage(error, "Dataset comparison could not be completed."),
    );
  }

  useEffect(() => {
    let live = true;
    void Promise.all([snapshots.list(), datasetComparison.history()]).then(
      ([items, history]) => {
        if (live) {
          setItems(items);
          setHistory(history);
        }
      },
      (error) => {
        if (live)
          setError(operationMessage(error, "Could not load comparisons."));
      },
    );
    return () => {
      live = false;
    };
  }, [version, workspace.workspace.id]);

  function updateSource(side: "baseline" | "followup", change: SourceDraft) {
    if (side === "baseline") setBaseline(change);
    else setFollowup(change);
  }

  function resolve(draft: SourceDraft): DatasetSource {
    if (draft.kind === "snapshot") {
      return { kind: "snapshot", snapshotId: draft.snapshotId };
    }
    return {
      kind: "table",
      connectionId: draft.table.connectionId,
      database: draft.table.database,
      schema: draft.table.schema,
      table: draft.table.table,
      keyColumn: draft.table.keyColumn,
      columns: draft.table.columns
        .split(",")
        .map((column) => column.trim())
        .filter(Boolean),
      keyFilter: draft.table.filterByKey ? draft.table.keyFilter : null,
    };
  }

  async function run() {
    setBusy(true);
    setError(undefined);
    setResult(undefined);
    try {
      const opened = new Set(
        workspace.sessions.map(({ connectionId }) => connectionId),
      );
      for (const draft of [baseline, followup]) {
        const connectionId = draft.kind === "table" && draft.table.connectionId;
        if (connectionId && !opened.has(connectionId)) {
          await databaseService.open(connectionId);
          opened.add(connectionId);
          await workspace.refresh();
        }
      }
      const response = await datasetComparison.compare(
        resolve(baseline),
        resolve(followup),
        {
          normalization,
          ignoreColumns: ignoreColumns
            .split(",")
            .map((column) => column.trim())
            .filter(Boolean),
        },
      );
      setResult(response.result);
      update((value) => value + 1);
    } catch (error) {
      failure(error);
      update((value) => value + 1);
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="grid gap-3">
      {error && <Feedback message={error} error />}
      <p className="text-xs text-workspace-secondary">
        Compare two bounded datasets by a unique key. Each source is read
        independently on a read-only transaction; at most 1000 rows and 12
        columns are read per source.
      </p>
      <div className="grid gap-3 lg:grid-cols-2">
        {(
          [
            ["baseline", baseline],
            ["followup", followup],
          ] as const
        ).map(([side, draft]) => (
          <SourceEditor
            key={side}
            title={
              side === "baseline" ? "Baseline dataset" : "Follow-up dataset"
            }
            draft={draft}
            profiles={available}
            snapshots={items}
            onChange={(change) => updateSource(side, change)}
          />
        ))}
      </div>
      <div className="grid gap-2 sm:grid-cols-2">
        <Field label="Value comparison">
          <WorkspaceSelect
            value={normalization}
            onChange={(event) =>
              setNormalization(
                event.target.value as ComparisonOptions["normalization"],
              )
            }
          >
            <option value="exact">Exact</option>
            <option value="trimmed">Trim surrounding whitespace</option>
            <option value="case_insensitive">Trim and ignore case</option>
          </WorkspaceSelect>
        </Field>
        <Field label="Columns to ignore, separated by commas">
          <input
            value={ignoreColumns}
            onChange={(event) => setIgnoreColumns(event.target.value)}
            className={fieldControl}
          />
        </Field>
      </div>
      <button
        type="button"
        disabled={busy}
        className={`w-fit ${primaryButton}`}
        onClick={() => void run()}
      >
        Compare datasets
      </button>
      {result && <ResultView result={result} />}
      <h3 className="mt-2 text-lg font-semibold">Comparison history</h3>
      {history.length === 0 && (
        <p className="text-sm text-workspace-secondary">
          No stored comparisons yet.
        </p>
      )}
      {history.map((item) => (
        <article
          key={item.id}
          className="grid gap-2 rounded-xl border border-workspace-border bg-workspace-card p-3"
        >
          <p className="text-sm">
            {sourceSummary(item.baseline)} vs {sourceSummary(item.followup)} ·{" "}
            {item.status} · {new Date(item.startedAt).toLocaleString()}
          </p>
          {item.error && <p className="text-xs">{item.error}</p>}
          {item.result && (
            <p className="text-xs text-workspace-secondary">
              {item.result.addedCount} added · {item.result.missingCount}{" "}
              missing · {item.result.changedCount} changed ·{" "}
              {item.result.unchanged} unchanged · {item.result.normalization}
            </p>
          )}
          <div className="flex gap-2">
            {item.result && (
              <button
                type="button"
                className={secondaryButton}
                onClick={() => setResult(item.result ?? undefined)}
              >
                Inspect result
              </button>
            )}
            <button
              type="button"
              className={secondaryButton}
              onClick={() => remove(item)}
            >
              Delete
            </button>
          </div>
        </article>
      ))}
      {deleting && (
        <WorkspaceDialog
          title="Delete comparison?"
          close={() => remove(undefined)}
        >
          <div className="flex justify-end gap-2 p-4">
            <button
              type="button"
              className={secondaryButton}
              onClick={() => remove(undefined)}
            >
              Cancel
            </button>
            <button
              type="button"
              className={primaryButton}
              onClick={() =>
                void datasetComparison.remove(deleting.id).then(
                  () => {
                    remove(undefined);
                    update((value) => value + 1);
                  },
                  (error) => {
                    remove(undefined);
                    failure(error);
                  },
                )
              }
            >
              Delete comparison
            </button>
          </div>
        </WorkspaceDialog>
      )}
    </section>
  );
}

function SourceEditor({
  title,
  draft,
  profiles,
  snapshots,
  onChange,
}: {
  title: string;
  draft: SourceDraft;
  profiles: { id: string; name: string; config: { database: string } }[];
  snapshots: SnapshotSummary[];
  onChange: (draft: SourceDraft) => void;
}) {
  const setKind = (kind: SourceDraft["kind"]) => onChange({ ...draft, kind });
  const setTable = (change: Partial<TableDraft>) =>
    onChange({ ...draft, table: { ...draft.table, ...change } });
  return (
    <fieldset className="grid gap-2 rounded-xl border border-workspace-border p-3">
      <legend className="px-1 text-sm font-semibold">{title}</legend>
      <Field label="Source type">
        <WorkspaceSelect
          value={draft.kind}
          onChange={(event) =>
            setKind(event.target.value as SourceDraft["kind"])
          }
        >
          <option value="table">Live table</option>
          <option value="snapshot">Local snapshot</option>
        </WorkspaceSelect>
      </Field>
      {draft.kind === "snapshot" ? (
        <Field label="Snapshot">
          <WorkspaceSelect
            value={draft.snapshotId}
            onChange={(event) =>
              onChange({ ...draft, snapshotId: event.target.value })
            }
          >
            <option value="">Choose a snapshot</option>
            {snapshots.map((item) => (
              <option key={item.id} value={item.id}>
                {snapshotLabel(
                  item,
                  profiles.find(
                    (profile) => profile.id === item.source.connectionId,
                  )?.name,
                )}
              </option>
            ))}
          </WorkspaceSelect>
        </Field>
      ) : (
        <>
          <Field label="Read-only connection">
            <WorkspaceSelect
              value={draft.table.connectionId}
              onChange={(event) =>
                setTable({
                  connectionId: event.target.value,
                  database:
                    profiles.find(({ id }) => id === event.target.value)?.config
                      .database ?? "",
                })
              }
            >
              <option value="">Select a connection</option>
              {profiles.map((profile) => (
                <option key={profile.id} value={profile.id}>
                  {profile.name}
                </option>
              ))}
            </WorkspaceSelect>
          </Field>
          <div className="grid gap-2 sm:grid-cols-3">
            <Field label="Database">
              <input
                value={draft.table.database}
                onChange={(event) => setTable({ database: event.target.value })}
                className={fieldControl}
              />
            </Field>
            <Field label="Schema">
              <input
                value={draft.table.schema}
                onChange={(event) => setTable({ schema: event.target.value })}
                className={fieldControl}
              />
            </Field>
            <Field label="Table">
              <input
                value={draft.table.table}
                onChange={(event) => setTable({ table: event.target.value })}
                className={fieldControl}
              />
            </Field>
          </div>
          <Field label="Unique matching key column">
            <input
              value={draft.table.keyColumn}
              onChange={(event) => setTable({ keyColumn: event.target.value })}
              className={fieldControl}
            />
          </Field>
          <Field label="Compared columns, separated by commas">
            <input
              value={draft.table.columns}
              onChange={(event) => setTable({ columns: event.target.value })}
              className={fieldControl}
            />
          </Field>
          <label className="workspace-choice">
            <input
              type="checkbox"
              checked={draft.table.filterByKey}
              onChange={(event) =>
                setTable({ filterByKey: event.target.checked })
              }
            />
            Compare only the specified record key
          </label>
          <Field label="Exact record key">
            <input
              value={draft.table.keyFilter}
              disabled={!draft.table.filterByKey}
              onChange={(event) => setTable({ keyFilter: event.target.value })}
              className={fieldControl}
            />
          </Field>
        </>
      )}
    </fieldset>
  );
}

function ResultView({ result }: { result: DatasetComparison }) {
  return (
    <article className="grid gap-2 rounded-xl border border-workspace-border bg-workspace-card p-3">
      <h3 className="font-semibold">Dataset comparison result</h3>
      <p className="text-sm">
        {result.baseline.rowCount} baseline rows · {result.followup.rowCount}{" "}
        follow-up rows · {result.addedCount} added · {result.missingCount}{" "}
        missing · {result.changedCount} changed · {result.unchanged} unchanged
      </p>
      <p className="text-xs text-workspace-secondary">
        Captured {new Date(result.baseline.capturedAt).toLocaleString()} and{" "}
        {new Date(result.followup.capturedAt).toLocaleString()} · key{" "}
        {result.baseline.keyColumn} · normalization {result.normalization}
        {result.ignoredColumns.length > 0 &&
          ` · ignored ${result.ignoredColumns.join(", ")}`}
      </p>
      <p className="text-xs text-workspace-secondary">{result.note}</p>
      {result.truncated && (
        <p className="text-xs text-workspace-warning">
          Result samples are limited; counts cover the complete bounded
          captures.
        </p>
      )}
      {result.added.length > 0 && (
        <p className="break-words text-sm">
          Added keys: {result.added.join(", ")}
        </p>
      )}
      {result.missing.length > 0 && (
        <p className="break-words text-sm">
          Missing keys: {result.missing.join(", ")}
        </p>
      )}
      {result.changed.length > 0 && (
        <ul className="grid gap-1 text-xs">
          {result.changed.map((item) => (
            <li key={item.key}>
              {item.key}: {item.columns.join(", ")}
            </li>
          ))}
        </ul>
      )}
    </article>
  );
}
