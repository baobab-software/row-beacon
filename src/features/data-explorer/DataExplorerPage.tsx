import {
  ArrowDownUp,
  ChevronRight,
  Database,
  Download,
  Eye,
  Filter,
  Layers,
  RefreshCw,
  Search,
  Table2,
  X,
} from "lucide-react";
import {
  useEffect,
  useRef,
  useState,
  type CSSProperties,
  type KeyboardEvent as ReactKeyboardEvent,
  type PointerEvent as ReactPointerEvent,
} from "react";
import {
  controlFocus,
  NewConnectionButton,
  secondaryButton,
} from "../../components/ui/WorkspaceButtons";
import {
  EmptyState,
  Feedback,
  fieldControl,
  primaryButton,
  workspacePanel,
} from "../../components/ui/WorkspaceControls";
import { useDatabaseWorkspace } from "../database/context";
import { DatabaseSelectors } from "../database/DatabaseSelectors";
import { ResultTable } from "../database/ResultTable";
import { databaseService, operationMessage } from "../database/service";
import type { DatabaseObject, QueryOutput } from "../database/types";
import { useCatalog } from "../database/useCatalog";
import { closeTableTab, openTableTab, tableTabKey } from "./dataExplorerTabs";
import {
  OBJECTS_PANEL_DEFAULT_WIDTH,
  OBJECTS_PANEL_MAX_WIDTH,
  OBJECTS_PANEL_MIN_WIDTH,
  clampObjectsPanelWidth,
  readObjectsPanelWidth,
  storeObjectsPanelWidth,
} from "./objectPanelLayout";

const collator = new Intl.Collator(undefined, {
  numeric: true,
  sensitivity: "base",
});

function csvCell(value: string | null) {
  const raw = value ?? "";
  const safe =
    /^\s*[=+\-@]/.test(raw) && !/^[+-]?\d+(?:\.\d+)?$/.test(raw)
      ? `'${raw}`
      : raw;
  return `"${safe.replace(/"/g, '""')}"`;
}

