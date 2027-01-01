import { usesMysqlProtocol } from "../database/engines";
import type { EditorView } from "@codemirror/view";
import {
  AlertCircle,
  Clock,
  Database,
  FileCode2,
  Layers,
  MessageSquare,
  Play,
  Plus,
  Square,
  Table2,
  X,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";
import {
  controlFocus,
  NewConnectionButton,
  secondaryButton,
} from "../../components/ui/WorkspaceButtons";
import {
  EmptyState,
  Feedback,
  primaryButton,
  workspacePanel,
  WorkspaceDialog,
  WorkspaceSelect,
} from "../../components/ui/WorkspaceControls";
import { AskData } from "../ai/AskDataPage";
import type { Task } from "../ai/service";
import { useDatabaseWorkspace } from "../database/context";
import { DatabaseSelectors } from "../database/DatabaseSelectors";
import { ResultTable } from "../database/ResultTable";
import { databaseService, operationMessage } from "../database/service";
import type {
  QueryOutput,
  QueryInput,
  TransactionStatus,
} from "../database/types";
import { useCatalog } from "../database/useCatalog";
import { SqlInput } from "./SqlInput";

type OutputTab = "Results" | "Messages" | "Explain";
type RunResult = QueryOutput & { source: string };
type RunningOperation = {
  executionId: string;
  supportsQueryCancellation: boolean;
};
type QueryTab = {
  id: number;
  sql: string;
  result?: RunResult;
  plan?: RunResult;
  message?: string;
  error?: boolean;
};

export interface OpenQuery {
  key: string;
  sql: string;
  connectionId?: string | null;
  database?: string | null;
  schema?: string | null;
}

export default function SqlEditorPage({
  visible,
  openQuery,
}: {
  visible: boolean;
  openQuery?: OpenQuery;
}) {
  const workspace = useDatabaseWorkspace();
  const catalog = useCatalog(visible);
  const capabilities = workspace.sessions.find(
    (session) => session.connectionId === catalog.profile?.id,
  )?.capabilities;
  const protectedCatalogOnly =
    catalog.profile &&
    usesMysqlProtocol(catalog.profile.config.engine) &&
    (catalog.profile.config.readOnly ||
      catalog.profile.environment === "production");
  const [tabs, setTabs] = useState<QueryTab[]>([{ id: 1, sql: "" }]);
  const [active, setActive] = useState(1);
  const [tabPanel, setTabPanel] = useState<OutputTab>("Results");
  const [schemaChoice, setSchemaChoice] = useState({ key: "", name: "" });
  const [operations, setOperations] = useState<
    Record<number, RunningOperation>
  >({});
  const [pending, setPending] = useState<{
    input: QueryInput;
    tab: number;
    source: string;
  }>();
  const [transaction, setTransaction] = useState<{
    key: string;
    status: TransactionStatus;
  }>();
  const [assistant, setAssistant] = useState<{
    task: Task;
    question: string;
  }>();
  const [transactionBusy, setTransactionBusy] = useState(false);
  const [maxRows, setMaxRows] = useState(500);
  const [resultSet, setResultSet] = useState<number>();
  const connectionInput = useRef<HTMLButtonElement>(null);
  const editor = useRef<EditorView>(null);
  const nextTab = useRef(2);
  const activeJobs = useRef(new Set<number>());
  const lastOpened = useRef<string>(undefined);
  const tab = tabs.find((item) => item.id === active) ?? tabs[0];
  const schemaKey = JSON.stringify([catalog.profile?.id, catalog.database]);
  const schema = schemaChoice.key === schemaKey ? schemaChoice.name : "";
  const output = tabPanel === "Explain" ? tab.plan : tab.result;
  const statementResult =
    resultSet === undefined ? undefined : output?.statements[resultSet];
  const result =
    statementResult && output ? { ...output, ...statementResult } : output;
  const operation = operations[tab.id];
  const transactionStatus =
    transaction?.key === schemaKey ? transaction.status : undefined;

  const selectDatabase = catalog.selectDatabase;
  const profileId = catalog.profile?.id;
  useEffect(() => {
    if (!openQuery || lastOpened.current === openQuery.key) return;
    lastOpened.current = openQuery.key;
    const id = nextTab.current++;
    setTabs((current) => [...current, { id, sql: openQuery.sql }]);
    setActive(id);
    setTabPanel("Results");
    setResultSet(undefined);
    if (openQuery.connectionId === profileId && openQuery.database) {
      selectDatabase(openQuery.database);
      setSchemaChoice({
        key: JSON.stringify([profileId, openQuery.database]),
        name: openQuery.schema ?? "",
      });
    }
  }, [openQuery, profileId, selectDatabase]);

  async function changeTransaction(
    action: "begin" | "commit" | "rollback" | "status",
  ) {
    const id = catalog.profile?.id;
    if (!id || !capabilities?.supportsTransactions) return;
    if (action !== "status") setTransactionBusy(true);
    try {
      const status = await databaseService.transaction(
        id,
        catalog.database,
        action,
      );
      setTransaction({ key: schemaKey, status });
      if (action !== "status")
        updateTab(tab.id, {
          message: status.active
            ? "Transaction started."
            : status.aborted
              ? "Transaction rolled back."
              : "Transaction committed.",
          error: false,
        });
    } catch (error) {
      if (action !== "status")
        updateTab(tab.id, {
          message: operationMessage(error, "Transaction action failed."),
          error: true,
        });
    } finally {
      if (action !== "status") setTransactionBusy(false);
    }
  }

  function updateTab(id: number, changes: Partial<QueryTab>) {
    setTabs((current) =>
      current.map((item) => (item.id === id ? { ...item, ...changes } : item)),
    );
  }

  function addTab() {
    const id = nextTab.current++;
    setTabs((current) => [...current, { id, sql: "" }]);
    setActive(id);
    setTabPanel("Results");
  }

  function closeTab(id: number) {
    const remaining = tabs.filter((item) => item.id !== id);
    if (!remaining.length) {
      const id = nextTab.current++;
      setTabs([{ id, sql: "" }]);
      setActive(id);
    } else {
      setTabs(remaining);
      if (active === id) setActive(remaining[0].id);
    }
  }

  async function run(explain = false) {
    if (
      protectedCatalogOnly ||
      !catalog.profile ||
      !catalog.connected ||
      (explain && !capabilities?.supportsQueryExplain) ||
      activeJobs.current.has(tab.id) ||
      pending ||
      transactionBusy
    )
      return;
    const targetTab = tab.id;
    const state = editor.current?.state;
    const selected = state
      ? state.doc.sliceString(
          state.selection.main.from,
          state.selection.main.to,
        )
      : "";
    const statement = (selected.trim() ? selected : tab.sql).trim();
    if (!statement) {
      editor.current?.focus();
      return;
    }
    const input = {
      id: catalog.profile.id,
      executionId: crypto.randomUUID(),
      database: catalog.database || undefined,
      schema: schema || undefined,
      maxRows,
      sql: statement,
      explain,
    };
    const source = [catalog.profile.name, catalog.database]
      .filter(Boolean)
      .join(" · ");
    activeJobs.current.add(targetTab);
    try {
      if (
        await databaseService.requiresConfirmation(input.id, statement, explain)
      ) {
        setPending({ input, tab: targetTab, source });
        return;
      }
      await execute(input, targetTab, source);
    } catch (error) {
      updateTab(targetTab, {
        message: operationMessage(error, "Could not prepare the query."),
        error: true,
      });
    } finally {
      activeJobs.current.delete(targetTab);
    }
  }

  async function execute(input: QueryInput, targetTab: number, source: string) {
    const { explain, executionId } = input;
    const supportsQueryCancellation =
      workspace.sessions.find((session) => session.connectionId === input.id)
        ?.capabilities?.supportsQueryCancellation ?? false;
    setOperations((current) => ({
      ...current,
      [targetTab]: { executionId, supportsQueryCancellation },
    }));
    updateTab(targetTab, {
      message: "Running query…",
      error: false,
      ...(explain ? { plan: undefined } : { result: undefined }),
    });
    setResultSet(undefined);
    setTabPanel(explain ? "Explain" : "Results");
    try {
      const output = await databaseService.run(input);
      const runResult = { ...output, source };
      updateTab(targetTab, {
        ...(explain ? { plan: runResult } : { result: runResult }),
        message: explain
          ? "Query plan received."
          : `Query completed in ${output.elapsedMs} ms.`,
      });
    } catch (failure) {
      updateTab(targetTab, {
        message: operationMessage(failure, "The query failed."),
        error: true,
      });
    } finally {
      setOperations((current) => {
        const next = { ...current };
        delete next[targetTab];
        return next;
      });
      void workspace.refresh();
      if (transactionStatus?.active) void changeTransaction("status");
    }
  }

  async function stop() {
    if (operation?.supportsQueryCancellation) {
      try {
        await databaseService.stop(operation.executionId);
      } catch (failure) {
        updateTab(tab.id, {
          message: operationMessage(failure, "Could not stop the query."),
          error: true,
        });
      }
    }
  }

  return (
    <section
      aria-label="SQL Editor"
      className="flex min-h-[calc(100dvh_-_8.375rem)] min-w-0 flex-col gap-3.5"
    >
      {pending && (
        <WorkspaceDialog
          title="Confirm SQL execution"
          description={`Review this statement or script before running it on ${pending.source}.`}
          close={() => setPending(undefined)}
        >
          <div className="grid gap-3 p-4">
            <pre className="max-h-52 overflow-auto whitespace-pre-wrap rounded bg-workspace-elevated p-3 text-xs">
              {pending.input.sql}
            </pre>
            <div className="flex justify-end gap-2">
              <button
                type="button"
                className={secondaryButton}
                onClick={() => setPending(undefined)}
              >
                Cancel
              </button>
              <button
                type="button"
                className={primaryButton}
                onClick={() => {
                  const request = pending;
                  setPending(undefined);
                  activeJobs.current.add(request.tab);
                  void execute(
                    { ...request.input, confirmed: true },
                    request.tab,
                    request.source,
                  ).finally(() => activeJobs.current.delete(request.tab));
                }}
              >
                Run SQL
              </button>
            </div>
          </div>
        </WorkspaceDialog>
      )}
      {visible && assistant && (
        <section
          aria-label="SQL AI assistant"
          className="rounded-xl border border-workspace-border p-3"
        >
          <AskData
            key={assistant.task + assistant.question}
            initialTask={assistant.task}
            initialQuestion={assistant.question}
          />
        </section>
      )}
      {protectedCatalogOnly && (
        <Feedback message="Protected profiles for this engine support catalog inspection and table browsing in Data Explorer." />
      )}
      <DatabaseSelectors
        catalog={catalog}
        schema={schema}
        setSchema={(name) => setSchemaChoice({ key: schemaKey, name })}
        allowSchema={capabilities?.supportsSchemas === true}
        disabled={
          Boolean(operation) ||
          Boolean(transactionStatus?.active) ||
          transactionBusy
        }
        connectionRef={connectionInput}
      />
      {catalog.error && (
        <div className="flex items-center gap-2">
          <Feedback message={catalog.error} error />
          <button
            type="button"
            className={secondaryButton}
            onClick={catalog.retry}
          >
            Retry
          </button>
        </div>
      )}
      {catalog.profile &&
        !catalog.connected &&
        !catalog.opening &&
        !catalog.error && (
          <button
            type="button"
            className={`w-fit ${secondaryButton}`}
            onClick={catalog.retry}
          >
            Connect
          </button>
        )}
      {catalog.profile?.environment === "production" && (
        <p className="text-xs text-workspace-warning">Production · Read-only</p>
      )}
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-workspace-border">
        <div className="flex min-w-0 flex-1 items-center gap-1 overflow-x-auto py-0.5">
          {tabs.map(({ id }) => (
            <div
              key={id}
              className={`flex shrink-0 items-center rounded-t-lg border-b-2 ${tab.id === id ? "border-workspace-accent bg-workspace-card" : "border-transparent"}`}
            >
              <button
                type="button"
                aria-pressed={tab.id === id}
                onClick={() => {
                  setActive(id);
                  setTabPanel("Results");
                  setResultSet(undefined);
                }}
                className={`flex cursor-pointer items-center gap-1.5 px-2.5 py-2 text-xs font-semibold ${controlFocus}`}
              >
                <FileCode2 size={14} /> Query {id}
              </button>
              <button
                type="button"
                aria-label={`Close Query ${id}`}
                disabled={Boolean(operations[id])}
                onClick={() => closeTab(id)}
                className={`mr-1 grid size-6 cursor-pointer place-items-center rounded hover:bg-workspace-elevated disabled:opacity-35 ${controlFocus}`}
              >
                <X size={13} />
              </button>
            </div>
          ))}
          <button
            type="button"
            title="New query tab"
            aria-label="New query tab"
            onClick={addTab}
            className={`grid size-8 shrink-0 cursor-pointer place-items-center rounded-lg border border-workspace-border hover:bg-workspace-elevated ${controlFocus}`}
          >
            <Plus size={15} />
          </button>
        </div>
        <div className="flex flex-wrap items-center gap-2 pb-1">
          <button
            type="button"
            className={secondaryButton}
            disabled={!tab.sql.trim()}
            onClick={() =>
              setAssistant({
                task: "explain",
                question: `Explain this SQL:\n${tab.sql}`.slice(0, 3000),
              })
            }
          >
            Explain with AI
          </button>
          {tab.error && tab.sql.trim() && (
            <button
              type="button"
              className={secondaryButton}
              onClick={() =>
                setAssistant({
                  task: "correct",
                  question:
                    `Review this query error and suggest a correction.\nError: ${tab.message ?? "Unknown error"}\nSQL: ${tab.sql}`.slice(
                      0,
                      3000,
                    ),
                })
              }
            >
              Correct with AI
            </button>
          )}
          {assistant && (
            <button
              type="button"
              className={secondaryButton}
              onClick={() => setAssistant(undefined)}
            >
              Close AI assistant
            </button>
          )}
          {catalog.connected && (
            <>
              <label className="flex items-center gap-1 text-xs text-workspace-secondary">
                Row limit
                <WorkspaceSelect
                  value={maxRows}
                  onChange={(event) => setMaxRows(Number(event.target.value))}
                >
                  {[100, 500, 1000, 5000].map((limit) => (
                    <option key={limit} value={limit}>
                      {limit}
                    </option>
                  ))}
                </WorkspaceSelect>
              </label>
              {capabilities?.supportsTransactions &&
                (transactionStatus?.active ? (
                  <>
                    <button
                      type="button"
                      className={secondaryButton}
                      disabled={
                        transactionBusy ||
                        Boolean(Object.keys(operations).length) ||
                        transactionStatus.aborted
                      }
                      onClick={() => void changeTransaction("commit")}
                    >
                      Commit
                    </button>
                    <button
                      type="button"
                      className={secondaryButton}
                      disabled={
                        transactionBusy ||
                        Boolean(Object.keys(operations).length)
                      }
                      onClick={() => void changeTransaction("rollback")}
                    >
                      Rollback
                    </button>
                  </>
                ) : (
                  <button
                    type="button"
                    className={secondaryButton}
                    disabled={
                      transactionBusy || Boolean(Object.keys(operations).length)
                    }
                    onClick={() => void changeTransaction("begin")}
                  >
                    Begin transaction
                  </button>
                ))}
            </>
          )}
          <button
            type="button"
            title="Run selected SQL or the current tab (Ctrl/Cmd + Enter)"
            disabled={
              !catalog.connected ||
              protectedCatalogOnly ||
              Boolean(operation) ||
              transactionBusy ||
              !tab.sql.trim()
            }
            onClick={() => void run()}
            className={primaryButton}
          >
            <Play size={14} /> Run
          </button>
          <button
            type="button"
            aria-label="Stop query"
            title="Stop query"
            disabled={!operation?.supportsQueryCancellation}
            onClick={() => void stop()}
            className={`grid size-9 cursor-pointer place-items-center rounded-lg border border-workspace-border hover:bg-workspace-elevated disabled:cursor-default disabled:opacity-35 ${controlFocus}`}
          >
            <Square size={13} />
          </button>
        </div>
      </div>

      {transactionStatus?.active && (
        <p role="status" className="text-xs text-workspace-warning">
          {transactionStatus.aborted
            ? "Transaction aborted. Roll back to continue."
            : `Transaction active on ${transactionStatus.database ?? "this database"}.`}
        </p>
      )}
      <SqlInput
        key={tab.id}
        value={tab.sql}
        engine={catalog.profile?.config.engine}
        onChange={(sql) => updateTab(tab.id, { sql })}
        onRun={() => void run()}
        viewRef={editor}
      />

      <div className={`grow ${workspacePanel}`}>
        <div className="flex flex-wrap items-center justify-between gap-1 border-b border-workspace-border px-2 sm:px-3">
          <div className="flex min-w-0 gap-1">
            {(
              [
                { label: "Results", Icon: Table2 },
                { label: "Messages", Icon: MessageSquare },
                { label: "Explain", Icon: Layers },
              ] as const
            ).map(({ label, Icon }) => (
              <button
                type="button"
                key={label}
                aria-pressed={tabPanel === label}
                onClick={() => {
                  setTabPanel(label);
                  setResultSet(undefined);
                }}
                className={`flex cursor-pointer items-center gap-1.5 border-b-2 px-2 py-2.5 text-xs whitespace-nowrap sm:px-3 ${tabPanel === label ? "border-workspace-accent text-workspace-text" : "border-transparent text-workspace-secondary"} ${controlFocus}`}
              >
                <Icon size={15} />
                {label}
              </button>
            ))}
          </div>
          <p className="flex min-w-0 items-center gap-3 px-2 pb-1.5 text-[11px] text-workspace-secondary sm:pb-0">
            {result && (
              <span title={result.source} className="max-w-44 truncate">
                {result.source}
              </span>
            )}
            <span>{result?.rows.length ?? 0} rows</span>
            <span className="flex items-center gap-1">
              <Clock size={13} aria-hidden="true" />{" "}
              {result ? `${result.elapsedMs} ms` : "—"}
            </span>
          </p>
        </div>
        {tabPanel === "Messages" ? (
          <div className="p-3">
            {tab.message ? (
              <Feedback message={tab.message} error={tab.error} />
            ) : (
              <p className="text-sm text-workspace-secondary">
                Query messages appear here.
              </p>
            )}
          </div>
        ) : operation && !result && tab.message === "Running query…" ? (
          <p role="status" className="p-5 text-sm text-workspace-secondary">
            Running query…
          </p>
        ) : tab.error && !result ? (
          <div className="p-3">
            <Feedback message={tab.message ?? "The query failed."} error />
          </div>
        ) : result ? (
          <>
            {output && output.statements.length > 1 && (
              <label className="flex items-center gap-2 p-2 text-xs">
                Statement
                <WorkspaceSelect
                  value={resultSet ?? ""}
                  onChange={(event) =>
                    setResultSet(
                      event.target.value
                        ? Number(event.target.value)
                        : undefined,
                    )
                  }
                >
                  <option value="">Latest result</option>
                  {output.statements.map((item) => (
                    <option key={item.index} value={item.index}>
                      {item.index + 1}. {item.command}
                    </option>
                  ))}
                </WorkspaceSelect>
              </label>
            )}
            {result.columns.length > 0 ? (
              <ResultTable
                key={`${result.executionId}/${resultSet ?? "latest"}`}
                result={result}
                label={tabPanel === "Explain" ? "Query plan" : "Query results"}
              />
            ) : (
              <p className="p-5 text-sm text-workspace-secondary">
                {result.affectedRows
                  ? `${result.affectedRows} affected rows.`
                  : "Statement completed without returning rows."}
              </p>
            )}
            {result.truncated && (
              <p className="border-t border-workspace-border p-2.5 text-[11px] text-workspace-warning">
                Showing a bounded result. Add a narrower filter or LIMIT to see
                more relevant rows.
              </p>
            )}
          </>
        ) : !catalog.profile ? (
          <EmptyState
            icon={Database}
            title="No connection selected"
            description="Select a database connection to run queries and view results."
          >
            <NewConnectionButton />
            <button
              type="button"
              onClick={() => connectionInput.current?.focus()}
              className={secondaryButton}
            >
              <Database size={14} /> Select Connection
            </button>
          </EmptyState>
        ) : tabPanel === "Explain" ? (
          <EmptyState
            icon={Layers}
            title="Query plan"
            description={
              !capabilities?.supportsQueryExplain
                ? "Explain is unavailable for this connection."
                : "Review the database query plan before running a statement."
            }
          >
            {capabilities?.supportsQueryExplain && (
              <button
                type="button"
                onClick={() => void run(true)}
                disabled={
                  !catalog.connected ||
                  protectedCatalogOnly ||
                  !tab.sql.trim() ||
                  Boolean(operation)
                }
                className={primaryButton}
              >
                Explain selected SQL
              </button>
            )}
          </EmptyState>
        ) : (
          <EmptyState
            icon={AlertCircle}
            title="No results yet"
            description="Run a SQL statement to see its results here."
          />
        )}
      </div>
    </section>
  );
}
