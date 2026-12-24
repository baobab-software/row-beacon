import {
  Background,
  BaseEdge,
  Handle,
  Position,
  ReactFlow,
  ReactFlowProvider,
  ViewportPortal,
  getSmoothStepPath,
  getViewportForBounds,
  useViewportStore,
  type Edge,
  type EdgeProps,
  type Node,
  type NodeProps,
  type ReactFlowInstance,
} from "@xyflow/react";
import "@xyflow/react/dist/style.css";
import { Maximize, Minus, Plus } from "lucide-react";
import {
  createContext,
  memo,
  useContext,
  useEffect,
  useMemo,
  useRef,
  type ReactNode,
  type ComponentProps,
} from "react";
import { secondaryButton } from "../../components/ui/WorkspaceButtons";
import type { WorkspaceTheme } from "../workspace/useWorkspaceTheme";
import {
  canvasColumns,
  columnKeys,
  definitionsMeasure,
  detailZoom,
  edgeKey,
  edgeStyles,
  mapRelationshipPaths,
  nodeHeight,
  objectKey,
  qualifiedName,
  readableZoom,
  relationshipStatus,
  recordDiagramMeasure,
  rowHeight,
  tableWidth,
  type DiagramContent,
  type DiagramIndex,
  type DiagramViewport,
  type Point,
} from "./model";
import "./erd.css";

type TableNode = Node<
  {
    entry: DiagramContent["nodes"][number];
    keys: ReturnType<typeof columnKeys>;
    columns: ReturnType<typeof canvasColumns>;
  },
  "table"
>;

type RelationshipEdge = Edge<
  {
    offset: number;
    pairs: { from: number | undefined; to: number | undefined }[];
  },
  "relationship"
>;

const Selection = createContext({ tableId: "", relationshipId: "" });

const DiagramTable = memo(function DiagramTable({
  id,
  data,
}: NodeProps<TableNode>) {
  const { tableId } = useContext(Selection);
  const details = useViewportStore((state) => state.transform[2] >= detailZoom);
  const { object, table } = data.entry;
  return (
    <div className="erd-table" data-active={tableId === id}>
      <Handle
        type="source"
        position={Position.Right}
        isConnectable={false}
        className="erd-port"
      />
      <Handle
        type="target"
        position={Position.Left}
        isConnectable={false}
        className="erd-port"
      />
      <div className="erd-table-title" title={qualifiedName(object)}>
        <strong>{object.name}</strong>
        <small>{object.schema}</small>
      </div>
      {details && table && (
        <ul>
          {data.columns.map((column) => (
            <li
              className="erd-column"
              key={column.name}
              title={`${column.name} · ${column.dataType}`}
            >
              <span className="truncate">{column.name}</span>
              <span className="erd-key">
                {data.keys.get(column.name)?.join("/")}
              </span>
              <span className="truncate text-right text-workspace-secondary">
                {column.dataType}
              </span>
            </li>
          ))}
          {table.columns.length > data.columns.length && (
            <li className="erd-more">
              +{table.columns.length - data.columns.length} columns
            </li>
          )}
        </ul>
      )}
      {details && !table && <p className="erd-more">Outside capture scope</p>}
    </div>
  );
});

