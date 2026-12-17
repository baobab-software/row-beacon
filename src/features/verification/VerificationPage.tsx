import { askHref } from "../ai/service";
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
import {
  evidence,
  sensitivities,
  sensitivityHint,
  sensitivityLabel,
  type Sensitivity,
  type SensitivitySuggestion,
} from "../evidence/service";
import { investigations, type Investigation } from "../investigations/service";
import { Anomalies } from "./Anomalies";
import { DatasetCompare } from "./DatasetCompare";
import { Snapshots } from "./Snapshots";
import { RuleForm } from "./RuleForm";
import {
  outcomeLabel,
  ruleTypes,
  verification,
  type Comparison,
  type Rule,
  type Run,
  type Suite,
} from "./service";

export default function VerificationPage({
  investigationId,
}: {
  investigationId?: string;
}) {
  const workspace = useDatabaseWorkspace();
  const [rules, setRules] = useState<Rule[]>([]);
  const [runs, setRuns] = useState<Run[]>([]);
  const [historyMore, setHistoryMore] = useState(false);
  const [loadingHistory, setLoadingHistory] = useState(false);
  const [suites, setSuites] = useState<Suite[]>([]);
  const [cases, setCases] = useState<Investigation[]>([]);
  const [caseId, setCaseId] = useState(investigationId ?? "");
  const [filter, setFilter] = useState("");
  const [tab, setTab] = useState("Rules");
  const [version, refresh] = useState(0);
  const [editor, setEditor] = useState<Rule | "new">();
  const [suiteEditor, setSuiteEditor] = useState<Suite>();
  const [confirm, setConfirm] = useState<{
    kind: "rule" | "run";
    id: string;
  }>();
  const [selected, select] = useState<Run>();
  const [baseline, setBaseline] = useState("");
  const [followup, setFollowup] = useState("");
  const [comparison, setComparison] = useState<Comparison>();
  const comparisonRequest = useRef(0);
  const [error, setError] = useState<string>();
  const [progress, setProgress] = useState("");
  const [notice, setNotice] = useState<string>();
  const [captureOpen, setCaptureOpen] = useState(false);
  const [captureTitle, setCaptureTitle] = useState("");
  const [captureDescription, setCaptureDescription] = useState("");
  const [captureSensitivity, setCaptureSensitivity] =
    useState<Sensitivity>("internal");
  const [captureSuggestions, setCaptureSuggestions] = useState<
    SensitivitySuggestion[]
  >([]);
  const [capturing, setCapturing] = useState(false);
  const historyGeneration = useRef(0);
  const running = useRef(false);
  const operation = useRef<string | undefined>(undefined);
  const interrupted = useRef(false);
  const current = runs.find(({ id }) => id === selected?.id) ?? selected;
  const activeInvestigation = cases.find(({ id }) => id === investigationId);
  const candidates = rules.filter(
    (rule) =>
      (!investigationId ||
        !activeInvestigation ||
        activeInvestigation.connectionId === rule.config.connectionId) &&
      rule.config.name.toLowerCase().includes(filter.toLowerCase()),
  );

  function updated() {
    refresh((value) => value + 1);
  }
  function failure(error: unknown) {
    setError(operationMessage(error, "Verification could not be completed."));
  }

  useEffect(() => {
    let live = true;
    void Promise.all([
      verification.list(),
      verification.runs(investigationId),
      verification.suites(),
      investigations.listAll(),
    ]).then(
      ([definitions, history, groups, cases]) => {
        if (live) {
          setRules(definitions);
          historyGeneration.current += 1;
          setLoadingHistory(false);
          setRuns(history);
          setHistoryMore(history.length >= 100);
          setSuites(groups);
          setCases(cases);
        }
      },
      (error) => {
        if (live)
          setError(operationMessage(error, "Could not load verification."));
      },
    );
    return () => {
      live = false;
    };
  }, [investigationId, version, workspace.workspace.id]);

  useEffect(
    () => () => {
      interrupted.current = true;
      const active = operation.current;
      operation.current = undefined;
      if (active) void databaseService.stop(active).catch(() => undefined);
    },
    [investigationId],
  );

  async function loadOlderRuns() {
    if (loadingHistory) return;
    const last = runs[runs.length - 1];
    if (!last) return;
    const generation = historyGeneration.current;
    setLoadingHistory(true);
    try {
      const older = await verification.runs(investigationId, {
        startedAt: last.startedAt,
        id: last.id,
      });
      if (historyGeneration.current !== generation) return;
      setRuns((list) => {
        const seen = new Set(list.map((run) => run.id));
        return [...list, ...older.filter((run) => !seen.has(run.id))];
      });
      setHistoryMore(older.length >= 100);
    } catch (error) {
      if (historyGeneration.current === generation) failure(error);
    } finally {
      if (historyGeneration.current === generation) setLoadingHistory(false);
    }
  }

  async function execute(ids: string[], suiteId?: string) {
    if (running.current) return;
    running.current = true;
    interrupted.current = false;
    setError(undefined);
    setNotice(undefined);
    setTab("Results");
    let completed = 0;
    try {
      for (const id of ids) {
        if (interrupted.current) break;
        const rule = rules.find((candidate) => candidate.id === id);
        if (
          !rule?.enabled ||
          rule.archived ||
          (investigationId &&
            activeInvestigation?.connectionId !== rule.config.connectionId)
        )
          continue;
        const executionId = crypto.randomUUID();
        operation.current = executionId;
        setProgress(
          `Running ${rule.config.name} · ${completed} of ${ids.length} finished`,
        );
        const result = await verification.run(
          id,
          executionId,
          investigationId || undefined,
          suiteId,
        );
        select(result);
        completed++;
        updated();
      }
      if (!completed && !interrupted.current)
        setNotice("No enabled rules ran.");
    } catch (error) {
      failure(error);
    } finally {
      running.current = false;
      operation.current = undefined;
      setProgress("");
    }
  }

  async function connect(rule: Rule) {
    try {
      await databaseService.open(rule.config.connectionId);
      await workspace.refresh();
    } catch (error) {
      failure(error);
    }
  }

  async function link(createFinding: boolean) {
    if (!current || !caseId) return;
    try {
      await verification.link(current.id, caseId, createFinding);
      setNotice(
        createFinding
          ? "Created an observation with verification evidence."
          : "Linked the execution.",
      );
      updated();
    } catch (error) {
      failure(error);
    }
  }

  return (
    <section className="grid min-w-0 gap-4">
      <header className="flex flex-wrap items-end justify-between gap-3">
        <div>
          <h1 className="text-3xl font-semibold tracking-tight">
            Verification
          </h1>
          <p className="text-sm text-workspace-secondary">
            Check PostgreSQL data against defined expectations.
          </p>
        </div>
        <div className="flex flex-wrap gap-2">
          <a href={askHref("verification")} className={secondaryButton}>
            Suggest a rule
          </a>
          <button
            type="button"
            className={primaryButton}
            onClick={() => setEditor("new")}
          >
            New rule
          </button>
        </div>
      </header>
      <nav aria-label="Verification sections" className="flex flex-wrap gap-2">
        {[
          "Rules",
          "Suites",
          "Results",
          "Compare runs",
          "Snapshots",
          "Anomalies",
          "Dataset compare",
        ].map((name) => (
          <button
            type="button"
            key={name}
            aria-pressed={tab === name}
            className={`${secondaryButton} aria-pressed:text-workspace-emerald`}
            onClick={() => setTab(name)}
          >
            {name}
          </button>
        ))}
      </nav>
      {error && <Feedback message={error} error />}
      {notice && <Feedback message={notice} />}
      {progress && (
        <div className="flex items-center gap-2">
          <p role="status" className="text-sm">
            {progress}
          </p>
          <button
            type="button"
            className={secondaryButton}
            onClick={() => {
              interrupted.current = true;
              if (operation.current)
                void databaseService.stop(operation.current).catch(failure);
            }}
          >
            Cancel
          </button>
        </div>
      )}
      {tab === "Rules" && (
        <>
          <input
            type="search"
            className={`w-full max-w-xs ${fieldControl}`}
            placeholder="Search rules"
            aria-label="Search rules"
            value={filter}
            onChange={(event) => setFilter(event.target.value)}
          />
          {candidates.length === 0 && (
            <p className="text-sm text-workspace-secondary">
              No matching verification rules.
            </p>
          )}
          {candidates.map((rule) => {
            const connected = workspace.sessions.some(
              (session) => session.connectionId === rule.config.connectionId,
            );
            return (
              <article
                key={rule.id}
                className="grid gap-2 rounded-xl border border-workspace-border bg-workspace-card p-3"
              >
                <h2 className="font-semibold">{rule.config.name}</h2>
                <p className="text-xs text-workspace-secondary">
                  {ruleTypes[rule.config.check.kind]} · {rule.config.schema}.
                  {rule.config.table}
                  {rule.config.column && `.${rule.config.column}`} · version{" "}
                  {rule.version} · {rule.config.severity} ·{" "}
                  {rule.archived
                    ? "Archived"
                    : rule.enabled
                      ? "Enabled"
                      : "Disabled"}
                </p>
                {rule.config.tags.length > 0 && (
                  <p className="text-xs text-workspace-secondary">
                    Tags: {rule.config.tags.join(", ")}
                  </p>
                )}
                <div className="flex flex-wrap gap-2">
                  {connected ? (
                    <button
                      type="button"
                      className={primaryButton}
                      disabled={!rule.enabled || rule.archived || !!progress}
                      onClick={() => void execute([rule.id])}
                    >
                      Run rule
                    </button>
                  ) : (
                    <button
                      type="button"
                      className={secondaryButton}
                      onClick={() => void connect(rule)}
                    >
                      Connect
                    </button>
                  )}
                  <button
                    type="button"
                    className={secondaryButton}
                    onClick={() => setEditor(rule)}
                  >
                    Edit
                  </button>
                  <button
                    type="button"
                    className={secondaryButton}
                    onClick={() =>
                      void verification
                        .save(
                          {
                            ...rule.config,
                            name: `${rule.config.name.slice(0, 112)} copy`,
                          },
                          rule.enabled,
                          false,
                        )
                        .then(updated, failure)
                    }
                  >
                    Duplicate
                  </button>
                  <button
                    type="button"
                    className={secondaryButton}
                    onClick={() =>
                      void verification
                        .save(
                          rule.config,
                          !rule.enabled,
                          rule.archived,
                          rule.id,
                        )
                        .then(updated, failure)
                    }
                  >
                    {rule.enabled ? "Disable" : "Enable"}
                  </button>
                  <button
                    type="button"
                    className={secondaryButton}
                    onClick={() =>
                      void verification
                        .save(
                          rule.config,
                          rule.enabled,
                          !rule.archived,
                          rule.id,
                        )
                        .then(updated, failure)
                    }
                  >
                    {rule.archived ? "Unarchive" : "Archive"}
                  </button>
                  <button
                    type="button"
                    className={secondaryButton}
                    onClick={() => setConfirm({ kind: "rule", id: rule.id })}
                  >
                    Delete
                  </button>
                </div>
              </article>
            );
          })}
        </>
      )}
      {tab === "Suites" && (
        <>
          <button
            type="button"
            className={`w-fit ${primaryButton}`}
            onClick={() =>
              setSuiteEditor({ id: crypto.randomUUID(), name: "", ruleIds: [] })
            }
          >
            New suite
          </button>
          {suites.map((suite) => (
            <article
              key={suite.id}
              className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-workspace-border p-3"
            >
              <p>
                {suite.name} · {suite.ruleIds.length} rules
              </p>
              <div className="flex gap-2">
                <button
                  type="button"
                  className={secondaryButton}
                  onClick={() => setSuiteEditor(suite)}
                >
                  Edit
                </button>
                <button
                  type="button"
                  className={primaryButton}
                  disabled={!!progress}
                  onClick={() => void execute(suite.ruleIds, suite.id)}
                >
                  Run suite
                </button>
              </div>
            </article>
          ))}
        </>
      )}
      {tab === "Results" && (
        <>
          <div className="grid gap-1">
            {runs.length === 0 && (
              <p className="text-sm text-workspace-secondary">
                No verification runs yet.
              </p>
            )}
            {runs.map((run) => (
              <button
                type="button"
                key={run.id}
                aria-pressed={current?.id === run.id}
                className={`justify-start ${secondaryButton} aria-pressed:text-workspace-emerald`}
                onClick={() => select(run)}
              >
                {run.config.name} · {outcomeLabel(run)} ·{" "}
                {new Date(run.startedAt).toLocaleString()}
              </button>
            ))}
          </div>
          {historyMore && (
            <button
              type="button"
              disabled={loadingHistory}
              className={`w-fit ${secondaryButton}`}
              onClick={() => void loadOlderRuns()}
            >
              {loadingHistory ? "Loading older runs…" : "Load older runs"}
            </button>
          )}
          {current && (
            <article className="grid gap-2 rounded-xl border border-workspace-border bg-workspace-card p-3">
              <h2 className="font-semibold">
                {current.config.name} · version {current.version}
              </h2>
              <p className="text-sm">{outcomeLabel(current)}</p>
              {current.error && <Feedback error message={current.error} />}
              {current.result && (
                <>
                  <p className="text-xs text-workspace-secondary">
                    {current.result.evaluated} evaluated ·{" "}
                    {current.result.violations} violations ·{" "}
                    {current.result.elapsedMs} ms · allowed{" "}
                    {current.config.permittedViolations}
                  </p>
                  {current.result.keys.length > 0 && (
                    <>
                      <h3 className="text-sm font-semibold">
                        Violating keys · {current.config.keyColumn}
                      </h3>
                      <ul className="grid max-h-50 grid-cols-[repeat(auto-fit,minmax(8rem,1fr))] gap-1 overflow-auto">
                        {current.result.keys.map((value) => (
                          <li
                            className="break-all rounded bg-workspace-elevated p-1 font-mono text-xs"
                            key={value}
                          >
                            {value}
                          </li>
                        ))}
                      </ul>
                    </>
                  )}
                  {current.result.truncated && (
                    <p className="text-xs text-workspace-warning">
                      Key samples are limited. The violation count covers all
                      evaluated rows.
                    </p>
                  )}
                  <details>
                    <summary className="cursor-pointer text-xs">
                      Generated SQL
                    </summary>
                    <pre className="overflow-auto whitespace-pre-wrap p-2 text-xs">
                      {current.result.sql}
                    </pre>
                  </details>
                  <Field label="Investigation">
                    <WorkspaceSelect
                      value={caseId}
                      onChange={(event) => setCaseId(event.target.value)}
                    >
                      <option value="">Choose an investigation</option>
                      {cases
                        .filter(
                          (item) =>
                            item.connectionId === current.config.connectionId &&
                            item.status !== "archived",
                        )
                        .map((item) => (
                          <option key={item.id} value={item.id}>
                            {item.title}
                          </option>
                        ))}
                    </WorkspaceSelect>
                  </Field>
                  <div className="flex flex-wrap gap-2">
                    <button
                      type="button"
                      disabled={!caseId}
                      className={secondaryButton}
                      onClick={() => void link(false)}
                    >
                      Link run
                    </button>
                    <button
                      type="button"
                      disabled={!caseId || current.result.outcome !== "failed"}
                      className={secondaryButton}
                      onClick={() => void link(true)}
                    >
                      Create observation
                    </button>
                    <button
                      type="button"
                      disabled={!(current.investigationId || caseId)}
                      className={secondaryButton}
                      onClick={() => {
                        setCaptureTitle(
                          `${current.config.name} · verification result`,
                        );
                        setCaptureDescription(
                          `Verification rule version ${current.version} outcome: ${outcomeLabel(current)}. ${current.result?.evaluated} evaluated, ${current.result?.violations} violations.`,
                        );
                        setCaptureOpen(true);
                        setError(undefined);
                        setNotice(undefined);
                        void sensitivityHint([
                          current.config.column,
                          current.config.keyColumn,
                        ]).then(
                          (hint) => {
                            setCaptureSuggestions(hint.suggestions);
                            if (hint.sensitivity)
                              setCaptureSensitivity(hint.sensitivity);
                          },
                          () => undefined,
                        );
                      }}
                    >
                      Capture as evidence
                    </button>
                  </div>
                  {captureOpen && (
                    <WorkspaceDialog
                      title="Capture verification result as evidence"
                      description="Stores a derived snapshot of this run outcome with a SHA-256 digest. Verification outcomes never change finding status automatically."
                      close={() => !capturing && setCaptureOpen(false)}
                      busy={capturing}
                    >
                      <form
                        className="grid gap-3 p-4 text-xs"
                        onSubmit={(event) => {
                          event.preventDefault();
                          const investigationId =
                            current.investigationId || caseId;
                          if (!investigationId) return;
                          setCapturing(true);
                          setError(undefined);
                          void evidence
                            .captureVerification({
                              investigationId,
                              runId: current.id,
                              title: captureTitle.trim(),
                              description: captureDescription,
                              sensitivity: captureSensitivity,
                            })
                            .then(
                              (created) => {
                                setCaptureOpen(false);
                                setNotice(
                                  `Captured ${created.reference} as verification evidence.`,
                                );
                                updated();
                              },
                              (failure) => {
                                setError(
                                  operationMessage(
                                    failure,
                                    "Could not capture the verification result.",
                                  ),
                                );
                              },
                            )
                            .finally(() => setCapturing(false));
                        }}
                      >
                        {error && <Feedback message={error} error />}
                        {captureSuggestions.length > 0 && (
                          <div className="grid gap-1 rounded-lg border border-workspace-warning/40 bg-workspace-warning/10 p-2">
                            {captureSuggestions.map((suggestion) => (
                              <p
                                key={`${suggestion.field}/${suggestion.category}`}
                              >
                                <span className="font-mono">
                                  {suggestion.field}
                                </span>
                                : {suggestion.reason}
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
                            onChange={(event) =>
                              setCaptureTitle(event.target.value)
                            }
                          />
                        </label>
                        <label className="grid gap-1">
                          Description
                          <textarea
                            maxLength={4000}
                            className={`min-h-16 ${fieldControl}`}
                            value={captureDescription}
                            onChange={(event) =>
                              setCaptureDescription(event.target.value)
                            }
                          />
                        </label>
                        <label className="grid gap-1">
                          Sensitivity
                          <WorkspaceSelect
                            value={captureSensitivity}
                            onChange={(event) =>
                              setCaptureSensitivity(
                                event.target.value as Sensitivity,
                              )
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
        </>
      )}
      {tab === "Compare runs" && (
        <>
          <div className="grid gap-2 sm:grid-cols-2">
            <Field label="Baseline">
              <WorkspaceSelect
                value={baseline}
                onChange={(event) => {
                  comparisonRequest.current += 1;
                  setBaseline(event.target.value);
                  setComparison(undefined);
                }}
              >
                <option value="">Select baseline</option>
                {runs
                  .filter((run) => run.result)
                  .map((run) => (
                    <option key={run.id} value={run.id}>
                      {run.config.name} ·{" "}
                      {new Date(run.startedAt).toLocaleString()}
                    </option>
                  ))}
              </WorkspaceSelect>
            </Field>
            <Field label="Follow-up">
              <WorkspaceSelect
                value={followup}
                onChange={(event) => {
                  comparisonRequest.current += 1;
                  setFollowup(event.target.value);
                  setComparison(undefined);
                }}
              >
                <option value="">Select follow-up</option>
                {runs
                  .filter((run) => run.result && run.id !== baseline)
                  .map((run) => (
                    <option key={run.id} value={run.id}>
                      {run.config.name} ·{" "}
                      {new Date(run.startedAt).toLocaleString()}
                    </option>
                  ))}
              </WorkspaceSelect>
            </Field>
          </div>
          <button
            type="button"
            disabled={!baseline || !followup}
            className={`w-fit ${primaryButton}`}
            onClick={() => {
              setError(undefined);
              setComparison(undefined);
              const requestId = ++comparisonRequest.current;
              void verification.compare(baseline, followup).then(
                (result) => {
                  if (comparisonRequest.current === requestId)
                    setComparison(result);
                },
                (error) => {
                  if (comparisonRequest.current === requestId) failure(error);
                },
              );
            }}
          >
            Compare violation keys
          </button>
          {comparison && (
            <div className="grid gap-2 sm:grid-cols-3">
              {Object.entries(comparison).map(([name, keys]) => (
                <article
                  key={name}
                  className="rounded-xl border border-workspace-border p-3"
                >
                  <h2 className="font-semibold capitalize">
                    {name} · {keys.length}
                  </h2>
                  <ul className="grid gap-1 text-xs">
                    {(keys as string[]).map((key) => (
                      <li key={key}>{key}</li>
                    ))}
                  </ul>
                </article>
              ))}
            </div>
          )}
        </>
      )}
      {tab === "Snapshots" && <Snapshots investigationId={investigationId} />}
      {tab === "Anomalies" && <Anomalies investigationId={investigationId} />}
      {tab === "Dataset compare" && <DatasetCompare />}
      {editor && (
        <RuleForm
          rule={editor === "new" ? undefined : editor}
          close={() => setEditor(undefined)}
          saved={() => {
            setEditor(undefined);
            updated();
          }}
        />
      )}
      {suiteEditor && (
        <WorkspaceDialog
          title="Verification suite"
          close={() => setSuiteEditor(undefined)}
        >
          <form
            className="grid gap-3 p-4"
            onSubmit={(event) => {
              event.preventDefault();
              const data = new FormData(event.currentTarget);
              void verification
                .saveSuite({
                  ...suiteEditor,
                  name: String(data.get("name")),
                  ruleIds: data.getAll("rules").map(String),
                })
                .then(
                  () => {
                    setSuiteEditor(undefined);
                    updated();
                  },
                  (error) => {
                    setSuiteEditor(undefined);
                    failure(error);
                  },
                );
            }}
          >
            <Field label="Name">
              <input
                name="name"
                required
                maxLength={120}
                className={fieldControl}
                defaultValue={suiteEditor.name}
              />
            </Field>
            <fieldset className="grid max-h-64 gap-1 overflow-auto">
              <legend>Rules</legend>
              {rules.map((rule) => (
                <label
                  key={rule.id}
                  className="flex items-center gap-2 text-xs"
                >
                  <input
                    type="checkbox"
                    name="rules"
                    value={rule.id}
                    defaultChecked={suiteEditor.ruleIds.includes(rule.id)}
                  />
                  {rule.config.name}
                </label>
              ))}
            </fieldset>
            <button type="submit" className={`w-fit ${primaryButton}`}>
              Save suite
            </button>
          </form>
        </WorkspaceDialog>
      )}
      {confirm && (
        <WorkspaceDialog
          title={`Delete verification ${confirm.kind}?`}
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
                  confirm.kind === "rule"
                    ? verification.deleteRule(confirm.id)
                    : verification.deleteRun(confirm.id);
                void action.then(() => {
                  if (confirm.kind === "run") select(undefined);
                  updated();
                }, failure);
                setConfirm(undefined);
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
