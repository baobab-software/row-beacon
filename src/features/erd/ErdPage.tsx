import { engines } from "../database/engines";
import { invoke } from "@tauri-apps/api/core";
import {
  Database,
  Download,
  GitFork,
  Layers,
  RefreshCw,
  Save,
  Workflow,
} from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { secondaryButton } from "../../components/ui/WorkspaceButtons";
import {
  EmptyState,
  Feedback,
  Field,
  WorkspaceDialog,
  WorkspaceSelect,
  fieldControl,
  primaryButton,
  workspacePanel,
} from "../../components/ui/WorkspaceControls";
import { useDatabaseWorkspace } from "../database/context";
import { DatabaseSelectors } from "../database/DatabaseSelectors";
import { databaseService, operationMessage } from "../database/service";
import { useCatalog } from "../database/useCatalog";
import type { EvidenceItem } from "../evidence/service";
import { investigations, type Investigation } from "../investigations/service";
import { useWorkspaceHash } from "../workspace/navigation";
import type { WorkspaceTheme } from "../workspace/useWorkspaceTheme";
import { DiagramCanvas } from "./DiagramCanvas";
import { DiagramInspector } from "./DiagramInspector";
import { TableFinder } from "./TableFinder";
import { exportDiagram, type DiagramFormat } from "./exportDiagram";
import {
  diagramContent,
  diagramView,
  indexDiagram,
  layoutDiagram,
  objectKey,
  qualifiedName,
  readDiagrams,
  rememberViewport,
  restoreViewport,
  routeParams,
  writeDiagrams,
  type DiagramIndex,
  type DiagramScope,
  type DiagramViewport,
  type Point,
  type SavedDiagram,
  type TableName,
} from "./model";

const emptyIndex = indexDiagram({ nodes: [], edges: [] });
const emptyScope: DiagramScope = { mode: "schema", schema: "", tables: [] };
const formats: DiagramFormat[] = ["svg", "png", "pdf", "json", "mermaid"];

function initialScope(params: URLSearchParams): DiagramScope {
  const mode = params.get("mode");
  const schema = params.get("schema") ?? "";
  if (mode !== "selected" && mode !== "related")
    return { ...emptyScope, schema };
  try {
    const values: unknown = JSON.parse(params.get("tables") ?? "[]");
    if (Array.isArray(values)) {
      const tables = values
        .filter(
          (item): item is TableName =>
            item &&
            typeof item.schema === "string" &&
            typeof item.name === "string",
        )
        .slice(0, 500);
      if (tables.length) return { mode, schema, tables };
    }
  } catch {
    // The copied route can still open the schema if its table selection is invalid.
  }
  return { ...emptyScope, schema };
}

export default function ErdPage({ theme }: { theme: WorkspaceTheme }) {
  const { activeId, workspace } = useDatabaseWorkspace();
  const hash = useWorkspaceHash();
  const params = routeParams(hash);
  return (
    <ErdWorkspace
      key={JSON.stringify([workspace.id, activeId, hash])}
      theme={theme}
      connectionId={activeId}
      workspaceId={workspace.id}
      params={
        params.get("connection") === activeId ? params : new URLSearchParams()
      }
    />
  );
}

