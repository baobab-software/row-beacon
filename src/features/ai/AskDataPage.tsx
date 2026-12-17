import { useEffect, useRef, useState } from "react";
import {
  controlFocus,
  secondaryButton,
} from "../../components/ui/WorkspaceButtons";
import {
  Feedback,
  Field,
  WorkspaceDialog,
  WorkspaceSelect,
  fieldControl,
  primaryButton,
} from "../../components/ui/WorkspaceControls";
import { ResultTable } from "../database/ResultTable";
import { useDatabaseWorkspace } from "../database/context";
import {
  databaseService,
  errorCode,
  operationMessage,
} from "../database/service";
import type { QueryOutput } from "../database/types";
import { evidence } from "../evidence/service";
import { investigations } from "../investigations/service";
import { useWorkspaceHash } from "../workspace/navigation";
import { ModelList } from "./ProviderSettings";
import {
  ai,
  providers,
  tasks,
  type Configuration,
  type GenerationResult,
  type Message,
  type Model,
  type Task,
} from "./service";

export function AskData({
  initialTask,
  initialQuestion = "",
  investigationId,
  reportId,
  onDraft,
}: {
  initialTask: Task;
  initialQuestion?: string;
  investigationId?: string;
  reportId?: string;
  onDraft?: (text: string) => void;
}) {
  const { profiles, sessions, activeId, refresh } = useDatabaseWorkspace();
  const [configurations, setConfigurations] = useState<Configuration[]>();
  const [providerId, setProviderId] = useState("");
  const [model, setModel] = useState("");
  const [models, setModels] = useState<Model[]>([]);
  const [task, setTask] = useState(initialTask);
  const [question, setQuestion] = useState(initialQuestion);
  const [turns, setTurns] = useState<
    {
      question: string;
      result: GenerationResult;
      provider: string;
      model: string;
      targetLabel?: string;
    }[]
  >([]);
  const [connectionId, setConnection] = useState(
    investigationId ? "" : activeId,
  );
  const [openingConnection, setOpeningConnection] = useState(false);
  const [databases, setDatabases] = useState<string[]>([]);
  const [database, setDatabase] = useState("");
  const [schemas, setSchemas] = useState<string[]>([]);
  const [schema, setSchema] = useState("");
  const [includeSchema, setIncludeSchema] = useState(false);
  const [error, setError] = useState<string>();
  const [consent, setConsent] = useState(false);
  const [approval, setApproval] = useState(false);
  const [requestId, setRequestId] = useState<string>();
  const [executionId, setExecutionId] = useState<string>();
  const [bytes, setBytes] = useState(0);
  const [preview, setPreview] = useState("");
  const [result, setResult] = useState<QueryOutput>();
  const [used, setUsed] = useState<string>();
  const [evidenceLink, setEvidenceLink] = useState<string>();
  const [capturing, setCapturing] = useState(false);
  const generationRef = useRef<string>(undefined);
  const config = configurations?.find((entry) => entry.id === providerId);
  const profile = profiles.find((entry) => entry.id === connectionId);
  const session = sessions.find((entry) => entry.connectionId === connectionId);
  const sessionId = session?.sessionId;
  const defaultDatabase = session?.databaseName;
  const connected = Boolean(session);
  const latest = turns[turns.length - 1];
  const readyTarget = Boolean(
    connected && database && schema && !reportId && task !== "text",
  );
  const busy = Boolean(requestId || executionId);
  const selectedModel = models.find((entry) => entry.id === model.trim());

  useEffect(() => {
    let live = true;
    void ai.configurations().then(
      (loaded) => {
        if (!live) return;
        const enabled = loaded.filter((entry) => entry.enabled);
        setConfigurations(enabled);
        const preferred = enabled.find((entry) => entry.isDefault);
        if (preferred) {
          setProviderId(preferred.id);
          setModel(preferred.defaultModel);
        }
      },
      (error) => {
        if (live)
          setError(operationMessage(error, "Could not load AI providers."));
      },
    );
    return () => {
      live = false;
      if (generationRef.current)
        void ai.cancel(generationRef.current).catch(() => {});
    };
  }, []);

  useEffect(() => {
    if (!investigationId) return;
    let live = true;
    void investigations.get(investigationId).then(
      (item) => {
        if (live) setConnection(item.connectionId ?? "");
      },
      (error) => {
        if (live)
          setError(
            operationMessage(error, "Could not open the investigation."),
          );
      },
    );
    return () => {
      live = false;
    };
  }, [investigationId]);

  useEffect(() => {
    if (!connected) return;
    let live = true;
    void databaseService.databases(connectionId).then(
      (available) => {
        if (!live) return;
        setDatabases(available);
        setDatabase((current) =>
          available.includes(current)
            ? current
            : defaultDatabase && available.includes(defaultDatabase)
              ? defaultDatabase
              : (available[0] ?? ""),
        );
      },
      (error) => {
        if (live)
          setError(operationMessage(error, "Could not list databases."));
      },
    );
    return () => {
      live = false;
    };
  }, [connected, connectionId, defaultDatabase, sessionId]);

  useEffect(() => {
    if (!connected || !database) return;
    let live = true;
    void databaseService.schemas(connectionId, database).then(
      (available) => {
        if (!live) return;
        setSchemas(available);
        setSchema((current) =>
          available.includes(current)
            ? current
            : available.includes("public")
              ? "public"
              : (available[0] ?? ""),
        );
      },
      (error) => {
        if (live) setError(operationMessage(error, "Could not list schemas."));
      },
    );
    return () => {
      live = false;
    };
  }, [connected, connectionId, database, sessionId]);

  async function connect(id: string) {
    if (
      !id ||
      openingConnection ||
      sessions.some((entry) => entry.connectionId === id)
    ) {
      return;
    }
    setOpeningConnection(true);
    setError(undefined);
    try {
      await databaseService.open(id);
      await refresh();
    } catch (error) {
      if (errorCode(error) === "SESSION_ALREADY_EXISTS") await refresh();
      else setError(operationMessage(error, "Could not open the connection."));
    } finally {
      setOpeningConnection(false);
    }
  }

  function selectConnection(id: string) {
    setConnection(id);
    setDatabases([]);
    setDatabase("");
    setSchemas([]);
    setSchema("");
    setIncludeSchema(false);
    setError(undefined);
    void connect(id);
  }

  async function discover(configuration: Configuration) {
    setError(undefined);
    try {
      const discovered = await ai.discover(configuration);
      setModels(discovered);
      if (!discovered.length)
        setError(
          "The saved endpoint listed no models. You can enter a model ID manually.",
        );
    } catch (error) {
      setError(
        operationMessage(
          error,
          "Could not discover models. Enter a model ID manually.",
        ),
      );
    }
  }

  async function generate() {
    if (!config || !model.trim() || !question.trim() || generationRef.current)
      return;
    setConsent(false);
    setError(undefined);
    setResult(undefined);
    setEvidenceLink(undefined);
    setBytes(0);
    setPreview("");
    const id = crypto.randomUUID();
    generationRef.current = id;
    setRequestId(id);
    const history: Message[] = turns.slice(-5).flatMap((turn) => [
      { role: "user", content: turn.question },
      {
        role: "assistant",
        content: [turn.result.answer.text, turn.result.answer.sql]
          .filter(Boolean)
          .join("\n"),
      },
    ]);
    const shortened = (value: string) =>
      Array.from(value).slice(0, 1750).join("");
    const messages: Message[] = [
      ...history.map((message) => ({
        ...message,
        content: shortened(message.content),
      })),
      { role: "user", content: question },
    ];
    try {
      const response = await ai.generate(
        {
          id,
          configurationId: config.id,
          consentRevision: config.revision,
          model: model.trim(),
          task,
          messages,
          target: readyTarget ? { connectionId, database, schema } : undefined,
          includeSchema: includeSchema && readyTarget,
          investigationId,
          reportId,
        },
        (progress) => {
          setBytes(progress.bytes);
          if (progress.text) setPreview((value) => value + progress.text);
        },
      );
      if (generationRef.current === id) {
        setTurns((current) => [
          ...current.slice(-19),
          {
            question,
            result: response,
            provider: config.label,
            model: model.trim(),
            targetLabel: readyTarget
              ? `${profiles.find((profile) => profile.id === connectionId)?.name ?? connectionId} / ${database} / ${schema}`
              : undefined,
          },
        ]);
        setQuestion("");
      }
    } catch (error) {
      setError(operationMessage(error, "Could not generate an AI response."));
    } finally {
      generationRef.current = undefined;
      setRequestId(undefined);
      setPreview("");
    }
  }

  async function run() {
    const id = latest?.result.approvalId;
    if (!id || id === used || executionId) return;
    setApproval(false);
    setUsed(id);
    setError(undefined);
    setResult(undefined);
    setEvidenceLink(undefined);
    const operation = crypto.randomUUID();
    setExecutionId(operation);
    try {
      setResult(await ai.run(id, operation));
    } catch (error) {
      setError(operationMessage(error, "Could not run the approved query."));
    } finally {
      setExecutionId(undefined);
    }
  }

  async function captureResult() {
    if (!result?.provenance || !investigationId || capturing || evidenceLink)
      return;
    setCapturing(true);
    setError(undefined);
    try {
      const { connectionId, database, schema } = result.provenance;
      const item = await evidence.captureQuery({
        investigationId,
        connectionId,
        database,
        schema,
        queryExecutionId: result.executionId,
        title: "Approved AI query results",
        description: "",
        sensitivity: "confidential",
        columns: result.columns,
        rows: result.rows,
        truncated: result.truncated,
      });
      setEvidenceLink(`#/evidence/${item.id}`);
    } catch (error) {
      setError(
        operationMessage(error, "Could not capture the result as evidence."),
      );
    } finally {
      setCapturing(false);
    }
  }

  return (
    <div className="grid min-w-0 gap-4">
      {configurations?.length === 0 && (
        <a className={secondaryButton} href="#/settings/ai-providers">
          Configure an AI provider
        </a>
      )}
      <fieldset className="grid min-w-0 gap-3 sm:grid-cols-2" disabled={busy}>
        <Field label="AI provider">
          <WorkspaceSelect
            aria-label="AI provider"
            disabled={busy}
            value={providerId}
            onChange={(event) => {
              const selected = configurations?.find(
                (entry) => entry.id === event.target.value,
              );
              setProviderId(event.target.value);
              setModel(selected?.defaultModel ?? "");
              setModels([]);
            }}
          >
            <option value="">Select provider</option>
            {configurations?.map((entry) => (
              <option key={entry.id} value={entry.id}>
                {entry.label} · {providers[entry.provider]} ·{" "}
                {entry.local ? "Loopback" : "Remote"}
              </option>
            ))}
          </WorkspaceSelect>
        </Field>
        <Field label="Model ID">
          <input
            className={fieldControl}
            value={model}
            maxLength={200}
            disabled={!config}
            onChange={(event) => setModel(event.target.value)}
          />
        </Field>
        <Field label="Task">
          <WorkspaceSelect
            aria-label="Task"
            value={task}
            disabled={busy || Boolean(reportId || investigationId)}
            onChange={(event) => setTask(event.target.value as Task)}
          >
            {Object.entries(tasks).map(([id, label]) => (
              <option key={id} value={id}>
                {label}
              </option>
            ))}
          </WorkspaceSelect>
        </Field>
        {config && (
          <button
            type="button"
            className={`self-end ${secondaryButton}`}
            onClick={() => void discover(config)}
          >
            Discover models
          </button>
        )}
      </fieldset>
      {models.length > 0 && <ModelList models={models} onSelect={setModel} />}
      {!reportId && task !== "text" && (
        <fieldset
          className="grid gap-2 rounded-xl border border-workspace-border p-3 sm:grid-cols-3"
          disabled={busy}
        >
          <legend className="px-1">Database context</legend>
          <Field label="Connection">
            <WorkspaceSelect
              aria-label="Connection"
              value={profile?.id ?? ""}
              disabled={busy || openingConnection || Boolean(investigationId)}
              onChange={(event) => selectConnection(event.target.value)}
            >
              <option value="">Select connection</option>
              {profiles.map((profile) => (
                <option key={profile.id} value={profile.id}>
                  {profile.name}
                </option>
              ))}
            </WorkspaceSelect>
          </Field>
          <Field label="Database">
            <WorkspaceSelect
              aria-label="Database"
              value={connected ? database : ""}
              disabled={busy || !connected}
              onChange={(event) => {
                setDatabase(event.target.value);
                setSchema("");
                setSchemas([]);
              }}
            >
              <option value="">Select database</option>
              {databases.map((name) => (
                <option key={name}>{name}</option>
              ))}
            </WorkspaceSelect>
          </Field>
          <Field label="Schema">
            <WorkspaceSelect
              aria-label="Schema"
              value={connected ? schema : ""}
              disabled={busy || !connected}
              onChange={(event) => setSchema(event.target.value)}
            >
              <option value="">Select schema</option>
              {schemas.map((name) => (
                <option key={name}>{name}</option>
              ))}
            </WorkspaceSelect>
          </Field>
          {openingConnection ? (
            <p
              role="status"
              className="text-xs text-workspace-secondary sm:col-span-3"
            >
              Opening connection…
            </p>
          ) : profile && !connected ? (
            <button
              type="button"
              className={`w-fit sm:col-span-3 ${secondaryButton}`}
              onClick={() => void connect(profile.id)}
            >
              Connect
            </button>
          ) : null}
          <label className="flex items-center gap-2 text-xs text-workspace-secondary sm:col-span-3">
            <input
              type="checkbox"
              className={`cursor-pointer accent-workspace-emerald disabled:opacity-45 ${controlFocus}`}
              checked={includeSchema && readyTarget}
              disabled={!readyTarget}
              onChange={(event) => setIncludeSchema(event.target.checked)}
            />{" "}
            Include table names, columns and foreign keys
          </label>
          {readyTarget && !profile?.config.readOnly && (
            <p className="text-xs text-workspace-secondary sm:col-span-3">
              Execution requires a read-only connection with a least-privilege
              PostgreSQL role.
            </p>
          )}
        </fieldset>
      )}
      <div className="grid gap-3" aria-label="Conversation">
        {turns.map((turn, index) => (
          <article
            key={index}
            className="grid gap-2 rounded-xl border border-workspace-border p-3"
          >
            <p className="font-medium whitespace-pre-wrap break-words">
              {turn.question}
            </p>
            <p className="text-xs text-workspace-secondary">
              {turn.provider} · {turn.model} · {turn.result.durationMs} ms
            </p>
            <p className="whitespace-pre-wrap break-words">
              {turn.result.answer.text}
            </p>
            {turn.result.answer.sql && (
              <pre className="overflow-x-auto rounded-lg bg-workspace-background p-3">
                {turn.result.answer.sql}
              </pre>
            )}
          </article>
        ))}
        {latest?.result.approvalId && latest.result.approvalId !== used && (
          <button
            type="button"
            className={`w-fit ${secondaryButton}`}
            disabled={busy}
            onClick={() => setApproval(true)}
          >
            Review SQL for execution
          </button>
        )}
        {latest && onDraft && latest.result.answer.kind === "answer" && (
          <button
            type="button"
            className={`w-fit ${secondaryButton}`}
            disabled={busy}
            onClick={() => onDraft(latest.result.answer.text)}
          >
            Add to draft for review
          </button>
        )}
        {result && (
          <section className="grid gap-2" aria-label="Database query results">
            <h3 className="font-semibold">
              Database results · {result.rows.length} rows
              {result.truncated ? " · truncated" : ""}
            </h3>
            <ResultTable
              key={result.executionId}
              result={result}
              label="Approved AI query results"
            />
            {investigationId &&
              (evidenceLink ? (
                <a href={evidenceLink} className={`w-fit ${secondaryButton}`}>
                  Open captured evidence
                </a>
              ) : (
                <button
                  type="button"
                  className={`w-fit ${secondaryButton}`}
                  disabled={capturing || !result.provenance}
                  onClick={() => void captureResult()}
                >
                  Capture as confidential evidence
                </button>
              ))}
          </section>
        )}
      </div>
      <Field label="Question">
        <textarea
          className={`h-auto! resize-y py-2 ${fieldControl}`}
          rows={4}
          maxLength={3000}
          value={question}
          onChange={(event) => setQuestion(event.target.value)}
          disabled={busy}
        />
      </Field>
      <div className="flex flex-wrap gap-2">
        <button
          type="button"
          className={primaryButton}
          disabled={
            busy ||
            !config ||
            !model.trim() ||
            !question.trim() ||
            selectedModel?.text === false ||
            selectedModel?.status === "unavailable"
          }
          onClick={() => setConsent(true)}
        >
          Review and send
        </button>
        {turns.length > 0 && (
          <button
            type="button"
            className={secondaryButton}
            disabled={busy}
            onClick={() => {
              setTurns([]);
              setResult(undefined);
              setUsed(undefined);
            }}
          >
            New conversation
          </button>
        )}
        {requestId && (
          <button
            type="button"
            className={secondaryButton}
            onClick={() =>
              void ai
                .cancel(requestId)
                .catch((failure) =>
                  setError(
                    operationMessage(failure, "Could not cancel the request."),
                  ),
                )
            }
          >
            Cancel request
          </button>
        )}
        {executionId && (
          <button
            type="button"
            className={secondaryButton}
            onClick={() =>
              void databaseService
                .stop(executionId)
                .catch((failure) =>
                  setError(
                    operationMessage(failure, "Could not stop the query."),
                  ),
                )
            }
          >
            Stop query
          </button>
        )}
      </div>
      {requestId && (
        <p role="status">
          {bytes
            ? `Receiving response · ${bytes} bytes`
            : "Waiting for provider…"}
        </p>
      )}
      {preview && <p className="whitespace-pre-wrap break-words">{preview}</p>}
      {error && <Feedback message={error} error />}
      {consent && config && (
        <WorkspaceDialog
          title={`Send to ${config.label}?`}
          close={() => setConsent(false)}
        >
          <div className="grid gap-3 p-4">
            <p className="break-all">
              {config.endpoint} · {model.trim()}
            </p>
            <p>
              The provider will receive your question
              {turns.length > 0 ? ", recent conversation turns" : ""}
              {includeSchema && readyTarget && !reportId && task !== "text"
                ? ", and selected PostgreSQL schema metadata"
                : ""}
              {investigationId
                ? ", and the investigation title, objective and status"
                : ""}
              {reportId
                ? ", and report evidence references and verification summaries"
                : ""}
              . Review your question for sensitive content.
            </p>
            {config.local && (
              <p>
                Check that your loopback server and selected model process
                requests locally.
              </p>
            )}
            <div className="flex justify-end gap-2">
              <button
                type="button"
                className={secondaryButton}
                onClick={() => setConsent(false)}
              >
                Cancel
              </button>
              <button
                type="button"
                className={primaryButton}
                onClick={() => void generate()}
              >
                Send to provider
              </button>
            </div>
          </div>
        </WorkspaceDialog>
      )}
      {approval && latest && (
        <WorkspaceDialog
          title="Approve read-only SQL"
          close={() => setApproval(false)}
        >
          <div className="grid gap-3 p-4">
            <p>This runs the proposed statement on {latest.targetLabel}.</p>
            <pre className="max-w-full overflow-x-auto rounded-lg bg-workspace-background p-3">
              {latest.result.answer.sql}
            </pre>
            <div className="flex justify-end gap-2">
              <button
                type="button"
                className={secondaryButton}
                onClick={() => setApproval(false)}
              >
                Cancel
              </button>
              <button
                type="button"
                className={primaryButton}
                onClick={() => void run()}
              >
                Approve and run
              </button>
            </div>
          </div>
        </WorkspaceDialog>
      )}
    </div>
  );
}

export default function AskDataPage() {
  const hash = useWorkspaceHash();
  const params = new URLSearchParams(hash.split("?")[1]);
  const value = params.get("task");
  const initialTask =
    value && Object.prototype.hasOwnProperty.call(tasks, value)
      ? (value as Task)
      : "ask";
  const investigationId = params.get("investigation") ?? undefined;
  const reportId = params.get("report") ?? undefined;

  return (
    <section className="grid min-w-0 gap-4">
      <h1 className="text-3xl font-semibold tracking-tight">Ask Data</h1>
      <AskData
        key={hash}
        initialTask={initialTask}
        reportId={reportId}
        investigationId={investigationId}
      />
    </section>
  );
}
