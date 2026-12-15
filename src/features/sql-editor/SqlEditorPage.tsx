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
import { useRef, useState } from "react";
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
} from "../../components/ui/WorkspaceControls";
import { useDatabaseWorkspace } from "../database/context";
import { DatabaseSelectors } from "../database/DatabaseSelectors";
import { ResultTable } from "../database/ResultTable";
import { databaseService, operationMessage } from "../database/service";
import type { QueryOutput } from "../database/types";
import { useCatalog } from "../database/useCatalog";
import { SqlInput } from "./SqlInput";

type OutputTab = "Results" | "Messages" | "Explain";
type RunResult = QueryOutput & { source: string };
type QueryTab = {
  id: number;
  sql: string;
  result?: RunResult;
  plan?: RunResult;
  message?: string;
  error?: boolean;
};

export default function SqlEditorPage({ visible }: { visible: boolean }) {
  const workspace = useDatabaseWorkspace();
  const catalog = useCatalog(visible);
  const [tabs, setTabs] = useState<QueryTab[]>([{ id: 1, sql: "" }]);
  const [active, setActive] = useState(1);
  const [tabPanel, setTabPanel] = useState<OutputTab>("Results");
  const [schemaChoice, setSchemaChoice] = useState({ key: "", name: "" });
  const [operation, setOperation] = useState<string>();
  const connectionInput = useRef<HTMLSelectElement>(null);
  const editor = useRef<EditorView>(null);
  const nextTab = useRef(2);
  const activeJob = useRef<string | null>(null);
  const tab = tabs.find((item) => item.id === active) ?? tabs[0];
  const schemaKey = JSON.stringify([catalog.profile?.id, catalog.database]);
  const schema = schemaChoice.key === schemaKey ? schemaChoice.name : "";
  const result = tabPanel === "Explain" ? tab.plan : tab.result;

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
    if (!catalog.profile || activeJob.current) return;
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
    const operationId = crypto.randomUUID();
    activeJob.current = operationId;
    setOperation(operationId);
    updateTab(targetTab, {
      message: "Running query…",
      error: false,
      ...(explain ? { plan: undefined } : { result: undefined }),
    });
    setTabPanel(explain ? "Explain" : "Results");
    try {
      const output = await databaseService.run({
        id: catalog.profile.id,
        operationId,
        database:
          catalog.profile.config.engine === "sqlite"
            ? undefined
            : catalog.database || undefined,
        schema:
          catalog.profile.config.engine === "postgresql"
            ? schema || undefined
            : undefined,
        sql: statement,
        explain,
      });
      const source = [catalog.profile.name, catalog.database]
        .filter(Boolean)
        .join(" · ");
      const runResult = { ...output, source };
      updateTab(targetTab, {
        ...(explain ? { plan: runResult } : { result: runResult }),
        message: explain
          ? "Query plan received."
          : `Query completed in ${output.elapsedMs} ms.`,
      });
      void workspace.refresh();
    } catch (failure) {
      updateTab(targetTab, {
        message: operationMessage(failure, "The query failed."),
        error: true,
      });
    } finally {
      activeJob.current = null;
      setOperation(undefined);
    }
  }

  async function stop() {
    if (operation) {
      try {
        await databaseService.stop(operation);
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
      <DatabaseSelectors
        catalog={catalog}
        schema={schema}
        setSchema={(name) => setSchemaChoice({ key: schemaKey, name })}
        allowSchema={catalog.profile?.config.engine === "postgresql"}
        disabled={Boolean(operation)}
        connectionRef={connectionInput}
      />
      {catalog.error && <Feedback message={catalog.error} error />}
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
                }}
                className={`flex cursor-pointer items-center gap-1.5 px-2.5 py-2 text-xs font-semibold ${controlFocus}`}
              >
                <FileCode2 size={14} /> Query {id}
              </button>
              <button
                type="button"
                aria-label={`Close Query ${id}`}
                disabled={Boolean(operation)}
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
        <div className="flex items-center gap-2 pb-1">
          <button
            type="button"
            title="Run selected SQL or the current tab (Ctrl/Cmd + Enter)"
            disabled={!catalog.profile || Boolean(operation) || !tab.sql.trim()}
            onClick={() => void run()}
            className={primaryButton}
          >
            <Play size={14} /> Run
          </button>
          <button
            type="button"
            aria-label="Stop query"
            title="Stop query"
            disabled={!operation}
            onClick={() => void stop()}
            className={`grid size-9 cursor-pointer place-items-center rounded-lg border border-workspace-border hover:bg-workspace-elevated disabled:cursor-default disabled:opacity-35 ${controlFocus}`}
          >
            <Square size={13} />
          </button>
        </div>
      </div>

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
                onClick={() => setTabPanel(label)}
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
            {result.columns.length > 0 ? (
              <ResultTable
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
              catalog.profile.config.engine === "sqlserver"
                ? "Explain is unavailable for Microsoft SQL Server."
                : "Review the database query plan before running a statement."
            }
          >
            {catalog.profile.config.engine !== "sqlserver" && (
              <button
                type="button"
                onClick={() => void run(true)}
                disabled={!tab.sql.trim() || Boolean(operation)}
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