function ErdWorkspace({
  workspaceId,
  connectionId,
  params,
  theme,
}: {
  workspaceId: string;
  connectionId: string;
  params: URLSearchParams;
  theme: WorkspaceTheme;
}) {
  const { engineCapabilities } = useDatabaseWorkspace();
  const catalog = useCatalog(true, {
    initialDatabase: params.get("database") ?? undefined,
  });
  const [scope, setScope] = useState(() => initialScope(params));
  const [capture, setCapture] = useState<{
    diagram: SavedDiagram;
    index: DiagramIndex;
  }>();
  const diagram = capture?.diagram;
  const index = capture?.index ?? emptyIndex;
  const [saved, setSaved] = useState(() => {
    try {
      return readDiagrams(workspaceId, connectionId);
    } catch {
      return [];
    }
  });
  const [snapshot, setSnapshot] = useState(false);
  const [operation, setOperation] = useState("");
  const [tableId, setTable] = useState("");
  const [relationshipId, setRelationship] = useState("");
  const [message, setMessage] = useState<{ text: string; error?: boolean }>();
  const [cases, setCases] = useState<Investigation[]>();
  const [caseId, setCaseId] = useState("");
  const [busy, setBusy] = useState(false);
  const [evidenceId, setEvidenceId] = useState("");
  const [format, setFormat] = useState<DiagramFormat>("svg");
  const [dialog, setDialog] = useState<"snapshots" | "save" | "export">();
  const [name, setName] = useState("");
  const [inspector, setInspector] = useState<boolean>();
  const [jump, setJump] = useState<{ id: string }>();
  const [canvasRevision, setCanvasRevision] = useState(0);
  const viewport = useRef<DiagramViewport | undefined>(undefined);
  const pending = useRef("");
  const mounted = useRef(true);
  const supported = catalog.capabilities?.supportsSchemaGraph === true;
  const canCaptureEvidence =
    diagram &&
    engineCapabilities(diagram.graph.engine)?.supportsInvestigations === true;
  const refresh = Boolean(
    diagram &&
    !snapshot &&
    diagram.graph.database === catalog.database &&
    JSON.stringify(diagram.scope) === JSON.stringify(scope),
  );
  const filter = diagram?.filter ?? "";
  const focused = diagram?.focus;
  const content = useMemo(
    () => diagramView(index, filter, focused),
    [index, filter, focused],
  );
  const schemas = useMemo(
    () => [...new Set(index.search.map(({ object }) => object.schema))].sort(),
    [index],
  );
  const visibleTable = content.nodes.some(
    ({ object }) => objectKey(object) === tableId,
  )
    ? tableId
    : "";
  const visibleRelationship = visibleTable ? relationshipId : "";
  const totalNodes = index.content.nodes.length;
  const totalEdges = index.content.edges.length;
  const canCapture =
    catalog.connected &&
    supported &&
    Boolean(catalog.database) &&
    !operation &&
    !busy;
  const [retry, setRetry] = useState<"source" | "diagram">();

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      const id = pending.current;
      pending.current = "";
      if (id) void databaseService.stop(id).catch(() => undefined);
    };
  }, []);

  function clearSelection() {
    setTable("");
    setRelationship("");
  }

  function selectTable(id: string) {
    setTable(id);
    setRelationship("");
    setInspector(true);
  }

  function selectRelationship(id: string) {
    setRelationship(id);
    const edge = index.relationships.get(id);
    if (!edge) return;
    if (tableId !== objectKey(edge.target)) setTable(objectKey(edge.source));
    setInspector(true);
  }

  function updateDiagram(update: Partial<SavedDiagram>) {
    setCapture(
      (value) =>
        value && { ...value, diagram: { ...value.diagram, ...update } },
    );
  }

  function moveNodes(positions: Record<string, Point>) {
    setCapture(
      (value) =>
        value && {
          ...value,
          diagram: {
            ...value.diagram,
            positions: { ...value.diagram.positions, ...positions },
          },
        },
    );
  }

  function jumpToTable(id: string) {
    const node = index.tables.get(id);
    if (!node) return;
    const isNearby =
      focused === id ||
      Boolean(focused && index.neighbors.get(focused)?.has(id));
    if (
      (focused && !isNearby) ||
      (!focused && filter && filter !== node.object.schema)
    ) {
      updateDiagram({
        filter: filter === node.object.schema ? filter : "",
        focus: isNearby ? focused : undefined,
      });
    }
    selectTable(id);
    setJump({ id });
  }

  function toggleFocus() {
    updateDiagram({ focus: focused ? undefined : visibleTable });
    if (!focused && visibleTable) setJump({ id: visibleTable });
  }

  async function generate(mode: "source" | "diagram" = "source") {
    if (!catalog.connected || !supported || pending.current) return;
    const previous = mode === "diagram" ? diagram : undefined;
    const sourceScope = previous?.scope ?? scope;
    const database = previous?.graph.database ?? catalog.database;
    if (!database) return;
    const id = crypto.randomUUID();
    pending.current = id;
    setOperation(id);
    setRetry(undefined);
    setMessage(undefined);
    try {
      const graph = await databaseService.schemaGraph(
        connectionId,
        database,
        sourceScope.schema || undefined,
        id,
      );
      if (pending.current !== id) return;
      const nextIndex = indexDiagram(diagramContent(graph, sourceScope));
      const next: SavedDiagram = {
        id: previous?.id ?? crypto.randomUUID(),
        name: previous?.name ?? (sourceScope.schema || database),
        graph,
        scope: sourceScope,
        positions: layoutDiagram(
          nextIndex.content.nodes,
          nextIndex.neighbors,
          previous?.positions,
        ),
        expanded:
          previous?.expanded.filter((id) => nextIndex.tables.has(id)) ?? [],
        search: "",
        filter: nextIndex.search.some(
          ({ object }) => object.schema === previous?.filter,
        )
          ? (previous?.filter ?? "")
          : "",
        focus:
          previous?.focus && nextIndex.tables.has(previous.focus)
            ? previous.focus
            : undefined,
        viewport: previous ? viewport.current : undefined,
      };
      if (!previous) {
        viewport.current = undefined;
        clearSelection();
        setJump(undefined);
        setCanvasRevision((revision) => revision + 1);
      } else {
        catalog.selectDatabase(database);
        setScope(sourceScope);
        if (!nextIndex.tables.has(tableId)) clearSelection();
        else if (!nextIndex.relationships.has(relationshipId))
          setRelationship("");
      }
      setCapture({ diagram: next, index: nextIndex });
      setSnapshot(false);
      setEvidenceId("");
    } catch (failure) {
      if (pending.current === id) {
        setRetry(mode);
        setMessage({
          text: operationMessage(failure, "Could not generate the diagram."),
          error: true,
        });
      }
    } finally {
      if (pending.current === id) {
        pending.current = "";
        setOperation("");
      }
    }
  }

  async function cancel() {
    const id = pending.current;
    if (!id) return;
    pending.current = "";
    setOperation("");
    setMessage({ text: "Schema capture cancelled." });
    await databaseService.stop(id).catch(() => undefined);
  }

  function save() {
    if (!diagram || !name.trim()) return;
    const entry = { ...diagram, name: name.trim(), viewport: viewport.current };
    const next = [entry, ...saved.filter(({ id }) => id !== entry.id)];
    try {
      writeDiagrams(workspaceId, connectionId, next);
      setSaved(next);
      updateDiagram({ name: entry.name, viewport: entry.viewport });
      setMessage({ text: "Diagram snapshot saved." });
      setDialog(undefined);
    } catch {
      setMessage({
        text: "Could not save the diagram. Local diagram storage may be full.",
        error: true,
      });
      setDialog(undefined);
    }
  }

  function reopen(id: string) {
    const entry = saved.find((item) => item.id === id);
    if (!entry) return;
    const nextIndex = indexDiagram(diagramContent(entry.graph, entry.scope));
    const restored = restoreViewport(workspaceId, entry);
    viewport.current = restored;
    setCapture({
      diagram: {
        ...entry,
        viewport: restored,
        positions: layoutDiagram(
          nextIndex.content.nodes,
          nextIndex.neighbors,
          entry.positions,
        ),
      },
      index: nextIndex,
    });
    catalog.selectDatabase(entry.graph.database);
    setScope(entry.scope);
    setSnapshot(true);
    setEvidenceId("");
    setMessage(undefined);
    setRetry(undefined);
    setJump(undefined);
    clearSelection();
    setDialog(undefined);
    setCanvasRevision((revision) => revision + 1);
  }

  function remove(id: string) {
    const next = saved.filter((item) => item.id !== id);
    try {
      writeDiagrams(workspaceId, connectionId, next);
      setSaved(next);
      setMessage({ text: "Saved snapshot removed." });
    } catch {
      setMessage({ text: "Could not remove the snapshot.", error: true });
      setDialog(undefined);
    }
  }

  async function perform(action: () => Promise<void>) {
    setBusy(true);
    setMessage(undefined);
    try {
      await action();
    } catch (failure) {
      if (mounted.current)
        setMessage({
          text:
            failure instanceof Error
              ? failure.message
              : operationMessage(
                  failure,
                  "The diagram action could not be completed.",
                ),
          error: true,
        });
    } finally {
      if (mounted.current) setBusy(false);
    }
  }

  async function captureEvidence() {
    if (!diagram || !canCaptureEvidence || !caseId) return;
    const item = await invoke<EvidenceItem>("evidence_capture_schema_diagram", {
      investigationId: caseId,
      snapshot: {
        ...diagram.graph,
        tables: content.nodes.flatMap(({ table }) => (table ? [table] : [])),
        relationships: content.edges,
      },
    });
    setEvidenceId(item.id);
    setMessage({ text: "Schema snapshot captured as evidence." });
  }

  const investigation = (
    <div className="erd-actions grid gap-2">
      {!cases ? (
        <button
          className={secondaryButton}
          disabled={busy}
          onClick={() =>
            void perform(async () => {
              setCases(
                (await investigations.listAll()).filter(
                  (item) =>
                    item.connectionId === connectionId &&
                    item.status !== "archived",
                ),
              );
            })
          }
        >
          Choose investigation
        </button>
      ) : (
        <Field label="Investigation">
          <WorkspaceSelect
            value={caseId}
            disabled={!cases.length}
            onChange={(event) => setCaseId(event.target.value)}
          >
            <option value="">
              {cases.length
                ? "Select an investigation…"
                : "No active investigations on this connection"}
            </option>
            {cases.map((item) => (
              <option value={item.id} key={item.id}>
                {item.title}
              </option>
            ))}
          </WorkspaceSelect>
        </Field>
      )}
      {caseId && (
        <div className="flex flex-wrap gap-1">
          <a className={secondaryButton} href={`#/investigations/${caseId}`}>
            Open investigation
          </a>
          <button
            className={secondaryButton}
            disabled={busy || !!operation || !content.nodes.length}
            onClick={() => void perform(captureEvidence)}
          >
            Capture as evidence
          </button>
        </div>
      )}
      {evidenceId && (
        <a className={secondaryButton} href={`#/evidence/${evidenceId}`}>
          Open captured evidence
        </a>
      )}
    </div>
  );

  return (
    <section aria-label="ERD workspace" className="erd-workspace">
      <header className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-wrap items-baseline gap-x-3 gap-y-0.5">
          <h1 className="text-xl font-semibold tracking-tight">
            Entity relationship diagram
          </h1>
          {diagram && (
            <p
              className="text-xs text-workspace-secondary"
              aria-label="Captured counts"
            >
              {totalNodes} tables · {totalEdges} relationships
            </p>
          )}
        </div>
        <div className="erd-actions flex flex-wrap gap-1.5">
          <button
            className={secondaryButton}
            disabled={!!operation || busy}
            onClick={() => setDialog("snapshots")}
          >
            <Layers size={14} /> Snapshots
          </button>
          <button
            className={secondaryButton}
            disabled={!diagram || !!operation || busy}
            onClick={() => {
              setName(diagram?.name ?? "");
              setDialog("save");
            }}
          >
            <Save size={14} /> Save snapshot
          </button>
          <button
            className={secondaryButton}
            disabled={!content.nodes.length || !!operation || busy}
            onClick={() => setDialog("export")}
          >
            <Download size={14} /> Export
          </button>
        </div>
      </header>

      <div className="erd-source">
        <div className="min-w-0 flex-1">
          <DatabaseSelectors
            catalog={catalog}
            schema={scope.schema}
            setSchema={(schema) => setScope({ ...emptyScope, schema })}
            allSchemas
            labels
            schemaLabel="Capture schema"
            disabled={!!operation || busy}
          />
        </div>
        <button
          className={`${primaryButton} erd-capture-button`}
          disabled={!canCapture}
          onClick={() => void generate(refresh ? "diagram" : "source")}
        >
          {refresh ? <RefreshCw size={14} /> : <Workflow size={14} />}
          {refresh ? "Refresh diagram" : "Generate ERD"}
        </button>
        {!catalog.connected && supported && !catalog.opening && (
          <button className={secondaryButton} onClick={catalog.retry}>
            <Database size={14} /> Connect
          </button>
        )}
        {operation && (
          <button className={secondaryButton} onClick={() => void cancel()}>
            Cancel capture
          </button>
        )}
        {scope.mode !== "schema" && (
          <div className="flex w-full items-center gap-2 text-xs text-workspace-secondary">
            <span className="truncate">
              {scope.mode === "related" ? "Related to" : "Selected tables"}{" "}
              {scope.tables.map(qualifiedName).join(", ")}
            </span>
            <button
              className={secondaryButton}
              disabled={!!operation}
              onClick={() => setScope({ ...emptyScope, schema: scope.schema })}
            >
              Use full schema
            </button>
          </div>
        )}
      </div>
      {diagram && (
        <div className="erd-actions flex min-w-0 flex-wrap items-center gap-x-3 gap-y-1 text-xs text-workspace-secondary">
          <p>
            {snapshot
              ? "Saved snapshot"
              : catalog.connected
                ? "Live metadata capture"
                : "Offline metadata capture"}{" "}
            · {catalog.profile?.name} · {diagram.graph.database} ·{" "}
            {diagram.graph.schema || "All schemas"} ·{" "}
            <time dateTime={diagram.graph.capturedAt}>
              {new Date(diagram.graph.capturedAt).toLocaleString()}
            </time>
          </p>
          {snapshot && (
            <button
              className={secondaryButton}
              disabled={!canCapture}
              onClick={() => void generate("diagram")}
            >
              <RefreshCw size={13} /> Refresh snapshot from database
            </button>
          )}
          {operation && <span role="status">Reading schema metadata…</span>}
        </div>
      )}
      {catalog.error && <Feedback message={catalog.error} error />}
      {catalog.profile && !supported && (
        <Feedback message="Schema diagrams are unavailable for the selected engine." />
      )}
      {message && (
        <div className="flex items-center gap-2">
          <Feedback message={message.text} error={message.error} />
          {retry && (
            <button
              className={secondaryButton}
              disabled={!canCapture}
              onClick={() => void generate(retry)}
            >
              Retry capture
            </button>
          )}
        </div>
      )}
      {!diagram ? (
        <div className={`${workspacePanel} grid flex-1 place-items-center`}>
          <EmptyState
            icon={GitFork}
            title={
              operation
                ? "Reading schema metadata…"
                : "Generate a schema diagram"
            }
            description={
              operation
                ? "Capturing tables, columns, and relationships."
                : "Connect to PostgreSQL, choose the database and capture schema, then select Generate ERD."
            }
          />
        </div>
      ) : (
        <div className="erd-stage" data-inspector={inspector ?? "auto"}>
          <DiagramCanvas
            key={canvasRevision}
            index={index}
            content={content}
            positions={diagram.positions}
            expanded={diagram.expanded}
            viewport={diagram.viewport}
            theme={theme}
            tableId={visibleTable}
            relationshipId={visibleRelationship}
            jump={jump}
            selectTable={selectTable}
            selectRelationship={selectRelationship}
            setPositions={moveNodes}
            clearSelection={clearSelection}
            onViewport={(next) => {
              viewport.current = next;
              rememberViewport(workspaceId, diagram.id, next);
            }}
            autoLayout={() =>
              updateDiagram({
                positions: layoutDiagram(index.content.nodes, index.neighbors),
              })
            }
            toolbar={
              <>
                <TableFinder index={index} select={jumpToTable} />
                <label className="flex items-center gap-1.5 text-xs text-workspace-secondary">
                  View schema
                  <WorkspaceSelect
                    value={focused ? "" : filter}
                    disabled={Boolean(focused)}
                    onChange={(event) => {
                      const schema = event.target.value;
                      updateDiagram({ filter: schema });
                      if (
                        schema &&
                        index.tables.get(tableId)?.object.schema !== schema
                      )
                        clearSelection();
                    }}
                  >
                    <option value="">All schemas</option>
                    {schemas.map((schema) => (
                      <option key={schema}>{schema}</option>
                    ))}
                  </WorkspaceSelect>
                </label>
                {inspector !== true && (
                  <button
                    className={`${secondaryButton} ${inspector === undefined ? "erd-show-inspector" : ""}`}
                    onClick={() => setInspector(true)}
                  >
                    Show inspector
                  </button>
                )}
                {(filter || focused) && (
                  <div className="erd-view-count" role="status">
                    {content.nodes.length} of {totalNodes} tables ·{" "}
                    {content.edges.length} relationships
                    {focused && (
                      <button className={secondaryButton} onClick={toggleFocus}>
                        Show full diagram
                      </button>
                    )}
                  </div>
                )}
              </>
            }
          />
          {!content.nodes.length && (
            <p className="erd-empty-view" role="status">
              No tables in view. Change View schema or generate another capture.
            </p>
          )}
          {inspector !== false && (
            <DiagramInspector
              index={index}
              tableId={visibleTable}
              relationshipId={visibleRelationship}
              connectionId={connectionId}
              focused={Boolean(focused)}
              expanded={diagram.expanded.includes(visibleTable)}
              toggleExpanded={() =>
                updateDiagram({
                  expanded: diagram.expanded.includes(visibleTable)
                    ? diagram.expanded.filter((id) => id !== visibleTable)
                    : [...diagram.expanded, visibleTable],
                })
              }
              focusTable={toggleFocus}
              jump={jumpToTable}
              selectRelationship={selectRelationship}
              collapse={() => setInspector(false)}
              investigation={
                !canCaptureEvidence ? (
                  <p className="text-xs text-workspace-secondary">
                    Capturing ERD evidence in investigations is unavailable for
                    {engines[diagram.graph.engine].label}. You can save or
                    export the diagram.
                  </p>
                ) : (
                  investigation
                )
              }
            />
          )}
        </div>
      )}
      {dialog === "snapshots" && (
        <WorkspaceDialog title="Snapshots" close={() => setDialog(undefined)}>
          <div className="grid gap-2 p-4">
            {!saved.length && (
              <p className="text-sm text-workspace-secondary">
                No saved diagrams for this connection.
              </p>
            )}
            {saved.map((entry) => (
              <div
                key={entry.id}
                className="flex items-center justify-between gap-2 rounded border border-workspace-border p-2"
              >
                <div className="min-w-0">
                  <p className="truncate font-semibold">{entry.name}</p>
                  <p className="text-xs text-workspace-secondary">
                    {entry.graph.database} ·{" "}
                    {new Date(entry.graph.capturedAt).toLocaleString()}
                  </p>
                </div>
                <div className="flex gap-1">
                  <button
                    className={secondaryButton}
                    aria-label={`Open snapshot ${entry.name}`}
                    onClick={() => reopen(entry.id)}
                  >
                    Open
                  </button>
                  <button
                    className={secondaryButton}
                    aria-label={`Remove snapshot ${entry.name}`}
                    onClick={() => remove(entry.id)}
                  >
                    Remove
                  </button>
                </div>
              </div>
            ))}
          </div>
        </WorkspaceDialog>
      )}
      {dialog === "save" && (
        <WorkspaceDialog
          title="Save snapshot"
          close={() => setDialog(undefined)}
        >
          <form
            className="grid gap-3 p-4"
            onSubmit={(event) => {
              event.preventDefault();
              save();
            }}
          >
            <Field label="Diagram name">
              <input
                className={fieldControl}
                value={name}
                maxLength={120}
                onChange={(event) => setName(event.target.value)}
              />
            </Field>
            <button className={primaryButton} disabled={!name.trim()}>
              Save snapshot
            </button>
          </form>
        </WorkspaceDialog>
      )}
      {dialog === "export" && diagram && (
        <WorkspaceDialog
          title="Export diagram"
          close={() => setDialog(undefined)}
        >
          <form
            className="grid gap-3 p-4"
            onSubmit={(event) => {
              event.preventDefault();
              setDialog(undefined);
              void perform(async () => {
                if (await exportDiagram(format, diagram))
                  setMessage({ text: "Diagram exported." });
              });
            }}
          >
            <Field label="Format">
              <WorkspaceSelect
                value={format}
                onChange={(event) =>
                  setFormat(event.target.value as DiagramFormat)
                }
              >
                {formats.map((item) => (
                  <option key={item} value={item}>
                    {item.toUpperCase()}
                  </option>
                ))}
              </WorkspaceSelect>
            </Field>
            <button className={primaryButton}>Export diagram</button>
          </form>
        </WorkspaceDialog>
      )}
    </section>
  );
}
