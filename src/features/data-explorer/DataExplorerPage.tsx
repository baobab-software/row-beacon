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
  WorkspaceSelect,
} from "../../components/ui/WorkspaceControls";
import { useDatabaseWorkspace } from "../database/context";
import { DatabaseSelectors } from "../database/DatabaseSelectors";
import { ResultTable } from "../database/ResultTable";
import { databaseService, operationMessage } from "../database/service";
import type {
  BrowseOptions,
  BrowseResult,
  DatabaseObject,
  TableStructure,
} from "../database/types";
import { erdHref, routeParams } from "../erd/model";
import { useWorkspaceHash } from "../workspace/navigation";
import { TableInspector } from "./TableInspector";
import {
  browsableObjectsInSchema,
  filterForRelationship,
  isBrowsableObject,
  objectsInSchema,
  referencesFrom,
  type RelationshipFilters,
} from "./relationships";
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

function Preview({
  object,
  id,
  database,
  visible,
  initialFilters,
  initialPanel = "data",
  openRelated,
}: {
  object: DatabaseObject;
  id: string;
  database: string;
  visible: boolean;
  initialFilters?: RelationshipFilters;
  initialPanel?: "data" | "structure";
  openRelated: (
    schema: string,
    table: string,
    filters?: RelationshipFilters,
  ) => void;
}) {
  const [hidden, setHidden] = useState<number[]>([]);
  const [showFilter, setShowFilter] = useState(false);
  const [draft, setDraft] = useState("");
  const [filterColumn, setFilterColumn] = useState("");
  const [operator, setOperator] = useState<
    "contains" | "eq" | "is_null" | "is_not_null"
  >("contains");
  const [filters, setFilters] =
    useState<BrowseOptions["filters"]>(initialFilters);
  const [structure, setStructure] = useState<TableStructure>();
  const [structureError, setStructureError] = useState<string>();
  const [structureVersion, setStructureVersion] = useState(0);
  const [sort, setSort] = useState({ column: "", descending: false });
  const [offsets, setOffsets] = useState([0]);
  const [version, setVersion] = useState(0);
  const [panel, setPanel] = useState<"data" | "structure">(initialPanel);
  const [response, setResponse] = useState<{
    key: string;
    data?: BrowseResult;
    error?: string;
  }>();
  const offset = offsets[offsets.length - 1] ?? 0;
  const requestKey = JSON.stringify([
    id,
    database,
    object.schema,
    object.name,
    filters,
    sort,
    offset,
    version,
  ]);
  const available = isBrowsableObject(object);
  const columns = response?.data?.columns ?? [];
  const result = response?.key === requestKey ? response.data : undefined;
  const error = response?.key === requestKey ? response.error : undefined;
  const outgoing =
    structure?.relationships.filter((item) => referencesFrom(object, item)) ??
    [];
  const relatedColumns = new Set(
    outgoing.flatMap((item) => item.sourceColumns),
  );

  useEffect(() => {
    if (!visible || !available || structure || structureError) return;
    let live = true;
    void databaseService.structure(id, database, object).then(
      (data) => {
        if (live) setStructure(data);
      },
      (failure) => {
        if (live)
          setStructureError(
            operationMessage(failure, "Could not read table metadata."),
          );
      },
    );
    return () => {
      live = false;
    };
  }, [
    available,
    database,
    id,
    object,
    structure,
    structureError,
    structureVersion,
    visible,
  ]);

  useEffect(() => {
    if (!visible || !available || panel !== "data") return;
    let live = true;
    void databaseService
      .preview(id, database, object, {
        offset,
        filters,
        sort: sort.column ? [sort] : [],
      })
      .then(
        (data) => {
          if (live) setResponse({ key: requestKey, data });
        },
        (failure) => {
          if (live)
            setResponse({
              key: requestKey,
              error: operationMessage(
                failure,
                "Could not preview this object.",
              ),
            });
        },
      );
    return () => {
      live = false;
    };
  }, [
    available,
    database,
    filters,
    id,
    object,
    offset,
    panel,
    requestKey,
    sort,
    visible,
  ]);

  if (!available)
    return (
      <div className="grid gap-2 p-4">
        <h3 className="font-semibold">
          {object.schema}.{object.name}
        </h3>
        <p className="text-sm text-workspace-secondary">
          {object.kind}
          {object.detail !== null &&
            object.detail !== undefined &&
            ` (${object.detail})`}
        </p>
      </div>
    );

  return (
    <>
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-workspace-border p-2.5">
        <div className="flex gap-1">
          {(["data", "structure"] as const).map((item) => (
            <button
              key={item}
              type="button"
              aria-pressed={panel === item}
              onClick={() => setPanel(item)}
              className={`capitalize aria-pressed:text-workspace-emerald ${secondaryButton}`}
            >
              {item}
            </button>
          ))}
        </div>
        {panel === "data" && (
          <div className="flex flex-wrap items-center gap-1.5">
            <button
              type="button"
              onClick={() => {
                setVersion((current) => current + 1);
                setStructure(undefined);
                setStructureError(undefined);
                setStructureVersion((current) => current + 1);
              }}
              className={secondaryButton}
            >
              <RefreshCw size={13} /> Refresh
            </button>
            <details className="relative">
              <summary
                className={`cursor-pointer list-none [&::-webkit-details-marker]:hidden ${secondaryButton}`}
              >
                <Eye size={13} /> Columns
              </summary>
              <div className="absolute top-full right-0 z-20 mt-1 grid max-h-50 w-48 gap-2 overflow-auto rounded-lg border border-workspace-border bg-workspace-elevated p-2.5">
                {columns.map(({ name }, index) => (
                  <label key={index} className="workspace-choice">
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
                    />
                    <span className="truncate" title={name}>
                      {name}
                    </span>
                  </label>
                ))}
                {!columns.length && (
                  <p className="text-xs text-workspace-muted">
                    No columns loaded.
                  </p>
                )}
              </div>
            </details>
            <button
              type="button"
              aria-pressed={showFilter}
              onClick={() => setShowFilter(!showFilter)}
              className={secondaryButton}
            >
              <Filter size={13} /> Filter
              {filters?.length ? ` (${filters.length})` : ""}
            </button>
            <details className="relative">
              <summary
                className={`cursor-pointer list-none [&::-webkit-details-marker]:hidden ${secondaryButton}`}
              >
                <ArrowDownUp size={13} /> Sort
              </summary>
              <div className="absolute top-full right-0 z-20 mt-1 grid w-44 gap-2 rounded-lg border border-workspace-border bg-workspace-elevated p-2">
                <WorkspaceSelect
                  aria-label="Sort preview column"
                  value={sort.column}
                  onChange={(event) => {
                    setSort({ ...sort, column: event.target.value });
                    setOffsets([0]);
                  }}
                >
                  <option value="">Default order</option>
                  {columns.map(({ name }) => (
                    <option key={name}>{name}</option>
                  ))}
                </WorkspaceSelect>
                <label className="workspace-choice">
                  <input
                    type="checkbox"
                    checked={sort.descending}
                    onChange={(event) => {
                      setSort({ ...sort, descending: event.target.checked });
                      setOffsets([0]);
                    }}
                  />
                  Descending
                </label>
              </div>
            </details>
          </div>
        )}
      </div>
      {panel === "structure" ? (
        structure ? (
          <TableInspector structure={structure} openRelated={openRelated} />
        ) : structureError ? (
          <div className="grid gap-2 p-3">
            <Feedback message={structureError} error />
            <button
              type="button"
              className={`w-fit ${secondaryButton}`}
              onClick={() => setStructureError(undefined)}
            >
              Retry
            </button>
          </div>
        ) : (
          <p role="status" className="p-4 text-sm text-workspace-secondary">
            Reading table structure…
          </p>
        )
      ) : (
        <>
          {initialFilters && filters === initialFilters && (
            <div className="flex flex-wrap items-center gap-2 border-b border-workspace-border px-3 py-2 text-xs">
              <span className="text-workspace-secondary">Related rows</span>
              {initialFilters.map(({ column, value }) => (
                <code
                  key={column}
                  className="max-w-full break-all rounded bg-workspace-elevated px-2 py-1"
                >
                  {column} = {JSON.stringify(value)}
                </code>
              ))}
              <button
                type="button"
                className={secondaryButton}
                onClick={() => {
                  setFilters(undefined);
                  setOffsets([0]);
                }}
              >
                Clear relationship filter
              </button>
            </div>
          )}
          {showFilter && (
            <form
              className="flex flex-wrap gap-2 border-b border-workspace-border p-2.5"
              onSubmit={(event) => {
                event.preventDefault();
                if (!filterColumn) return;
                setFilters([{ column: filterColumn, operator, value: draft }]);
                setOffsets([0]);
              }}
            >
              <WorkspaceSelect
                aria-label="Filter column"
                value={filterColumn}
                onChange={(event) => setFilterColumn(event.target.value)}
              >
                <option value="">Choose a column</option>
                {columns.map(({ name }) => (
                  <option key={name}>{name}</option>
                ))}
              </WorkspaceSelect>
              <WorkspaceSelect
                aria-label="Filter operator"
                value={operator}
                onChange={(event) =>
                  setOperator(event.target.value as typeof operator)
                }
              >
                <option value="contains">Contains</option>
                <option value="eq">Equals</option>
                <option value="is_null">Is NULL</option>
                <option value="is_not_null">Is not NULL</option>
              </WorkspaceSelect>
              {!operator.startsWith("is_") && (
                <input
                  type="search"
                  aria-label="Filter value"
                  value={draft}
                  onChange={(event) => setDraft(event.target.value)}
                  className={fieldControl}
                />
              )}
              <button
                type="submit"
                disabled={!filterColumn}
                className={secondaryButton}
              >
                Apply
              </button>
              <button
                type="button"
                onClick={() => {
                  setFilters(undefined);
                  setDraft("");
                  setOffsets([0]);
                }}
                className={secondaryButton}
              >
                Clear
              </button>
            </form>
          )}
          {error ? (
            <div className="p-3">
              <Feedback message={error} error />
            </div>
          ) : result ? (
            <>
              <ResultTable
                key={requestKey}
                result={result}
                label="Table preview"
                offset={offset}
                relatedColumns={relatedColumns}
                cellActions={(row, column) =>
                  outgoing.flatMap((item) => {
                    if (!item.sourceColumns.includes(column)) return [];
                    const match = filterForRelationship(
                      item,
                      result.columns,
                      row,
                    );
                    if (!match) return [];
                    return [
                      {
                        label: `Open ${item.targetSchema}.${item.targetTable} (${item.targetColumns.join(", ")})`,
                        select: () =>
                          openRelated(
                            item.targetSchema,
                            item.targetTable,
                            match,
                          ),
                      },
                    ];
                  })
                }
                columns={result.columns.flatMap((_, index) =>
                  hidden.includes(index) ? [] : [index],
                )}
              />
              <div className="flex flex-wrap items-center justify-between gap-2 border-t border-workspace-border p-2 text-xs">
                <span className="text-workspace-secondary">
                  {result.rows.length
                    ? `Rows ${offset + 1}–${offset + result.rows.length}`
                    : "0 rows"}{" "}
                  · {result.elapsedMs} ms
                </span>
                <div className="flex gap-2">
                  <button
                    type="button"
                    className={secondaryButton}
                    disabled={offsets.length < 2}
                    onClick={() => setOffsets(offsets.slice(0, -1))}
                  >
                    Previous
                  </button>
                  <button
                    type="button"
                    className={secondaryButton}
                    disabled={!result.hasMore}
                    onClick={() =>
                      setOffsets([...offsets, offset + result.rows.length])
                    }
                  >
                    Next
                  </button>
                </div>
              </div>
            </>
          ) : (
            <p role="status" className="p-5 text-sm text-workspace-secondary">
              Loading table preview…
            </p>
          )}
        </>
      )}
    </>
  );
}

