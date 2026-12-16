import { useEffect, useRef, useState } from "react";
import { secondaryButton } from "../../components/ui/WorkspaceButtons";
import {
  Feedback,
  fieldControl,
  primaryButton,
} from "../../components/ui/WorkspaceControls";
import { databaseService, operationMessage } from "../database/service";
import { ResultTable } from "../database/ResultTable";
import type { QueryOutput } from "../database/types";
import { SqlInput } from "../sql-editor/SqlInput";
import { investigations, type Entry, type Investigation } from "./service";
import type { EditorView } from "@codemirror/view";

type Tab = {
  id: string;
  name: string;
  sql: string;
  database?: string;
  schema?: string;
  output?: QueryOutput;
};
const tab = (): Tab => ({ id: crypto.randomUUID(), name: "Query", sql: "" });

export function InvestigationQueries({
  item,
  connected,
}: {
  item: Investigation;
  connected: boolean;
}) {
  const [tabs, setTabs] = useState<Tab[]>(() => [tab()]);
  const [activeId, setActiveId] = useState("");
  const [execution, setExecution] = useState<string>();
  const [error, setError] = useState<string>();
  const [history, setHistory] = useState<Entry[]>([]);
  const [bookmarked, setBookmarked] = useState<string[]>([]);
  const [version, setVersion] = useState(0);
  const view = useRef<EditorView>(null);
  const running = useRef(false);
  const operationId = useRef<string | undefined>(undefined);
  const current = tabs.find(({ id }) => id === activeId) ?? tabs[0];

  useEffect(() => {
    let live = true;
    void investigations.entries(item.id, "query").then(
      (entries) => {
        if (live) setHistory(entries);
      },
      (failure) => {
        if (live)
          setError(
            operationMessage(
              failure,
              "Could not read investigation executions.",
            ),
          );
      },
    );
    return () => {
      live = false;
    };
  }, [item.id, version]);

  useEffect(
    () => () => {
      if (operationId.current)
        void databaseService.stop(operationId.current).catch(() => undefined);
    },
    [],
  );

  function update(changes: Partial<Tab>, id = current.id) {
    setTabs((items) =>
      items.map((entry) =>
        entry.id === id ? { ...entry, ...changes } : entry,
      ),
    );
  }

  async function run() {
    if (
      !connected ||
      !item.connectionId ||
      running.current ||
      item.status === "archived"
    )
      return;
    const state = view.current?.state;
    const selection =
      state &&
      state.sliceDoc(state.selection.main.from, state.selection.main.to);
    const sql = selection?.trim() || current.sql.trim();
    if (!sql) return;
    const id = crypto.randomUUID();
    running.current = true;
    operationId.current = id;
    setExecution(id);
    setError(undefined);
    update({ output: undefined });
    try {
      const output = await databaseService.run({
        id: item.connectionId,
        executionId: id,
        sql,
        explain: false,
        investigationId: item.id,
        investigationQueryName: current.name,
        database: current.database,
        schema: current.schema,
      });
      update({ output }, current.id);
    } catch (failure) {
      setError(operationMessage(failure, "The investigation query failed."));
    } finally {
      running.current = false;
      operationId.current = undefined;
      setExecution(undefined);
      setVersion((value) => value + 1);
    }
  }

  function add(next: Tab) {
    if (tabs.length >= 10) return;
    setTabs([...tabs, next]);
    setActiveId(next.id);
  }

  return (
    <section className="grid gap-3">
      <div className="flex flex-wrap gap-2">
        {tabs.map((entry) => (
          <button
            type="button"
            key={entry.id}
            aria-pressed={current.id === entry.id}
            onClick={() => setActiveId(entry.id)}
            className={`${secondaryButton} aria-pressed:text-workspace-emerald`}
          >
            {entry.name}
          </button>
        ))}
        <button
          type="button"
          disabled={tabs.length >= 10}
          className={secondaryButton}
          onClick={() => add(tab())}
        >
          New query tab
        </button>
        <button
          type="button"
          disabled={tabs.length < 2 || !!execution}
          className={secondaryButton}
          onClick={() => setTabs(tabs.filter(({ id }) => id !== current.id))}
        >
          Close tab
        </button>
      </div>
      <div className="flex flex-wrap items-end gap-2">
        <label className="grid gap-1 text-xs">
          Query name
          <input
            value={current.name}
            maxLength={120}
            className={fieldControl}
            onChange={(event) => update({ name: event.target.value })}
          />
        </label>
        <label className="grid gap-1 text-xs">
          Database
          <input
            value={current.database ?? ""}
            placeholder="Connection default"
            className={fieldControl}
            onChange={(event) =>
              update({ database: event.target.value || undefined })
            }
          />
        </label>
        <label className="grid gap-1 text-xs">
          Schema
          <input
            value={current.schema ?? ""}
            placeholder="Connection default"
            className={fieldControl}
            onChange={(event) =>
              update({ schema: event.target.value || undefined })
            }
          />
        </label>
        <button
          type="button"
          disabled={
            !connected ||
            !!execution ||
            !current.sql.trim() ||
            item.status === "archived"
          }
          className={primaryButton}
          onClick={() => void run()}
        >
          Run read-only SQL
        </button>
        {execution && (
          <button
            type="button"
            className={secondaryButton}
            onClick={() =>
              void databaseService
                .stop(execution)
                .catch((failure) =>
                  setError(
                    operationMessage(failure, "Could not stop the query."),
                  ),
                )
            }
          >
            Cancel query
          </button>
        )}
      </div>
      <SqlInput
        key={current.id}
        value={current.sql}
        engine="postgresql"
        onChange={(sql) => update({ sql })}
        onRun={() => void run()}
        viewRef={view}
      />
      {error && <Feedback message={error} error />}
      {current.output && (
        <div>
          <p className="p-2 text-xs text-workspace-secondary">
            Live result · {current.output.rows.length} rows ·{" "}
            {current.output.elapsedMs} ms
            {current.output.truncated && " · Truncated"}
          </p>
          <ResultTable
            key={current.output.executionId}
            label="Live investigation query results"
            result={current.output}
          />
        </div>
      )}
      <h3 className="font-semibold">Prior executions</h3>
      {history.map((entry) => {
        const body = entry.body;
        if (body.kind !== "query") return null;
        return (
          <div
            key={entry.id}
            className="flex flex-wrap items-center gap-2 rounded border border-workspace-border p-2 text-xs"
          >
            <strong>{body.name}</strong>
            <span>
              {body.status} · {body.rows} rows · {body.elapsedMs} ms ·{" "}
              {new Date(entry.createdAt).toLocaleString()}
            </span>
            <button
              type="button"
              disabled={
                tabs.length >= 10 || body.sql.startsWith("[SQL withheld")
              }
              className={secondaryButton}
              onClick={() =>
                add({
                  ...tab(),
                  name: body.name,
                  sql: body.sql,
                  database: body.database,
                  schema: body.schema ?? undefined,
                })
              }
            >
              Open SQL
            </button>
            <button
              type="button"
              className={secondaryButton}
              disabled={
                bookmarked.includes(entry.id) || item.status === "archived"
              }
              onClick={() =>
                void investigations.bookmarkQuery(item.id, entry.id).then(
                  () => setBookmarked((current) => [...current, entry.id]),
                  (failure) =>
                    setError(
                      operationMessage(
                        failure,
                        "Could not bookmark the execution.",
                      ),
                    ),
                )
              }
            >
              Bookmark execution
            </button>
          </div>
        );
      })}
    </section>
  );
}