const DiagramRelationship = memo(function DiagramRelationship({
  id,
  source,
  target,
  sourceX,
  sourceY,
  targetX,
  targetY,
  style,
  data,
}: EdgeProps<RelationshipEdge>) {
  const { tableId, relationshipId } = useContext(Selection);
  const active = relationshipId
    ? relationshipId === id
    : tableId === source || tableId === target;
  const details = useViewportStore((state) => state.transform[2] >= detailZoom);
  const loop = source === target;
  const reverse = !loop && sourceX - tableWidth / 2 > targetX + tableWidth / 2;
  const fromX = reverse ? sourceX - tableWidth : sourceX;
  const toX = reverse ? targetX + tableWidth : targetX;
  const pairs =
    details && data?.pairs.length
      ? data.pairs
      : [{ from: undefined, to: undefined }];
  const color = String(style?.stroke);
  return (
    <g
      opacity={(relationshipId || tableId) && !active ? 0.28 : 1}
      data-active={active}
    >
      {pairs.map(({ from, to }, index) => {
        const sy =
          sourceY +
          (from === undefined ? 0 : nodeHeight / 2 + rowHeight * (from + 0.5));
        const ty =
          targetY +
          (to === undefined ? 0 : nodeHeight / 2 + rowHeight * (to + 0.5));
        const offset = (data?.offset ?? 0) + index * 7;
        const path = connectorPath(
          fromX,
          sy,
          toX,
          ty,
          loop,
          reverse,
          offset,
          Math.min(sourceY, targetY),
        );
        return (
          <g
            key={index}
            data-column-pair={
              from !== undefined || to !== undefined ? "" : undefined
            }
          >
            <BaseEdge
              path={path}
              interactionWidth={14}
              style={{ ...style, strokeWidth: active ? 2.4 : 1.4 }}
            />
            <circle cx={fromX} cy={sy} r={active ? 3.4 : 2.4} fill={color} />
            <circle cx={toX} cy={ty} r={active ? 3.4 : 2.4} fill={color} />
          </g>
        );
      })}
    </g>
  );
});

function connectorPath(
  fromX: number,
  sy: number,
  toX: number,
  ty: number,
  loop: boolean,
  reverse: boolean,
  offset: number,
  top: number,
) {
  const lift = Math.min(82, 25 + offset);
  if (loop)
    return `M ${fromX},${sy} h ${lift} V ${top - lift} H ${toX - lift} V ${ty} H ${toX}`;
  return getSmoothStepPath({
    sourceX: fromX,
    sourceY: sy,
    targetX: toX,
    targetY: ty,
    sourcePosition: reverse ? Position.Left : Position.Right,
    targetPosition: reverse ? Position.Right : Position.Left,
    borderRadius: 6,
    offset: Math.min(80, 16 + offset),
  })[0];
}

const noEdges: RelationshipEdge[] = [];
const noNodes: TableNode[] = [];

function OverviewEdges({
  edges,
  positions,
}: {
  edges: RelationshipEdge[];
  positions: Record<string, Point>;
}) {
  const { tableId, relationshipId } = useContext(Selection);
  const paths = useMemo(
    () =>
      edges.flatMap((edge) => {
        const source = positions[edge.source],
          target = positions[edge.target];
        if (!source || !target) return [];
        const reverse = source.x > target.x;
        const fromX = source.x + (reverse ? 0 : tableWidth);
        const toX = target.x + (reverse ? tableWidth : 0);
        const sy = source.y + nodeHeight / 2;
        const ty = target.y + nodeHeight / 2;
        return [
          {
            edge,
            path: connectorPath(
              fromX,
              sy,
              toX,
              ty,
              edge.source === edge.target,
              reverse,
              edge.data?.offset ?? 0,
              Math.min(sy, ty),
            ),
          },
        ];
      }),
    [edges, positions],
  );
  const groups = new Map<
    string,
    { paths: string[]; stroke?: string; dash?: string; active: boolean }
  >();
  for (const { edge, path } of paths) {
    const active = relationshipId
      ? edge.id === relationshipId
      : edge.source === tableId || edge.target === tableId;
    const stroke = edge.style?.stroke;
    const dash = edge.style?.strokeDasharray?.toString();
    const key = `${stroke}|${dash}|${active}`;
    const group = groups.get(key) ?? { paths: [], stroke, dash, active };
    group.paths.push(path);
    groups.set(key, group);
  }
  return (
    <ViewportPortal>
      <svg
        className="erd-overview-edges"
        width="1"
        height="1"
        aria-hidden="true"
      >
        {[...groups].map(([key, { paths, stroke, dash, active }]) => (
          <path
            key={key}
            d={paths.join(" ")}
            stroke={stroke}
            strokeDasharray={dash}
            fill="none"
            strokeWidth={active ? 3 : 1.6}
            opacity={(tableId || relationshipId) && !active ? 0.28 : 1}
          />
        ))}
      </svg>
    </ViewportPortal>
  );
}