function Preview({
  object,
  result,
  refresh,
  loading,
}: {
  object: DatabaseObject;
  result?: QueryOutput;
  refresh: () => void;
  loading: boolean;
}) {
  const [hidden, setHidden] = useState<number[]>([]);
  const [filter, setFilter] = useState<string>();
  const [sort, setSort] = useState({ column: -1, descending: false });
  const [notice, setNotice] = useState<{ text: string; error?: boolean }>();
  const [exporting, setExporting] = useState(false);
  const columns =
    result?.columns
      .map((_, index) => index)
      .filter((index) => !hidden.includes(index)) ?? [];
  const filterText = filter?.toLowerCase().trim();
  const rows =
    result?.rows.filter(
      (row) =>
        !filterText ||
        columns.some((index) => row[index]?.toLowerCase().includes(filterText)),
    ) ?? [];
  if (sort.column >= 0) {
    rows.sort(
      (a, b) =>
        (sort.descending ? -1 : 1) *
        collator.compare(a[sort.column] ?? "", b[sort.column] ?? ""),
    );
  }

  async function exportRows() {
    if (!result || exporting) return;
    setNotice(undefined);
    setExporting(true);
    try {
      const csv = [
        columns.map((index) => csvCell(result.columns[index])).join(","),
        ...rows.map((row) =>
          columns.map((index) => csvCell(row[index])).join(","),
        ),
      ].join("\r\n");
      if (await databaseService.exportCsv(csv))
        setNotice({ text: "Preview exported." });
    } catch (failure) {
      setNotice({
        text: operationMessage(failure, "Could not export the table preview."),
        error: true,
      });
    } finally {
      setExporting(false);
    }
  }

  return (
    <>
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-workspace-border px-3 py-2.5">
        <p
          title={`${object.schema}.${object.name}`}
          className="min-w-0 truncate text-xs font-semibold"
        >
          {object.schema}.{object.name}
        </p>
        <div className="flex flex-wrap items-center gap-1.5">
          <button
            type="button"
            disabled={loading}
            onClick={refresh}
            className={`disabled:opacity-50 ${secondaryButton}`}
          >
            <RefreshCw size={13} /> Refresh
          </button>
          <details className="relative">
            <summary
              className={`cursor-pointer list-none [&::-webkit-details-marker]:hidden ${secondaryButton}`}
            >
              <Eye size={13} /> Columns
            </summary>
            <div className="absolute top-full right-0 z-10 mt-1 grid max-h-50 w-48 gap-2 overflow-auto rounded-lg border border-workspace-border bg-workspace-elevated p-2.5">
              {result?.columns.map((name, index) => (
                <label key={index} className="flex items-center gap-2 text-xs">
                  <input
                    type="checkbox"
                    checked={!hidden.includes(index)}
                    onChange={(event) =>
                      setHidden(
                        event.target.checked
                          ? hidden.filter((item) => item !== index)
                          : [...hidden, index],
                      )
                    }
                    className="accent-workspace-emerald"
                  />
                  <span className="truncate" title={name}>
                    {name}
                  </span>
                </label>
              ))}
              {!result?.columns.length && (
                <p className="text-xs text-workspace-secondary">
                  No columns loaded.
                </p>
              )}
            </div>
          </details>
          <button
            type="button"
            aria-pressed={filter !== undefined}
            onClick={() => setFilter(filter === undefined ? "" : undefined)}
            className={secondaryButton}
          >
            <Filter size={13} /> Filter
          </button>
          <details className="relative">
            <summary
              className={`cursor-pointer list-none [&::-webkit-details-marker]:hidden ${secondaryButton}`}
            >
              <ArrowDownUp size={13} /> Sort
            </summary>
            <div className="absolute top-full right-0 z-10 mt-1 grid w-44 gap-2 rounded-lg border border-workspace-border bg-workspace-elevated p-2">
              <select
                aria-label="Sort preview column"
                value={sort.column}
                onChange={(event) =>
                  setSort({ ...sort, column: Number(event.target.value) })
                }
                className={fieldControl}
              >
                <option value={-1}>Default order</option>
                {result?.columns.map((column, index) => (
                  <option key={index} value={index}>
                    {column}
                  </option>
                ))}
              </select>
              <label className="flex items-center gap-2 text-xs">
                <input
                  type="checkbox"
                  checked={sort.descending}
                  onChange={(event) =>
                    setSort({ ...sort, descending: event.target.checked })
                  }
                  className="accent-workspace-emerald"
                />{" "}
                Descending
              </label>
            </div>
          </details>
          <button
            type="button"
            disabled={!result || columns.length === 0 || exporting}
            onClick={() => void exportRows()}
            className={`disabled:opacity-50 ${secondaryButton}`}
          >
            <Download size={13} /> {exporting ? "Exporting…" : "Export CSV"}
          </button>
        </div>
      </div>
      {filter !== undefined && (
        <div className="border-b border-workspace-border p-2.5">
          <input
            autoFocus
            type="search"
            aria-label="Filter loaded rows"
            placeholder="Filter loaded rows..."
            value={filter}
            onChange={(event) => setFilter(event.target.value)}
            className={fieldControl}
          />
        </div>
      )}
      {notice && (
        <div className="p-2.5">
          <Feedback message={notice.text} error={notice.error} />
        </div>
      )}
      {loading ? (
        <p role="status" className="p-5 text-sm text-workspace-secondary">
          Loading table preview…
        </p>
      ) : (
        result && (
          <>
            <ResultTable
              result={{ ...result, rows }}
              label="Table preview"
              columns={columns}
            />
            <p className="border-t border-workspace-border px-3 py-2 text-[11px] text-workspace-secondary">
              {rows.length} of {result.rows.length} loaded rows
              {result.truncated ? " · Preview size limit reached" : ""}
            </p>
          </>
        )
      )}
    </>
  );
}

