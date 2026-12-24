import { useEffect, useRef, useState } from "react";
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
import { investigations, type Investigation } from "../investigations/service";
import {
  anomalies,
  anomalyOutcomeLabel,
  snapshotLabel,
  snapshots,
  type AnomalyDefinition,
  type AnomalyMethod,
  type AnomalyRun,
  type AnomalySpec,
  type OutlierStatistic,
  type SnapshotSummary,
  type ThresholdOperator,
} from "./service";

const methodLabels: Record<AnomalyMethod["kind"], string> = {
  threshold: "Threshold",
  row_count: "Row count",
  numeric_outlier: "Numeric outlier",
  status_distribution: "Status distribution",
  snapshot_change: "Snapshot change",
};

function methodSummary(method: AnomalyMethod) {
  switch (method.kind) {
    case "threshold":
      return `value ${method.operator === "greater_than" ? ">" : "<"} ${method.threshold}`;
    case "row_count":
      return `rows between ${method.minimum ?? "any"} and ${method.maximum ?? "any"}`;
    case "numeric_outlier":
      return `${method.statistic} multiplier ${method.threshold}`;
    case "status_distribution":
      return `expected ${method.expected.join(", ") || "values"}`;
    case "snapshot_change":
      return `more than ${method.maximumChangedRecords} changed records`;
  }
}