const OverviewTables = memo(function OverviewTables({
  nodes,
  tableId,
  select,
}: {
  nodes: TableNode[];
  tableId: string;
  select: (id: string) => void;
}) {
  return (
    <ViewportPortal>
      <svg className="erd-overview-tables" width="1" height="1">
        {nodes.map(({ id, position, data, ariaLabel }) => (
          <g
            key={id}
            role="button"
            aria-label={ariaLabel}
            tabIndex={0}
            data-active={id === tableId}
            transform={`translate(${position.x} ${position.y})`}
            onClick={(event) => {
              event.stopPropagation();
              select(id);
            }}
            onKeyDown={(event) => {
              if (event.key !== "Enter" && event.key !== " ") return;
              event.preventDefault();
              select(id);
            }}
          >
            <rect width={tableWidth} height={nodeHeight} rx="4" />
            <text x="8" y="22" aria-hidden="true">
              {data.entry.object.name.length > 26
                ? `${data.entry.object.name.slice(0, 25)}…`
                : data.entry.object.name}
            </text>
          </g>
        ))}
      </svg>
    </ViewportPortal>
  );
});

function graphBounds(nodes: TableNode[]) {
  const x = Math.min(...nodes.map(({ position }) => position.x));
  const y = Math.min(...nodes.map(({ position }) => position.y));
  return {
    x,
    y,
    width:
      Math.max(...nodes.map(({ position }) => position.x + tableWidth)) - x,
    height:
      Math.max(
        ...nodes.map(
          ({ position, data }) =>
            position.y + nodeHeight + data.columns.length * rowHeight,
        ),
      ) - y,
  };
}

function DiagramMinimap({
  nodes,
  tableId,
  bounds,
  flow,
}: {
  nodes: TableNode[];
  tableId: string;
  bounds: ReturnType<typeof graphBounds>;
  flow: React.RefObject<ReactFlowInstance<TableNode, RelationshipEdge> | null>;
}) {
  const transform = useViewportStore((state) => state.transform);
  const width = useViewportStore((state) => state.width);
  const height = useViewportStore((state) => state.height);
  const positions = useMemo(
    () =>
      nodes.map(({ id, position }) => {
        return { id, ...position };
      }),
    [nodes],
  );
  const tablePath = useMemo(
    () =>
      positions
        .map(
          ({ x, y }) =>
            `M${x},${y}h${tableWidth}v${nodeHeight * 2}h-${tableWidth}Z`,
        )
        .join(" "),
    [positions],
  );
  const active = positions.find(({ id }) => id === tableId);
  const [x, y, zoom] = transform;
  if (!nodes.length) return null;
  return (
    <svg
      className="erd-minimap nodrag nopan"
      role="img"
      aria-label="Schema diagram overview"
      viewBox={`${bounds.x - 35} ${bounds.y - 35} ${bounds.width + 70} ${bounds.height + 70}`}
      onPointerDown={(event) => {
        const matrix = event.currentTarget.getScreenCTM();
        if (!matrix) return;
        const point = new DOMPoint(
          event.clientX,
          event.clientY,
        ).matrixTransform(matrix.inverse());
        void flow.current?.setCenter(point.x, point.y, { zoom });
      }}
    >
      <path d={tablePath} fill="var(--color-workspace-border)" />
      {active && (
        <rect
          x={active.x}
          y={active.y}
          width={tableWidth}
          height={nodeHeight * 2}
          fill="var(--color-workspace-emerald)"
        />
      )}
      <rect
        x={-x / zoom}
        y={-y / zoom}
        width={width / zoom}
        height={height / zoom}
        fill="none"
        stroke="var(--color-workspace-emerald)"
        strokeWidth="1"
        vectorEffect="non-scaling-stroke"
      />
    </svg>
  );
}

const nodeTypes = { table: DiagramTable };
const edgeTypes = { relationship: DiagramRelationship };
const initialViewport = { x: 20, y: 48, zoom: readableZoom };
const arrowDirections: Record<string, Point> = {
  ArrowLeft: { x: -1, y: 0 },
  ArrowRight: { x: 1, y: 0 },
  ArrowUp: { x: 0, y: -1 },
  ArrowDown: { x: 0, y: 1 },
};