export default function DataExplorerPage() {
  const { profiles, refresh } = useDatabaseWorkspace();
  const catalog = useCatalog();
  const [schema, setSchema] = useState("");
  const [tabs, setTabs] = useState<DatabaseObject[]>([]);
  const [tabsScope, setTabsScope] = useState("");
  const [activeKey, setActiveKey] = useState("");
  const [search, setSearch] = useState("");
  const [previews, setPreviews] = useState<
    Record<string, { key: string; result?: QueryOutput; error?: string }>
  >({});
  const [versions, setVersions] = useState<Record<string, number>>({});
  const connectionInput = useRef<HTMLSelectElement>(null);
  const objectSearch = useRef<HTMLInputElement>(null);
  const gridRef = useRef<HTMLDivElement>(null);
  const resizeDrag = useRef<
    | {
        pointerId: number;
        startX: number;
        startWidth: number;
      }
    | undefined
  >(undefined);
  const [objectsWidth, setObjectsWidth] = useState(readObjectsPanelWidth);
  const [resizingObjects, setResizingObjects] = useState(false);

  useEffect(() => {
    storeObjectsPanelWidth(objectsWidth);
  }, [objectsWidth]);
  const connection = catalog.profile;
  const scopeKey = JSON.stringify([connection?.id, catalog.database]);
  const openTabs = tabsScope === scopeKey ? tabs : [];
  const activeTab = openTabs.find((tab) => tableTabKey(tab) === activeKey);
  const activeTabKey = activeTab ? tableTabKey(activeTab) : "";
  const activeSchema = activeTab?.schema ?? "";
  const activeTable = activeTab?.name ?? "";
  const activeVersion = versions[activeTabKey] ?? 0;
  const activePreviewKey = activeTab
    ? JSON.stringify([scopeKey, activeSchema, activeTable, activeVersion])
    : "";
  const connectionId = connection?.id;
  const database = catalog.database;
  const sqlite = connection?.config.engine === "sqlite";

  useEffect(() => {
    setTabs([]);
    setTabsScope(scopeKey);
    setActiveKey("");
    setPreviews({});
    setVersions({});
    setSchema("");
  }, [scopeKey]);

  useEffect(() => {
    if (!connectionId || !activeTabKey || !activeSchema || !activeTable) return;
    if (previews[activeTabKey]?.key === activePreviewKey) return;
    let live = true;
    void databaseService
      .preview(connectionId, sqlite ? undefined : database, {
        schema: activeSchema,
        name: activeTable,
        kind: "",
      })
      .then(
        (result) => {
          if (live) {
            setPreviews((current) => ({
              ...current,
              [activeTabKey]: { key: activePreviewKey, result },
            }));
            void refresh();
          }
        },
        (error) => {
          if (live)
            setPreviews((current) => ({
              ...current,
              [activeTabKey]: {
                key: activePreviewKey,
                error: operationMessage(error, "Could not preview this table."),
              },
            }));
        },
      );
    return () => {
      live = false;
    };
  }, [
    activePreviewKey,
    activeTabKey,
    connectionId,
    database,
    activeSchema,
    activeTable,
    sqlite,
    refresh,
    previews,
  ]);

  function openTab(object: DatabaseObject) {
    const next = openTableTab(openTabs, object);
    setTabsScope(scopeKey);
    setTabs(next.tabs);
    setActiveKey(next.activeKey);
  }

  function closeTab(key: string) {
    const next = closeTableTab(openTabs, activeTabKey, key);
    setTabsScope(scopeKey);
    setTabs(next.tabs);
    setActiveKey(next.activeKey);
    setPreviews((current) => {
      const updated = { ...current };
      delete updated[key];
      return updated;
    });
    setVersions((current) => {
      const updated = { ...current };
      delete updated[key];
      return updated;
    });
  }

  function refreshTab(key: string) {
    setVersions((current) => ({
      ...current,
      [key]: (current[key] ?? 0) + 1,
    }));
  }

  useEffect(() => {
    const searchObjects = (event: KeyboardEvent) => {
      if (
        (event.ctrlKey || event.metaKey) &&
        event.key.toLowerCase() === "f" &&
        !document.querySelector("dialog[open]")
      ) {
        event.preventDefault();
        objectSearch.current?.focus();
      }
    };
    window.addEventListener("keydown", searchObjects);
    return () => window.removeEventListener("keydown", searchObjects);
  }, []);

  function startResizingObjects(event: ReactPointerEvent<HTMLDivElement>) {
    if (event.pointerType === "mouse" && event.button !== 0) return;
    event.preventDefault();
    event.currentTarget.focus({ preventScroll: true });
    event.currentTarget.setPointerCapture(event.pointerId);
    resizeDrag.current = {
      pointerId: event.pointerId,
      startX: event.clientX,
      startWidth: objectsWidth,
    };
    setResizingObjects(true);
  }

  function resizeObjects(event: ReactPointerEvent<HTMLDivElement>) {
    const drag = resizeDrag.current;
    if (!drag || drag.pointerId !== event.pointerId) return;
    const containerWidth = gridRef.current?.getBoundingClientRect().width;
    setObjectsWidth(
      clampObjectsPanelWidth(
        drag.startWidth + event.clientX - drag.startX,
        containerWidth,
      ),
    );
  }

  function stopResizingObjects(event: ReactPointerEvent<HTMLDivElement>) {
    if (resizeDrag.current?.pointerId !== event.pointerId) return;
    resizeDrag.current = undefined;
    setResizingObjects(false);
    if (event.currentTarget.hasPointerCapture(event.pointerId)) {
      event.currentTarget.releasePointerCapture(event.pointerId);
    }
  }

  function resizeObjectsWithKeyboard(
    event: ReactKeyboardEvent<HTMLDivElement>,
  ) {
    const step = event.shiftKey ? 48 : 16;
    const containerWidth = gridRef.current?.getBoundingClientRect().width;
    let next: number | undefined;
    if (event.key === "ArrowLeft") next = objectsWidth - step;
    else if (event.key === "ArrowRight") next = objectsWidth + step;
    else if (event.key === "Home") next = OBJECTS_PANEL_MIN_WIDTH;
    else if (event.key === "End") next = OBJECTS_PANEL_MAX_WIDTH;
    if (next === undefined) return;
    event.preventDefault();
    setObjectsWidth(clampObjectsPanelWidth(next, containerWidth));
  }

  const groups = catalog.schemas.filter((name) => !schema || name === schema);
  const found = search.trim().toLowerCase();

  return (
    <section
      aria-label="Data Explorer"
      className="flex h-full min-h-0 min-w-0 flex-col gap-3.5"
      style={{ "--objects-width": `${objectsWidth}px` } as CSSProperties}
    >
      <DatabaseSelectors
        catalog={catalog}
        schema={schema}
        setSchema={setSchema}
        labels
        connectionRef={connectionInput}
      />
      {catalog.error && <Feedback message={catalog.error} error />}
      <div
        ref={gridRef}
        className={`flex min-h-0 grow flex-col gap-2.5 @min-[43rem]:flex-row @min-[43rem]:gap-0 ${
          resizingObjects ? "select-none" : ""
        }`}
      >
        <aside
          aria-label="Database objects"
          className={`flex min-h-0 w-full flex-col p-2.5 @min-[43rem]:w-[var(--objects-width)] @min-[43rem]:max-w-[calc(100%_-_20rem)] @min-[43rem]:min-w-[11.25rem] @min-[43rem]:shrink-0 ${workspacePanel}`}
        >
          <h2 className="rounded-lg border border-workspace-emerald/30 bg-workspace-emerald/10 px-2.5 py-2 text-xs font-semibold text-workspace-emerald">
            Objects
          </h2>
          <label className="relative mt-2.5 block">
            <span className="sr-only">Search schemas and tables</span>
            <Search
              size={13}
              className="absolute top-3 left-2.5 text-workspace-secondary"
              aria-hidden="true"
            />
            <input
              ref={objectSearch}
              type="search"
              placeholder="Search schemas, tables..."
              value={search}
              onChange={(event) => setSearch(event.target.value)}
              className={`w-full pl-8 text-[11px] ${fieldControl}`}
            />
          </label>
          {catalog.loading ? (
            <p
              role="status"
              className="px-1 py-3 text-xs text-workspace-secondary"
            >
              Loading objects…
            </p>
          ) : (
            <div className="mt-2 min-h-0 flex-1 overflow-y-auto">
              {!groups.length && (
                <p className="px-1 py-3 text-xs text-workspace-secondary">
                  {connection
                    ? "No schemas available."
                    : "Select a connection to see database objects."}
                </p>
              )}
              {groups.map((name) => {
                const items = catalog.objects.filter(
                  (object) => object.schema === name,
                );
                const filtered =
                  !found || name.toLowerCase().includes(found)
                    ? items
                    : items.filter((item) =>
                        item.name.toLowerCase().includes(found),
                      );
                if (
                  found &&
                  !name.toLowerCase().includes(found) &&
                  !filtered.length
                )
                  return null;
                return (
                  <details
                    key={`${scopeKey}/${name}/${Boolean(found)}`}
                    open={
                      found || schema === name || groups.length === 1
                        ? true
                        : undefined
                    }
                  >
                    <summary
                      className={`flex cursor-pointer list-none items-center gap-1.5 rounded-md px-1.5 py-2 text-xs hover:bg-workspace-elevated [&::-webkit-details-marker]:hidden ${controlFocus}`}
                    >
                      <ChevronRight size={13} className="shrink-0" />
                      <Layers
                        size={14}
                        className="shrink-0 text-workspace-secondary"
                      />
                      <span className="min-w-0 truncate">{name}</span>
                      <span className="text-[10px] text-workspace-muted">
                        ({filtered.length})
                      </span>
                    </summary>
                    <ul className="ml-3">
                      {filtered.map((item) => (
                        <li key={tableTabKey(item)}>
                          <button
                            type="button"
                            title={`${item.name} · ${item.kind}`}
                            aria-pressed={tableTabKey(item) === activeTabKey}
                            onClick={() => openTab(item)}
                            className={`flex w-full cursor-pointer items-center gap-2 rounded-md px-2 py-1.5 text-left text-xs hover:bg-workspace-elevated aria-pressed:bg-workspace-emerald/12 aria-pressed:text-workspace-emerald ${controlFocus}`}
                          >
                            <Table2 size={14} className="shrink-0" />
                            <span className="truncate">{item.name}</span>
                          </button>
                        </li>
                      ))}
                    </ul>
                  </details>
                );
              })}
            </div>
          )}
        </aside>

        <div
          role="separator"
          aria-orientation="vertical"
          aria-label="Resize database objects panel"
          aria-valuemin={OBJECTS_PANEL_MIN_WIDTH}
          aria-valuemax={OBJECTS_PANEL_MAX_WIDTH}
          aria-valuenow={Math.round(objectsWidth)}
          tabIndex={0}
          onPointerDown={startResizingObjects}
          onPointerMove={resizeObjects}
          onPointerUp={stopResizingObjects}
          onPointerCancel={stopResizingObjects}
          onKeyDown={resizeObjectsWithKeyboard}
          onDoubleClick={() => setObjectsWidth(OBJECTS_PANEL_DEFAULT_WIDTH)}
          className={`group hidden w-3 shrink-0 cursor-col-resize touch-none items-center justify-center rounded-full outline-none @min-[43rem]:flex ${controlFocus}`}
        >
          <span
            aria-hidden="true"
            className={`h-10 w-1 rounded-full transition-colors group-focus-visible:bg-workspace-emerald ${
              resizingObjects
                ? "bg-workspace-emerald"
                : "bg-workspace-border group-hover:bg-workspace-emerald/70"
            }`}
          />
        </div>

        <div
          className={`flex min-h-0 min-w-0 flex-1 flex-col ${workspacePanel}`}
        >
          <div
            role="tablist"
            aria-label="Open tables"
            className="flex items-center gap-1 overflow-x-auto border-b border-workspace-border px-2"
          >
            {openTabs.length ? (
              openTabs.map((tab) => {
                const key = tableTabKey(tab);
                const active = key === activeTabKey;
                return (
                  <div
                    key={key}
                    role="presentation"
                    className={`-mb-px flex min-w-0 shrink-0 items-center border-b-2 ${
                      active ? "border-workspace-emerald" : "border-transparent"
                    }`}
                  >
                    <button
                      type="button"
                      role="tab"
                      aria-selected={active}
                      title={`${tab.schema}.${tab.name}`}
                      onClick={() => setActiveKey(key)}
                      className={`flex min-w-0 max-w-52 items-center gap-2 py-2.5 pr-1 pl-2 text-xs font-semibold ${
                        active
                          ? "text-workspace-text"
                          : "text-workspace-secondary hover:text-workspace-text"
                      } ${controlFocus}`}
                    >
                      <Table2
                        size={14}
                        className={`shrink-0 ${
                          active ? "text-workspace-emerald" : ""
                        }`}
                      />
                      <span className="truncate">{tab.name}</span>
                    </button>
                    <button
                      type="button"
                      aria-label={`Close ${tab.name}`}
                      title={`Close ${tab.schema}.${tab.name}`}
                      onClick={() => closeTab(key)}
                      className={`mr-1 rounded p-1 text-workspace-secondary hover:bg-workspace-elevated hover:text-workspace-text ${controlFocus}`}
                    >
                      <X size={13} />
                    </button>
                  </div>
                );
              })
            ) : (
              <span className="flex shrink-0 items-center gap-2 px-1.5 py-2.5 text-xs font-semibold text-workspace-secondary">
                <Table2 size={16} className="shrink-0" />
                Table Preview
              </span>
            )}
          </div>
          {!activeTab && (
            <div className="flex flex-wrap items-center justify-end gap-1.5 border-b border-workspace-border px-3 py-2.5">
              {[
                { label: "Refresh", Icon: RefreshCw },
                { label: "Columns", Icon: Eye },
                { label: "Filter", Icon: Filter },
                { label: "Sort", Icon: ArrowDownUp },
                { label: "Export CSV", Icon: Download },
              ].map(({ label, Icon }) => (
                <button
                  key={label}
                  type="button"
                  disabled
                  className={`opacity-45 ${secondaryButton}`}
                >
                  <Icon size={13} /> {label}
                </button>
              ))}
            </div>
          )}
          {!connection ? (
            <div className="grid grow place-items-center">
              <EmptyState
                icon={Database}
                title="Select a connection to explore your data"
                description="Choose a database connection and schema to view tables and records."
                spacious
              >
                {profiles.length ? (
                  <button
                    type="button"
                    onClick={() => connectionInput.current?.focus()}
                    className={primaryButton}
                  >
                    <Database size={15} /> Select connection
                  </button>
                ) : (
                  <NewConnectionButton />
                )}
              </EmptyState>
            </div>
          ) : openTabs.length ? (
            openTabs.map((tab) => {
              const key = tableTabKey(tab);
              const version = versions[key] ?? 0;
              const previewKey = JSON.stringify([
                scopeKey,
                tab.schema,
                tab.name,
                version,
              ]);
              const preview = previews[key];
              const match = preview?.key === previewKey ? preview : undefined;
              return (
                <div
                  key={key}
                  className={
                    key === activeTabKey
                      ? "flex min-h-0 flex-1 flex-col"
                      : "hidden"
                  }
                >
                  <Preview
                    object={tab}
                    result={match?.result}
                    loading={!match}
                    refresh={() => refreshTab(key)}
                  />
                  {match?.error && (
                    <div className="p-3">
                      <Feedback message={match.error} error />
                    </div>
                  )}
                </div>
              );
            })
          ) : (
            <div className="grid grow place-items-center">
              <EmptyState
                icon={Table2}
                title="Select a table or view"
                description="Choose a database object to preview its records."
              >
                {catalog.objects.length === 0 && (
                  <button
                    type="button"
                    onClick={catalog.reload}
                    className={secondaryButton}
                  >
                    <RefreshCw size={14} /> Reload objects
                  </button>
                )}
              </EmptyState>
            </div>
          )}
        </div>
      </div>
    </section>
  );
}