export function Anomalies({ investigationId }: { investigationId?: string }) {
  const workspace = useDatabaseWorkspace();
  const [definitions, setDefinitions] = useState<AnomalyDefinition[]>([]);
  const [runs, setRuns] = useState<AnomalyRun[]>([]);
  const [runsMore, setRunsMore] = useState(false);
  const [loadingRuns, setLoadingRuns] = useState(false);
  const [cases, setCases] = useState<Investigation[]>([]);
  const [items, setItems] = useState<SnapshotSummary[]>([]);
  const [selected, select] = useState<AnomalyRun>();
  const [caseId, setCaseId] = useState(investigationId ?? "");
  const [editor, setEditor] = useState<AnomalyDefinition | "new">();
  const [methodKind, setMethodKind] =
    useState<AnomalyMethod["kind"]>("threshold");
  const [operator, setOperator] = useState<ThresholdOperator>("greater_than");
  const [statistic, setStatistic] = useState<OutlierStatistic>("iqr");
  const [confirm, setConfirm] = useState<{
    kind: "definition" | "run";
    id: string;
  }>();
  const [error, setError] = useState<string>();
  const [notice, setNotice] = useState<string>();
  const [progress, setProgress] = useState("");
  const [cancellable, setCancellable] = useState(false);
  const [linking, setLinking] = useState(false);
  const [version, update] = useState(0);
  const historyGeneration = useRef(0);
  const running = useRef(false);
  const execution = useRef<string | undefined>(undefined);
  const interrupted = useRef(false);
  const current = runs.find((item) => item.id === selected?.id) ?? selected;
  const available = workspace.profiles.filter(
    ({ config }) =>
      config.readOnly &&
      workspace.engineCapabilities(config.engine)?.supportsVerification,
  );
  const caseCandidates = cases.filter(
    (item) =>
      item.status !== "archived" &&
      (!current || item.connectionId === current.spec.connectionId) &&
      (!current?.investigationId || item.id === current.investigationId),
  );
  const eligibleCase = caseCandidates.find((item) => item.id === caseId);

  function failure(error: unknown) {
    setError(
      operationMessage(error, "The anomaly operation could not be completed."),
    );
  }

  useEffect(() => {
    let live = true;
    void Promise.all([
      anomalies.definitions(),
      anomalies.runs(investigationId),
      investigations.listAll(),
      snapshots.list(),
    ]).then(
      ([definitions, runs, cases, items]) => {
        if (live) {
          setDefinitions(definitions);
          historyGeneration.current += 1;
          setLoadingRuns(false);
          setRuns(runs);
          setRunsMore(runs.length >= 100);
          setCases(cases);
          setItems(items);
        }
      },
      (error) => {
        if (live)
          setError(
            operationMessage(error, "Could not load anomaly detection."),
          );
      },
    );
    return () => {
      live = false;
    };
  }, [investigationId, version, workspace.workspace.id]);

  useEffect(
    () => () => {
      interrupted.current = true;
      const active = execution.current;
      execution.current = undefined;
      if (active) void databaseService.stop(active).catch(() => undefined);
    },
    [investigationId],
  );

  async function loadOlderRuns() {
    if (loadingRuns) return;
    const last = runs[runs.length - 1];
    if (!last) return;
    const generation = historyGeneration.current;
    setLoadingRuns(true);
    try {
      const older = await anomalies.runs(investigationId, {
        startedAt: last.startedAt,
        id: last.id,
      });
      if (historyGeneration.current !== generation) return;
      setRuns((list) => {
        const seen = new Set(list.map((run) => run.id));
        return [...list, ...older.filter((run) => !seen.has(run.id))];
      });
      setRunsMore(older.length >= 100);
    } catch (error) {
      if (historyGeneration.current === generation) failure(error);
    } finally {
      if (historyGeneration.current === generation) setLoadingRuns(false);
    }
  }

  async function execute(definition: AnomalyDefinition) {
    if (running.current) return;
    running.current = true;
    interrupted.current = false;
    setError(undefined);
    setNotice(undefined);
    const id = crypto.randomUUID();
    const live = definition.spec.method.kind !== "snapshot_change";
    execution.current = live ? id : undefined;
    setCancellable(live);
    setProgress(`Running ${definition.spec.name}…`);
    try {
      if (
        definition.spec.method.kind !== "snapshot_change" &&
        !workspace.sessions.some(
          ({ connectionId }) => connectionId === definition.spec.connectionId,
        )
      ) {
        await databaseService.open(definition.spec.connectionId);
        await workspace.refresh();
      }
      if (interrupted.current) return;
      const result = await anomalies.run(
        definition.id,
        id,
        investigationId || undefined,
      );
      select(result);
      update((value) => value + 1);
    } catch (error) {
      failure(error);
      update((value) => value + 1);
    } finally {
      running.current = false;
      execution.current = undefined;
      setCancellable(false);
      setProgress("");
    }
  }

  async function link(createObservation: boolean) {
    if (!current || !eligibleCase || linking) return;
    setLinking(true);
    try {
      await anomalies.link(current.id, eligibleCase.id, createObservation);
      setNotice(
        createObservation
          ? "An observation is linked to this anomaly run."
          : "Linked the anomaly run to the investigation.",
      );
      update((value) => value + 1);
    } catch (error) {
      failure(error);
    } finally {
      setLinking(false);
    }
  }

  return (
    <section className="grid gap-3">
      {error && <Feedback message={error} error />}
      {notice && <Feedback message={notice} />}
      <p className="text-xs text-workspace-secondary">
        Anomalies are deterministic statistical observations. They never verify
        or change a finding automatically.
      </p>
      <div className="flex flex-wrap items-center gap-3">
        <button
          type="button"
          className={primaryButton}
          onClick={() => {
            setMethodKind("threshold");
            setOperator("greater_than");
            setStatistic("iqr");
            setEditor("new");
          }}
        >
          New anomaly
        </button>
        {progress && (
          <>
            <span role="status" className="text-sm">
              {progress}
            </span>
            {cancellable && (
              <button
                type="button"
                className={secondaryButton}
                onClick={() => {
                  interrupted.current = true;
                  if (execution.current)
                    void databaseService.stop(execution.current).catch(failure);
                }}
              >
                Cancel
              </button>
            )}
          </>
        )}
      </div>
      {definitions.length === 0 && (
        <p className="text-sm text-workspace-secondary">
          No anomaly definitions yet.
        </p>
      )}
      {definitions.map((definition) => (
        <article
          key={definition.id}
          className="grid gap-2 rounded-xl border border-workspace-border bg-workspace-card p-3"
        >
          <h3 className="font-semibold">{definition.spec.name}</h3>
          <p className="text-xs text-workspace-secondary">
            {methodLabels[definition.spec.method.kind]} ·{" "}
            {methodSummary(definition.spec.method)} · {definition.spec.schema}.
            {definition.spec.table} · minimum sample{" "}
            {definition.spec.minimumSample}
          </p>
          {definition.spec.description && (
            <p className="text-sm">{definition.spec.description}</p>
          )}
          <div className="flex flex-wrap gap-2">
            <button
              type="button"
              className={primaryButton}
              disabled={!!progress}
              onClick={() => void execute(definition)}
            >
              Run anomaly
            </button>
            <button
              type="button"
              className={secondaryButton}
              onClick={() => {
                setMethodKind(definition.spec.method.kind);
                if (definition.spec.method.kind === "threshold") {
                  setOperator(definition.spec.method.operator);
                }
                if (definition.spec.method.kind === "numeric_outlier") {
                  setStatistic(definition.spec.method.statistic);
                }
                setEditor(definition);
              }}
            >
              Edit
            </button>
            <button
              type="button"
              className={secondaryButton}
              onClick={() =>
                setConfirm({ kind: "definition", id: definition.id })
              }
            >
              Delete
            </button>
          </div>
        </article>
      ))}
      <h3 className="mt-2 text-lg font-semibold">Anomaly runs</h3>
      {runs.length === 0 && (
        <p className="text-sm text-workspace-secondary">No anomaly runs yet.</p>
      )}
      <div className="grid gap-1">
        {runs.map((run) => (
          <button
            type="button"
            key={run.id}
            aria-pressed={current?.id === run.id}
            className={`justify-start ${secondaryButton} aria-pressed:text-workspace-emerald`}
            onClick={() => select(run)}
          >
            {run.spec.name} · {anomalyOutcomeLabel(run)} ·{" "}
            {new Date(run.startedAt).toLocaleString()}
          </button>
        ))}
      </div>
      {runsMore && (
        <button
          type="button"
          disabled={loadingRuns}
          className={`w-fit ${secondaryButton}`}
          onClick={() => void loadOlderRuns()}
        >
          {loadingRuns ? "Loading older runs…" : "Load older runs"}
        </button>
      )}
      {current && (
        <article className="grid gap-2 rounded-xl border border-workspace-border bg-workspace-card p-3">
          <h3 className="font-semibold">{current.spec.name}</h3>
          <p className="text-sm">
            {anomalyOutcomeLabel(current)} ·{" "}
            {methodLabels[current.spec.method.kind]}
          </p>
          {current.error && <Feedback error message={current.error} />}
          {current.result && (
            <>
              <p className="text-xs text-workspace-secondary">
                {current.result.evaluated} evaluated ·{" "}
                {current.result.totalAnomalies} anomalies ·{" "}
                {current.result.elapsedMs} ms
              </p>
              {current.result.note && (
                <p className="text-xs">{current.result.note}</p>
              )}
              <p className="text-xs text-workspace-secondary">
                {current.result.limits}
              </p>
              {current.result.observations.length > 0 && (
                <div className="overflow-auto">
                  <table className="w-full text-left text-xs">
                    <thead>
                      <tr>
                        <th className="p-1">Record</th>
                        <th className="p-1">Column</th>
                        <th className="p-1">Observed</th>
                        <th className="p-1">Expected</th>
                        <th className="p-1">Method</th>
                        <th className="p-1">Reason</th>
                      </tr>
                    </thead>
                    <tbody>
                      {current.result.observations.map((item, index) => (
                        <tr
                          key={`${item.recordReference ?? "none"}-${index}`}
                          className="border-t border-workspace-border"
                        >
                          <td className="break-all p-1 font-mono">
                            {item.recordReference ?? "—"}
                          </td>
                          <td className="p-1">{item.column ?? "—"}</td>
                          <td className="break-words p-1">{item.observed}</td>
                          <td className="break-words p-1">{item.expected}</td>
                          <td className="p-1">{item.method}</td>
                          <td className="break-words p-1">{item.reason}</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              )}
              {current.result.truncated && (
                <p className="text-xs text-workspace-warning">
                  Observation samples are bounded. Counts cover the complete
                  evaluated dataset.
                </p>
              )}
              <Field label="Investigation">
                <WorkspaceSelect
                  value={eligibleCase?.id ?? ""}
                  onChange={(event) => setCaseId(event.target.value)}
                >
                  <option value="">Choose an investigation</option>
                  {caseCandidates.map((item) => (
                    <option key={item.id} value={item.id}>
                      {item.title}
                    </option>
                  ))}
                </WorkspaceSelect>
              </Field>
              <div className="flex flex-wrap gap-2">
                <button
                  type="button"
                  disabled={!eligibleCase || linking}
                  className={secondaryButton}
                  onClick={() => void link(false)}
                >
                  Link run
                </button>
                <button
                  type="button"
                  disabled={
                    !eligibleCase ||
                    linking ||
                    current.result.outcome !== "observations"
                  }
                  className={secondaryButton}
                  onClick={() => void link(true)}
                >
                  Create observation
                </button>
              </div>
            </>
          )}
          {!current.investigationId && current.status !== "running" && (
            <button
              type="button"
              className={`w-fit ${secondaryButton}`}
              onClick={() => setConfirm({ kind: "run", id: current.id })}
            >
              Delete run
            </button>
          )}
        </article>
      )}
      {editor && (
        <AnomalyForm
          definition={editor === "new" ? undefined : editor}
          available={available}
          snapshots={items}
          methodKind={methodKind}
          setMethodKind={setMethodKind}
          operator={operator}
          setOperator={setOperator}
          statistic={statistic}
          setStatistic={setStatistic}
          close={() => setEditor(undefined)}
          saved={() => {
            setEditor(undefined);
            update((value) => value + 1);
          }}
        />
      )}
      {confirm && (
        <WorkspaceDialog
          title={`Delete anomaly ${confirm.kind}?`}
          close={() => setConfirm(undefined)}
        >
          <div className="flex justify-end gap-2 p-4">
            <button
              type="button"
              className={secondaryButton}
              onClick={() => setConfirm(undefined)}
            >
              Cancel
            </button>
            <button
              type="button"
              className={primaryButton}
              onClick={() => {
                const action =
                  confirm.kind === "definition"
                    ? anomalies.remove(confirm.id)
                    : anomalies.removeRun(confirm.id);
                void action.then(
                  () => {
                    if (confirm.kind === "run") select(undefined);
                    setConfirm(undefined);
                    update((value) => value + 1);
                  },
                  (error) => {
                    setConfirm(undefined);
                    failure(error);
                  },
                );
              }}
            >
              Delete
            </button>
          </div>
        </WorkspaceDialog>
      )}
    </section>
  );
}

function AnomalyForm({
  definition,
  available,
  snapshots,
  methodKind,
  setMethodKind,
  operator,
  setOperator,
  statistic,
  setStatistic,
  close,
  saved,
}: {
  definition?: AnomalyDefinition;
  available: { id: string; name: string; config: { database: string } }[];
  snapshots: SnapshotSummary[];
  methodKind: AnomalyMethod["kind"];
  setMethodKind: (kind: AnomalyMethod["kind"]) => void;
  operator: ThresholdOperator;
  setOperator: (operator: ThresholdOperator) => void;
  statistic: OutlierStatistic;
  setStatistic: (statistic: OutlierStatistic) => void;
  close: () => void;
  saved: () => void;
}) {
  const spec = definition?.spec;
  const [connection, setConnection] = useState(spec?.connectionId ?? "");
  const [database, setDatabase] = useState(spec?.database ?? "");
  const [schema, setSchema] = useState(spec?.schema ?? "public");
  const [table, setTable] = useState(spec?.table ?? "");
  const [error, setError] = useState<string>();
  const [busy, setBusy] = useState(false);
  const method = spec?.method;
  const [expectedStatuses, setExpectedStatuses] = useState(
    method?.kind === "status_distribution" ? method.expected : [""],
  );
  const [minimumSample, setMinimumSample] = useState(spec?.minimumSample ?? 10);
  const [baselineSnapshotId, setBaselineSnapshotId] = useState(
    method?.kind === "snapshot_change" ? method.baselineSnapshotId : "",
  );
  const [followupSnapshotId, setFollowupSnapshotId] = useState(
    method?.kind === "snapshot_change" ? method.followupSnapshotId : "",
  );
  const availableSnapshots = snapshots.filter(
    (item) =>
      (!connection || item.source.connectionId === connection) &&
      (!database || item.source.database === database) &&
      (!schema || item.source.schema === schema) &&
      (!table || item.source.table === table),
  );
  const baseline = availableSnapshots.find(
    (item) => item.id === baselineSnapshotId,
  );
  const selectedBaseline = baseline?.id ?? "";
  const snapshotSampleLimit = baseline?.source.keyFilter != null ? 1 : 100;
  const selectedFollowup = availableSnapshots.some(
    (item) => item.id === followupSnapshotId,
  )
    ? followupSnapshotId
    : "";

  return (
    <WorkspaceDialog
      title={definition ? "Edit anomaly definition" : "New anomaly definition"}
      close={() => !busy && close()}
      busy={busy}
    >
      <form
        className="grid gap-3 p-4"
        onSubmit={(event) => {
          event.preventDefault();
          const fields = new FormData(event.currentTarget);
          const value = (name: string) => String(fields.get(name) ?? "").trim();
          const optionalNumber = (name: string) => {
            const raw = value(name);
            return raw ? Number(raw) : null;
          };
          const keyColumn = value("keyColumn") || null;
          const column = value("column") || null;
          let method: AnomalyMethod;
          switch (methodKind) {
            case "row_count":
              method = {
                kind: methodKind,
                minimum: optionalNumber("minimum"),
                maximum: optionalNumber("maximum"),
              };
              break;
            case "numeric_outlier":
              method = {
                kind: methodKind,
                statistic,
                threshold: value("threshold"),
              };
              break;
            case "status_distribution":
              method = {
                kind: methodKind,
                expected: expectedStatuses,
                minimumSharePercent: value("minimumSharePercent") || null,
              };
              break;
            case "snapshot_change":
              method = {
                kind: methodKind,
                baselineSnapshotId: value("baselineSnapshotId"),
                followupSnapshotId: value("followupSnapshotId"),
                column: column,
                maximumChangedRecords: Number(value("maximumChangedRecords")),
                maximumChangedPercent: value("maximumChangedPercent") || null,
              };
              break;
            default:
              method = {
                kind: "threshold",
                operator,
                threshold: value("threshold"),
              };
          }
          const input: AnomalySpec = {
            name: value("name"),
            description: value("description"),
            connectionId: connection,
            database,
            schema: value("schema"),
            table: value("table"),
            keyColumn,
            column: methodKind === "row_count" ? null : column,
            method,
            minimumSample: Number(value("minimumSample")),
          };
          setBusy(true);
          setError(undefined);
          void anomalies.save(input, definition?.id).then(
            () => {
              setBusy(false);
              saved();
            },
            (error) => {
              setBusy(false);
              setError(
                operationMessage(
                  error,
                  "Could not validate or save the anomaly definition.",
                ),
              );
            },
          );
        }}
      >
        {error && <Feedback message={error} error />}
        <Field label="Name">
          <input
            required
            maxLength={120}
            name="name"
            defaultValue={spec?.name ?? ""}
            className={fieldControl}
          />
        </Field>
        <Field label="Description">
          <textarea
            maxLength={3000}
            name="description"
            defaultValue={spec?.description ?? ""}
            className={`min-h-15 p-2 ${fieldControl}`}
          />
        </Field>
        <div className="grid gap-2 sm:grid-cols-2">
          <Field label="Read-only connection">
            <WorkspaceSelect
              value={connection}
              onChange={(event) => {
                setConnection(event.target.value);
                setDatabase(
                  available.find(({ id }) => id === event.target.value)?.config
                    .database ?? "",
                );
              }}
            >
              <option value="">Select a connection</option>
              {available.map((profile) => (
                <option key={profile.id} value={profile.id}>
                  {profile.name}
                </option>
              ))}
            </WorkspaceSelect>
          </Field>
          <Field label="Database">
            <input
              required
              name="database"
              value={database}
              onChange={(event) => setDatabase(event.target.value)}
              className={fieldControl}
            />
          </Field>
        </div>
        <div className="grid gap-2 sm:grid-cols-3">
          <Field label="Schema">
            <input
              required
              name="schema"
              value={schema}
              onChange={(event) => setSchema(event.target.value)}
              className={fieldControl}
            />
          </Field>
          <Field label="Table">
            <input
              required
              name="table"
              value={table}
              onChange={(event) => setTable(event.target.value)}
              className={fieldControl}
            />
          </Field>
          {methodKind !== "snapshot_change" && (
            <Field label="Matching key column">
              <input
                required={methodKind !== "row_count"}
                name="keyColumn"
                defaultValue={spec?.keyColumn ?? ""}
                className={fieldControl}
              />
            </Field>
          )}
        </div>
        <Field label="Detection method">
          <WorkspaceSelect
            value={methodKind}
            onChange={(event) =>
              setMethodKind(event.target.value as AnomalyMethod["kind"])
            }
          >
            {Object.entries(methodLabels).map(([value, label]) => (
              <option key={value} value={value}>
                {label}
              </option>
            ))}
          </WorkspaceSelect>
        </Field>
        {methodKind !== "row_count" && methodKind !== "snapshot_change" && (
          <Field label="Data column">
            <input
              required
              name="column"
              defaultValue={spec?.column ?? ""}
              className={fieldControl}
            />
          </Field>
        )}
        {methodKind === "threshold" && (
          <div className="grid gap-2 sm:grid-cols-2">
            <Field label="Comparison">
              <WorkspaceSelect
                value={operator}
                onChange={(event) =>
                  setOperator(event.target.value as ThresholdOperator)
                }
              >
                <option value="greater_than">Greater than threshold</option>
                <option value="less_than">Less than threshold</option>
              </WorkspaceSelect>
            </Field>
            <Field label="Exact threshold">
              <input
                required
                name="threshold"
                defaultValue={
                  method?.kind === "threshold" ? method.threshold : ""
                }
                className={fieldControl}
              />
            </Field>
          </div>
        )}
        {methodKind === "row_count" && (
          <div className="grid gap-2 sm:grid-cols-2">
            <Field label="Minimum rows (optional)">
              <input
                type="number"
                min={0}
                name="minimum"
                defaultValue={
                  method?.kind === "row_count" ? (method.minimum ?? "") : ""
                }
                className={fieldControl}
              />
            </Field>
            <Field label="Maximum rows (optional)">
              <input
                type="number"
                min={0}
                name="maximum"
                defaultValue={
                  method?.kind === "row_count" ? (method.maximum ?? "") : ""
                }
                className={fieldControl}
              />
            </Field>
          </div>
        )}
        {methodKind === "numeric_outlier" && (
          <div className="grid gap-2 sm:grid-cols-2">
            <Field label="Statistic">
              <WorkspaceSelect
                value={statistic}
                onChange={(event) =>
                  setStatistic(event.target.value as OutlierStatistic)
                }
              >
                <option value="iqr">Interquartile range</option>
                <option value="z_score">Z-score</option>
                <option value="mad">Median absolute deviation</option>
              </WorkspaceSelect>
            </Field>
            <Field label="Outlier multiplier">
              <input
                required
                name="threshold"
                defaultValue={
                  method?.kind === "numeric_outlier" ? method.threshold : "1.5"
                }
                className={fieldControl}
              />
            </Field>
          </div>
        )}
        {methodKind === "status_distribution" && (
          <>
            <fieldset className="grid gap-2">
              <legend className="mb-2 text-sm">Expected statuses</legend>
              {expectedStatuses.map((status, index) => (
                <div className="flex items-end gap-2" key={index}>
                  <Field label={`Status ${index + 1}`}>
                    <textarea
                      required
                      rows={1}
                      value={status}
                      className={fieldControl}
                      onChange={(event) => {
                        const value = event.target.value;
                        setExpectedStatuses((current) =>
                          current.map((item, position) =>
                            position === index ? value : item,
                          ),
                        );
                      }}
                    />
                  </Field>
                  {expectedStatuses.length > 1 && (
                    <button
                      type="button"
                      className={secondaryButton}
                      aria-label={`Remove status ${index + 1}`}
                      onClick={() =>
                        setExpectedStatuses((current) =>
                          current.filter((_, position) => position !== index),
                        )
                      }
                    >
                      Remove
                    </button>
                  )}
                </div>
              ))}
              <button
                type="button"
                className={`w-fit ${secondaryButton}`}
                disabled={expectedStatuses.length >= 40}
                onClick={() =>
                  setExpectedStatuses((current) => [...current, ""])
                }
              >
                Add status
              </button>
            </fieldset>
            <Field label="Minimum share for each status, percent (optional)">
              <input
                name="minimumSharePercent"
                defaultValue={
                  method?.kind === "status_distribution"
                    ? (method.minimumSharePercent ?? "")
                    : ""
                }
                className={fieldControl}
              />
            </Field>
          </>
        )}
        {methodKind === "snapshot_change" && (
          <>
            <div className="grid gap-2 sm:grid-cols-2">
              <Field label="Baseline snapshot">
                <WorkspaceSelect
                  name="baselineSnapshotId"
                  value={selectedBaseline}
                  onChange={(event) => {
                    const id = event.target.value;
                    setBaselineSnapshotId(id);
                    if (
                      availableSnapshots.find((item) => item.id === id)?.source
                        .keyFilter != null
                    )
                      setMinimumSample(1);
                  }}
                >
                  <option value="">Choose a snapshot</option>
                  {availableSnapshots.map((item) => (
                    <option key={item.id} value={item.id}>
                      {snapshotLabel(
                        item,
                        available.find(
                          (profile) => profile.id === item.source.connectionId,
                        )?.name,
                      )}
                    </option>
                  ))}
                </WorkspaceSelect>
              </Field>
              <Field label="Follow-up snapshot">
                <WorkspaceSelect
                  name="followupSnapshotId"
                  value={selectedFollowup}
                  onChange={(event) =>
                    setFollowupSnapshotId(event.target.value)
                  }
                >
                  <option value="">Choose a snapshot</option>
                  {availableSnapshots.map((item) => (
                    <option key={item.id} value={item.id}>
                      {snapshotLabel(
                        item,
                        available.find(
                          (profile) => profile.id === item.source.connectionId,
                        )?.name,
                      )}
                    </option>
                  ))}
                </WorkspaceSelect>
              </Field>
            </div>
            <div className="grid gap-2 sm:grid-cols-3">
              <Field label="Column (optional)">
                <input
                  name="column"
                  defaultValue={
                    method?.kind === "snapshot_change"
                      ? (method.column ?? "")
                      : ""
                  }
                  className={fieldControl}
                />
              </Field>
              <Field label="Maximum changed records">
                <input
                  required
                  type="number"
                  min={0}
                  name="maximumChangedRecords"
                  defaultValue={
                    method?.kind === "snapshot_change"
                      ? method.maximumChangedRecords
                      : 0
                  }
                  className={fieldControl}
                />
              </Field>
              <Field label="Maximum changed percent (optional)">
                <input
                  name="maximumChangedPercent"
                  defaultValue={
                    method?.kind === "snapshot_change"
                      ? (method.maximumChangedPercent ?? "")
                      : ""
                  }
                  className={fieldControl}
                />
              </Field>
            </div>
          </>
        )}
        <Field label="Minimum sample size">
          <input
            required
            type="number"
            min={methodKind === "snapshot_change" ? 0 : 1}
            max={
              methodKind === "snapshot_change" ? snapshotSampleLimit : undefined
            }
            name="minimumSample"
            value={minimumSample}
            onChange={(event) => setMinimumSample(Number(event.target.value))}
            className={fieldControl}
          />
        </Field>
        <button
          type="submit"
          disabled={busy}
          className={`w-fit ${primaryButton}`}
        >
          Save anomaly
        </button>
      </form>
    </WorkspaceDialog>
  );
}