function CanvasControls({
  flow,
  fit,
}: {
  flow: React.RefObject<ReactFlowInstance<TableNode, RelationshipEdge> | null>;
  fit: () => void;
}) {
  const percent = useViewportStore((state) =>
    Math.round(state.transform[2] * 100),
  );
  return (
    <div className="erd-zoom nodrag nopan">
      <button
        className={secondaryButton}
        aria-label="Zoom out"
        onClick={() => void flow.current?.zoomOut()}
      >
        <Minus size={14} />
      </button>
      <button
        className={secondaryButton}
        aria-label={`Reset zoom, currently ${percent}%`}
        onClick={() => void flow.current?.zoomTo(readableZoom)}
      >
        {percent}%
      </button>
      <button
        className={secondaryButton}
        aria-label="Zoom in"
        onClick={() => void flow.current?.zoomIn()}
      >
        <Plus size={14} />
      </button>
      <button
        className={secondaryButton}
        aria-label="Fit diagram to view"
        onClick={fit}
      >
        <Maximize size={14} />
      </button>
    </div>
  );
}

export function DiagramCanvas(props: ComponentProps<typeof DiagramSurface>) {
  return (
    <ReactFlowProvider>
      <DiagramSurface {...props} />
    </ReactFlowProvider>
  );
}

