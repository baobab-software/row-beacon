import { invoke } from "@tauri-apps/api/core";
import {
  diagramContent,
  diagramView,
  indexDiagram,
  edgeStyles,
  layoutDiagram,
  mapRelationshipPaths,
  objectKey,
  originLabels,
  qualifiedName,
  relationshipPath,
  relationshipStatus,
  tableWidth,
  type SavedDiagram,
} from "./model";

export type DiagramFormat = "svg" | "png" | "pdf" | "json" | "mermaid";

const xml = (value: string) =>
  value
    // XML 1.0 excludes these control characters from text nodes.
    // eslint-disable-next-line no-control-regex
    .replace(/[\u0000-\u0008\u000B\u000C\u000E-\u001F]/g, "")
    .replace(
      /[&<>"']/g,
      (char) =>
        ({
          "&": "&amp;",
          "<": "&lt;",
          ">": "&gt;",
          '"': "&quot;",
          "'": "&apos;",
        })[char]!,
    );
const mermaidText = (text: string) =>
  text.replace(/[^\p{L}\p{N} ._]/gu, (char) => `#${char.codePointAt(0)};`);

export function diagramExportData(diagram: SavedDiagram) {
  const { nodes, edges } = diagramView(
    indexDiagram(diagramContent(diagram.graph, diagram.scope)),
    diagram.filter,
    diagram.focus,
  );
  return {
    formatVersion: 1,
    provenance: {
      engine: diagram.graph.engine,
      connectionId: diagram.graph.connectionId,
      database: diagram.graph.database,
      capturedAt: diagram.graph.capturedAt,
      schema: diagram.graph.schema,
      scope: diagram.scope,
      filter: diagram.focus ? "" : diagram.filter,
      focusedTable: diagram.focus,
    },
    tables: nodes.map(({ object, table }) => ({
      object,
      outsideScope: !table,
      columns: table?.columns ?? [],
      keys: table?.keys ?? [],
    })),
    relationships: edges,
  };
}

function provenanceLabel(data: ReturnType<typeof diagramExportData>) {
  const p = data.provenance;
  return `${p.engine} / ${p.database} / ${p.schema || "all schemas"} / ${p.scope.mode}   Profile ${p.connectionId}   ${p.capturedAt}`;
}

export function mermaidDiagram(diagram: SavedDiagram) {
  const data = diagramExportData(diagram);
  const ids = new Map(
    data.tables.map(({ object }, index) => [objectKey(object), `t${index}`]),
  );
  return [
    "flowchart LR",
    `  %% ${JSON.stringify(data.provenance)}`,
    ...data.tables.map(
      ({ object, outsideScope }) =>
        `  ${ids.get(objectKey(object))}["${mermaidText(qualifiedName(object))}${outsideScope ? " (external)" : ""}"]`,
    ),
    ...data.relationships.map((edge) => {
      const pairs = edge.columns
        .map(({ source, target }) => `${source} → ${target}`)
        .join(", ");
      return `  ${ids.get(objectKey(edge.source))} ${edge.origin === "declared" ? "-->" : "-.->"}|"${mermaidText(`${edge.name} (${relationshipStatus(edge)}) ${pairs}`)}"| ${ids.get(objectKey(edge.target))}`;
    }),
  ].join("\n");
}

export function svgDiagram(diagram: SavedDiagram) {
  const data = diagramExportData(diagram);
  if (!data.tables.length)
    throw new Error("Show at least one table before exporting.");
  const automatic = layoutDiagram(data.tables);
  const boxes = new Map(
    data.tables.map((table) => {
      const id = objectKey(table.object);
      const position = diagram.positions[id] ?? automatic[id];
      return [
        id,
        {
          ...position,
          height: Math.max(
            62,
            46 +
              (table.columns.length
                ? Math.min(6, table.columns.length) * 18 + 14
                : 0),
          ),
        },
      ];
    }),
  );
  const coordinates = [...boxes.values()];
  const left = Math.min(...coordinates.map(({ x }) => x)) - 60;
  const edges = mapRelationshipPaths(data.relationships, (edge, offset) => ({
    edge,
    offset,
  }));
  const maxOffset = Math.max(0, ...edges.map(({ offset }) => offset));
  const top =
    Math.min(...coordinates.map(({ y }) => y)) - Math.max(125, 80 + maxOffset);
  const width = Math.max(
    1040,
    Math.max(...coordinates.map(({ x }) => x)) + tableWidth + 65 - left,
  );
  const height =
    Math.max(...coordinates.map(({ y, height }) => y + height)) +
    Math.max(65, maxOffset) -
    top;
  const paths = edges.map(({ edge, offset }) => {
    const source = boxes.get(objectKey(edge.source))!;
    const target = boxes.get(objectKey(edge.target))!;
    const path = relationshipPath(
      { x: source.x + tableWidth, y: source.y + 31 },
      { x: target.x, y: target.y + 31 },
      source === target,
      offset,
    );
    const { color, dash } = edgeStyles[edge.origin];
    return `<path d="${path}" stroke="${color}" stroke-width="2" stroke-dasharray="${dash ?? ""}" fill="none" marker-end="url(#arrow-${edge.origin})"><title>${xml(`${edge.name} · ${relationshipStatus(edge)}`)}</title></path>`;
  });
  const tables = data.tables.map((table) => {
    const { x, y, height: boxHeight } = boxes.get(objectKey(table.object))!;
    return `<g transform="translate(${x} ${y})">
      <rect width="${tableWidth}" height="${boxHeight}" rx="8" fill="#fff" stroke="#adb9cd"/>
      <svg width="${tableWidth - 10}" height="${boxHeight}">
        <text x="12" y="20" fill="#455674" font-size="11">${xml(table.object.schema)}</text>
        <text x="12" y="40" font-weight="bold">${xml(table.object.name)}</text>
        ${table.columns
          .slice(0, 6)
          .map(
            (column, index) =>
              `<text x="12" y="${60 + index * 18}" font-size="11">${xml(`${column.name}  ${column.dataType}${column.nullable ? "" : "  NOT NULL"}`)}</text>`,
          )
          .join("")}
        ${table.outsideScope ? '<text x="12" y="55" font-size="10">Outside capture scope</text>' : ""}
      </svg>
    </g>`;
  });
  const legend = Object.entries(edgeStyles).map(
    ([origin, { color, dash }], index) => {
      const x = left + 26 + index * 148;
      return `<path d="M ${x} ${top + 77} h 24" stroke="${color}" stroke-width="2" stroke-dasharray="${dash ?? ""}"/><text x="${x + 32}" y="${top + 81}" font-size="12">${originLabels[origin as keyof typeof originLabels]}</text>`;
    },
  );
  const markers = Object.entries(edgeStyles).map(
    ([origin, { color }]) =>
      `<marker id="arrow-${origin}" orient="auto" markerWidth="7" markerHeight="7" refX="6" refY="3.5"><path d="M0 0 L7 3.5 L0 7Z" fill="${color}"/></marker>`,
  );
  return {
    width,
    height,
    svg: `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="${left} ${top} ${width} ${height}" font-family="sans-serif" fill="#202b41" font-size="14">
    <title>RowBeacon entity relationship diagram</title>
    <metadata>${xml(JSON.stringify(data.provenance))}</metadata>
    <defs>${markers.join("")}</defs>
    <rect x="${left}" y="${top}" width="${width}" height="${height}" fill="#f2f5fa"/>
    <text x="${left + 26}" y="${top + 33}" font-weight="bold" font-size="20">Entity relationship diagram</text>
    <text x="${left + 26}" y="${top + 55}" font-size="12">${xml(provenanceLabel(data))}</text>
    ${legend.join("")}${paths.join("")}${tables.join("")}</svg>`,
  };
}

function base64(bytes: Uint8Array) {
  const chunks = [];
  for (let offset = 0; offset < bytes.length; offset += 16_384) {
    chunks.push(
      String.fromCharCode(...bytes.subarray(offset, offset + 16_384)),
    );
  }
  return btoa(chunks.join(""));
}

async function rasterize(svg: string, width: number, height: number) {
  const image = new Image();
  image.src = `data:image/svg+xml;base64,${base64(new TextEncoder().encode(svg))}`;
  await image.decode();
  const canvas = document.createElement("canvas");
  const scale = Math.min(2, 5000 / Math.max(width, height));
  canvas.width = Math.ceil(width * scale);
  canvas.height = Math.ceil(height * scale);
  const context = canvas.getContext("2d");
  if (!context) throw new Error("Image export is unavailable.");
  context.drawImage(image, 0, 0, canvas.width, canvas.height);
  const blob = await new Promise<Blob>((resolve, reject) => {
    canvas.toBlob(
      (result) =>
        result ? resolve(result) : reject(new Error("Could not create a PNG.")),
      "image/png",
    );
  });
  return new Uint8Array(await blob.arrayBuffer());
}

export async function exportDiagram(
  format: DiagramFormat,
  diagram: SavedDiagram,
) {
  let bytes: Uint8Array;
  const encoder = new TextEncoder();
  if (format === "json") {
    bytes = encoder.encode(JSON.stringify(diagramExportData(diagram), null, 2));
  } else if (format === "mermaid") {
    bytes = encoder.encode(mermaidDiagram(diagram));
  } else {
    const { svg, width, height } = svgDiagram(diagram);
    bytes =
      format === "svg"
        ? encoder.encode(svg)
        : await rasterize(svg, width, height);
    if (format === "pdf") {
      const { PDFDocument } = await import("pdf-lib");
      const pdf = await PDFDocument.create();
      pdf.setTitle("RowBeacon entity relationship diagram");
      pdf.setSubject(provenanceLabel(diagramExportData(diagram)));
      const image = await pdf.embedPng(bytes);
      const size = image.scaleToFit(1700, 1700);
      const page = pdf.addPage([size.width, size.height]);
      page.drawImage(image, { x: 0, y: 0, ...size });
      bytes = await pdf.save();
    }
  }
  return invoke<boolean>("export_schema_diagram", {
    format,
    encoded: base64(bytes),
  });
}