export default function DataExplorerPage() {
  const { profiles, activeId } = useDatabaseWorkspace();
  const hash = useWorkspaceHash();
  return (
    <Explorer key={hash} profiles={profiles} activeId={activeId} hash={hash} />
  );
}

function Explorer({
  profiles,
  activeId,
  hash,
}: {
  profiles: ReturnType<typeof useDatabaseWorkspace>["profiles"];
  activeId: string;
  hash: string;
}) {
  const params = routeParams(hash);
  const initialDatabase =
    params.get("connection") === activeId
      ? (params.get("database") ?? undefined)
      : undefined;
  const schema = params.get("schema");
  const name = params.get("table");
  const initialTable =
    initialDatabase && schema && name
      ? { schema, name, kind: params.get("kind") ?? "table" }
      : undefined;
  const catalog = useCatalog(true, { relationsOnly: true, initialDatabase });
  const [schemaChoice, setSchemaChoice] = useState({ scope: "", schema: "" });
  const [tabFilters, setTabFilters] = useState<
    Record<
      string,
      {
        filters: RelationshipFilters;
        version: number;
      }
    >
  >({});
  const [tabs, setTabs] = useState<DatabaseObject[]>(() =>
    initialTable ? [initialTable] : [],
  );
  const [tabsScope, setTabsScope] = useState(() =>
    initialTable ? JSON.stringify([activeId, initialDatabase]) : "",
  );
  const [activeKey, setActiveKey] = useState("");
  const [search, setSearch] = useState("");
  const connectionInput = useRef<HTMLButtonElement>(null);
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
  const selectedSchema =
    schemaChoice.scope === scopeKey ? schemaChoice.schema : "";
  const visibleTabs = objectsInSchema(openTabs, selectedSchema);
  const activeTab =
    visibleTabs.find((tab) => tableTabKey(tab) === activeKey) ?? visibleTabs[0];
  const activeTabKey = activeTab ? tableTabKey(activeTab) : "";
  const connectionId = connection?.id;
  const database = catalog.database;
  const erdTables = visibleTabs.filter(
    ({ kind }) => kind === "table" || kind === "foreign_table",
  );
  const activeErdTable =
    activeTab && erdTables.includes(activeTab) ? activeTab : undefined;
  const [openSchemas, setOpenSchemas] = useState<string[]>([]);
  const [searchAll, setSearchAll] = useState(false);

  function selectSchema(schema: string) {
    setSchemaChoice({ scope: scopeKey, schema });
    setSearchAll(false);
    if (schema) catalog.loadSchema(schema);
  }

  function openTab(object: DatabaseObject, filters?: RelationshipFilters) {
    const next = openTableTab(openTabs, object);
    setTabsScope(scopeKey);
    setTabs(next.tabs);
    setActiveKey(next.activeKey);
    if (filters) {
      setTabFilters((current) => {
        const tab = tabsScope === scopeKey ? current : {};
        return {
          ...tab,
          [next.activeKey]: {
            filters,
            version: (tab[next.activeKey]?.version ?? 0) + 1,
          },
        };
      });
    } else if (tabsScope !== scopeKey) {
      setTabFilters({});
    }
  }

  function openRelated(
    schema: string,
    table: string,
    filters?: RelationshipFilters,
  ) {
    if (
      catalog.capabilities?.supportsSchemas === false &&
      schema !== database
    ) {
      const object = { schema, name: table, kind: "table" };
      const next = openTableTab([], object);
      catalog.selectDatabase(schema);
      setTabsScope(JSON.stringify([connectionId, schema]));
      setTabs(next.tabs);
      setActiveKey(next.activeKey);
      setTabFilters(
        filters ? { [next.activeKey]: { filters, version: 1 } } : {},
      );
      setOpenSchemas((current) => [...new Set([...current, schema])]);
      return;
    }
    if (selectedSchema && selectedSchema !== schema) {
      selectSchema(schema);
      setSearch("");
    }
    const object = catalog
      .schemaObjects(schema)
      ?.data?.find(
        (item) =>
          item.schema === schema &&
          item.name === table &&
          isBrowsableObject(item),
      ) ?? { schema, name: table, kind: "table" };
    openTab(object, filters);
  }

  function closeTab(key: string) {
    const next = closeTableTab(openTabs, activeTabKey, key);
    setTabsScope(scopeKey);
    setTabs(next.tabs);
    setActiveKey(next.activeKey);
    setTabFilters((current) => {
      const next = { ...current };
      delete next[key];
      return next;
    });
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

  const groups = selectedSchema ? [selectedSchema] : catalog.schemas;
  const found = search.trim().toLowerCase();

  return (
    <section
      aria-label="Data Explorer"
      className="flex h-full min-h-0 min-w-0 flex-col gap-3.5"
      style={{ "--objects-width": `${objectsWidth}px` } as CSSProperties}
    >
      <DatabaseSelectors
        catalog={catalog}
        schema={selectedSchema}
        setSchema={selectSchema}
        allSchemas
        labels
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
      {connection &&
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
              onChange={(event) => {
                setSearch(event.target.value);
                setSearchAll(false);
              }}
              className={`w-full pl-8 text-[11px] ${fieldControl}`}
            />
          </label>
          {catalog.connected && (
            <div className="mt-2 flex flex-wrap gap-1">
              <button
                type="button"
                onClick={catalog.reload}
                className={secondaryButton}
              >
                <RefreshCw size={13} /> Refresh schema
              </button>
              {connectionId && catalog.capabilities?.supportsSchemaGraph && (
                <>
                  <a
                    className={secondaryButton}
                    href={erdHref(connectionId, database, {
                      mode: "schema",
                      schema: selectedSchema,
                      tables: [],
                    })}
                  >
                    View schema ERD
                  </a>
                  {erdTables.length > 0 && (
                    <a
                      className={secondaryButton}
                      href={erdHref(connectionId, database, {
                        mode: "selected",
                        schema: selectedSchema,
                        tables: erdTables,
                      })}
                    >
                      Diagram open tables
                    </a>
                  )}
                  {activeErdTable && (
                    <a
                      className={secondaryButton}
                      href={erdHref(connectionId, database, {
                        mode: "related",
                        schema: activeErdTable.schema,
                        tables: [activeErdTable],
                      })}
                    >
                      Diagram related tables
                    </a>
                  )}
                </>
              )}
              {found && !selectedSchema && !searchAll && (
                <button
                  type="button"
                  className={secondaryButton}
                  onClick={() => {
                    setSearchAll(true);
                    groups.forEach((name) => catalog.loadSchema(name));
                  }}
                >
                  Search all schemas
                </button>
              )}
            </div>
          )}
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
                const loaded = catalog.schemaObjects(name);
                const items = browsableObjectsInSchema(
                  loaded?.data ?? [],
                  name,
                );
                const expanded =
                  openSchemas.includes(name) ||
                  selectedSchema === name ||
                  catalog.capabilities?.supportsSchemas === false ||
                  searchAll;
                const filtered =
                  !found || name.toLowerCase().includes(found)
                    ? items
                    : items.filter((item) =>
                        item.name.toLowerCase().includes(found),
                      );
                if (
                  found &&
                  !name.toLowerCase().includes(found) &&
                  loaded?.data &&
                  !filtered.length
                )
                  return null;
                return (
                  <details
                    key={`${scopeKey}/${catalog.generation}/${name}/${Boolean(found)}`}
                    open={expanded}
                    onToggle={(event) => {
                      const open = event.currentTarget.open;
                      if (open) catalog.loadSchema(name);
                      if (open !== expanded)
                        setOpenSchemas((current) =>
                          open
                            ? [...new Set([...current, name])]
                            : current.filter((item) => item !== name),
                        );
                    }}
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
                        {loaded?.data && `(${filtered.length})`}
                      </span>
                    </summary>
                    {expanded && !loaded?.data && (
                      <div className="p-2 text-xs text-workspace-secondary">
                        {loaded?.error ? (
                          <>
                            <Feedback message={loaded.error} error />
                            <button
                              type="button"
                              className={secondaryButton}
                              onClick={() => catalog.loadSchema(name, true)}
                            >
                              Retry
                            </button>
                          </>
                        ) : (
                          "Loading objects…"
                        )}
                      </div>
                    )}
                    {loaded?.data && !filtered.length && (
                      <p className="p-2 text-xs text-workspace-muted">
                        No matching objects.
                      </p>
                    )}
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
            {visibleTabs.length ? (
              visibleTabs.map((tab) => {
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
          ) : !activeTab ? (
            <div className="grid grow place-items-center">
              <EmptyState
                icon={Table2}
                title="Select a table or view"
                description="Choose a database object to preview its records."
              >
                {catalog.schemas.length === 0 && (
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
          ) : null}
          {openTabs.map((tab) => {
            const key = tableTabKey(tab);
            const active = key === activeTabKey;
            return (
              <div
                key={key}
                className={active ? "flex min-h-0 flex-1 flex-col" : "hidden"}
              >
                {connectionId && catalog.connected && (
                  <Preview
                    key={tabFilters[key]?.version ?? 0}
                    object={tab}
                    initialFilters={tabFilters[key]?.filters}
                    initialPanel={
                      initialTable && key === tableTabKey(initialTable)
                        ? "structure"
                        : "data"
                    }
                    openRelated={openRelated}
                    id={connectionId}
                    database={database}
                    visible={active}
                  />
                )}
              </div>
            );
          })}
        </div>
      </div>
    </section>
  );
}