const DiagramSurface = memo(function DiagramSurface({
  index,
  content,
  positions,
  expanded,
  viewport,
  jump,
  tableId,
  relationshipId,
  theme,
  toolbar,
  selectTable,
  selectRelationship,
  setPositions,
  autoLayout,
  clearSelection,
  onViewport,
}: {
  index: DiagramIndex;
  content: DiagramContent;
  positions: Record<string, Point>;
  expanded: string[];
  viewport?: DiagramViewport;
  jump?: { id: string };
  tableId: string;
  relationshipId: string;
  theme: WorkspaceTheme;
  toolbar: ReactNode;
  selectTable: (id: string) => void;
  selectRelationship: (id: string) => void;
  setPositions: (positions: Record<string, Point>) => void;
  autoLayout: () => void;
  clearSelection: () => void;
  onViewport: (viewport: DiagramViewport) => void;
}) {
  const flow = useRef<ReactFlowInstance<TableNode, RelationshipEdge> | null>(
    null,
  );
  const initial = useRef(viewport ?? initialViewport);
  const overview = useViewportStore((state) => state.transform[2] < detailZoom);
  const canvas = useRef<HTMLDivElement>(null);

  const lastJump = useRef<typeof jump>(undefined);
  const selection = useMemo(
    () => ({ tableId, relationshipId }),
    [tableId, relationshipId],
  );
  // Definitions are derived from the capture and visible view. Selection and
  // continuous viewport updates are handled by the mounted node/edge renderers.
  const definitions = useMemo(() => {
    const started = performance.now();
    const expandedIds = new Set(expanded);
    const nodes = content.nodes.map((entry) => {
      const id = objectKey(entry.object);
      return {
        id,
        type: "table" as const,
        data: {
          entry,
          keys: columnKeys(entry.table, index.foreignColumns.get(id)),
          columns: canvasColumns(
            entry.table,
            index.incident.get(id),
            id,
            expandedIds.has(id),
          ),
        },
        ariaLabel: qualifiedName(entry.object),
        width: tableWidth,
      };
    });
    const rows = new Map(
      nodes.map(({ id, data }) => [
        id,
        new Map(data.columns.map(({ name }, row) => [name, row])),
      ]),
    );
    const edges = mapRelationshipPaths<RelationshipEdge>(
      content.edges,
      (edge, offset) => {
        const source = objectKey(edge.source);
        const target = objectKey(edge.target);
        const { color, dash } = edgeStyles[edge.origin];
        return {
          id: edgeKey(edge),
          source,
          target,
          type: "relationship",
          data: {
            offset,
            pairs: edge.columns.map((pair) => ({
              from: rows.get(source)?.get(pair.source),
              to: rows.get(target)?.get(pair.target),
            })),
          },
          ariaLabel: `${edge.name}. ${qualifiedName(edge.source)} to ${qualifiedName(edge.target)}. ${relationshipStatus(edge)}. ${edge.columns.map((pair) => `${pair.source} to ${pair.target}`).join(", ")}`,
          style: { stroke: color, strokeDasharray: dash },
        };
      },
    );
    recordDiagramMeasure(definitionsMeasure, started);
    return { nodes, edges };
  }, [content, expanded, index.foreignColumns, index.incident]);
  const nodes = useMemo<TableNode[]>(
    () =>
      definitions.nodes.map((node) => ({
        ...node,
        position: positions[node.id] ?? { x: 0, y: 0 },
      })),
    [definitions.nodes, positions],
  );

  useEffect(() => {
    const point = jump && positions[jump.id];
    if (point && lastJump.current !== jump && flow.current) {
      lastJump.current = jump;
      void flow.current.setCenter(point.x + tableWidth / 2, point.y + 55, {
        zoom: readableZoom,
      });
    }
  }, [jump, positions]);

  const bounds = useMemo(() => graphBounds(nodes), [nodes]);

  function fit() {
    if (!canvas.current || !nodes.length || !flow.current) return;
    const { clientWidth, clientHeight } = canvas.current;
    void flow.current.setViewport(
      getViewportForBounds(bounds, clientWidth, clientHeight, 0.06, 1, 0.18),
    );
  }

  function showOverviewTable(id: string) {
    const point = positions[id];
    if (!point) return;
    selectTable(id);
    void flow.current?.setCenter(point.x + tableWidth / 2, point.y + 55, {
      zoom: readableZoom,
    });
  }

  return (
    <div
      ref={canvas}
      className="erd-canvas"
      aria-label="Schema diagram"
      onKeyDownCapture={(event) => {
        const direction = arrowDirections[event.key];
        const id =
          event.target instanceof HTMLElement
            ? event.target.closest<HTMLElement>(".react-flow__node")?.dataset.id
            : undefined;
        const point = id && positions[id];
        if (!direction || !point || !id) return;
        event.preventDefault();
        event.stopPropagation();
        const step = event.shiftKey ? 40 : 10;
        setPositions({
          [id]: {
            x: point.x + direction.x * step,
            y: point.y + direction.y * step,
          },
        });
        if (tableId !== id) selectTable(id);
      }}
    >
      <Selection.Provider value={selection}>
        <ReactFlow
          nodes={overview ? noNodes : nodes}
          edges={overview ? noEdges : definitions.edges}
          nodeTypes={nodeTypes}
          edgeTypes={edgeTypes}
          onInit={(instance) => {
            flow.current = instance;
          }}
          onMoveEnd={(_, next) => onViewport(next)}
          onNodeClick={(_, node) => selectTable(node.id)}
          onEdgeClick={(_, edge) => selectRelationship(edge.id)}
          onPaneClick={clearSelection}
          onNodesChange={(changes) => {
            const moved: Record<string, Point> = {};
            for (const change of changes) {
              if (change.type === "position" && change.position)
                moved[change.id] = change.position;
              if (change.type === "select" && change.selected)
                selectTable(change.id);
            }
            if (Object.keys(moved).length) setPositions(moved);
          }}
          onEdgesChange={(changes) => {
            for (const change of changes) {
              if (change.type === "select" && change.selected)
                selectRelationship(change.id);
            }
          }}
          defaultViewport={initial.current}
          minZoom={0.06}
          maxZoom={2}
          style={{ colorScheme: theme }}
          nodesConnectable={false}
          deleteKeyCode={null}
          onlyRenderVisibleElements
          proOptions={{ hideAttribution: true }}
        >
          {overview && (
            <>
              <OverviewEdges edges={definitions.edges} positions={positions} />
              <OverviewTables
                nodes={nodes}
                tableId={tableId}
                select={showOverviewTable}
              />
            </>
          )}
          <Background gap={15} size={1} color="var(--color-workspace-border)" />
          <CanvasControls flow={flow} fit={fit} />
          <DiagramMinimap
            nodes={nodes}
            bounds={bounds}
            tableId={tableId}
            flow={flow}
          />
        </ReactFlow>
      </Selection.Provider>
      <div className="erd-canvas-toolbar">
        {toolbar}
        <div className="erd-layout-actions">
          <button className={secondaryButton} onClick={autoLayout}>
            Auto-layout
          </button>
          <button className={secondaryButton} onClick={fit}>
            Fit to view
          </button>
        </div>
      </div>
    </div>
  );
});
