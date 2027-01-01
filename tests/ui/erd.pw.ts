import { expect, test, type Page } from "@playwright/test";
import { largeGraph } from "../erdFixture";
import type { SchemaGraphCapture } from "../../src/features/database/types";

const workspace = {
  id: "workspace-1",
  name: "Fixture workspace",
  isDefault: true,
};
const profile = {
  id: "profile-1",
  name: "PostgreSQL fixture",
  workspaceId: workspace.id,
  environment: "testing",
  config: { engine: "postgresql", database: "fixture", host: "secret.example" },
  sessionStatus: "connected",
};
const customers = {
  engine: "postgresql",
  database: "fixture",
  schema: "public",
  name: "customers",
  kind: "table",
} as const;
const items = { ...customers, name: "items", schema: "sales" };
const graph: SchemaGraphCapture = {
  connectionId: profile.id,
  engine: "postgresql",
  database: "fixture",
  schema: null,
  capturedAt: "2026-12-24T10:30:00Z",
  tables: [
    {
      object: customers,
      columns: [{ name: "id", dataType: "integer", nullable: false }],
      keys: [{ name: "customers_pk", kind: "primary_key", columns: ["id"] }],
    },
    {
      object: items,
      columns: [{ name: "customer_id", dataType: "integer", nullable: false }],
      keys: [],
    },
  ],
  relationships: [
    {
      name: "items_customer_fk",
      source: items,
      target: customers,
      columns: [{ source: "customer_id", target: "id" }],
      origin: "declared",
      enforcement: "configured",
      validated: true,
      cardinality: "exactly_one",
    },
    {
      name: "items_related_fk",
      source: items,
      target: items,
      columns: [{ source: "customer_id", target: "customer_id" }],
      origin: "inferred",
      enforcement: "unknown",
      validated: null,
      cardinality: "unknown",
    },
  ],
};

async function openApp(
  page: Page,
  theme: string,
  options: {
    delayed?: boolean;
    capture?: SchemaGraphCapture;
    fail?: boolean;
    failRefresh?: boolean;
    engine?: "mysql" | "mariadb";
  } = {},
) {
  await page.addInitScript(
    ({ workspace, profile, graph, theme, options }) => {
      let captures = 0;
      const calls: { command: string; args: Record<string, unknown> }[] = [];
      Object.assign(window, { erdCalls: calls });
      localStorage.setItem("rowbeacon.workspace.theme", theme);
      const engineLabel = options.engine === "mariadb" ? "MariaDB" : "MySQL";
      const activeProfile = options.engine
        ? {
            ...profile,
            name: engineLabel + " fixture",
            config: {
              ...profile.config,
              engine: options.engine,
              readOnly: true,
            },
          }
        : profile;
      const snapshot = {
        workspace,
        workspaces: [workspace],
        connections: [activeProfile],
        recentConnections: [],
        queryHistory: [],
        engines: [
          {
            id: activeProfile.config.engine,
            available: true,
            label: options.engine ? engineLabel : "PostgreSQL",
            capabilities: {
              supportsSchemaGraph: true,
              supportsTransactions: true,
              supportsQueryCancellation: !options.engine,
              supportsSchemas: !options.engine,
              supportsInvestigations: !options.engine,
              supportsSqlExecution: true,
              supportsSsl: true,
            },
          },
        ],
        activeSessions: [
          {
            sessionId: "session-1",
            connectionId: profile.id,
            databaseName: "fixture",
          },
        ],
      };
      Object.assign(window, {
        __TAURI_EVENT_PLUGIN_INTERNALS__: {
          unregisterListener: () => undefined,
        },
        __TAURI_INTERNALS__: {
          metadata: {
            currentWindow: { label: "main" },
            currentWebview: { label: "main", windowLabel: "main" },
          },
          transformCallback: () => 1,
          unregisterCallback: () => undefined,
          invoke: async (
            command: string,
            args: Record<string, unknown> = {},
          ) => {
            calls.push({ command, args });
            switch (command) {
              case "initialize_application":
              case "load_workspace":
                return snapshot;
              case "collaboration_status":
                return {
                  origin: null,
                  session: null,
                  guest: true,
                  unavailable: false,
                };
              case "test_connection":
                throw {
                  message:
                    "The database server rejected the database credentials.",
                  code: "AUTHENTICATION_FAILED",
                };
              case "list_databases":
                return ["fixture"];
              case "list_schemas":
                return options.engine ? ["fixture"] : ["public", "sales"];
              case "list_database_objects":
                return graph.tables
                  .map(({ object }) => object)
                  .filter(({ schema }) => schema === args.schema);
              case "get_schema_graph": {
                captures++;
                const stale = options.delayed && captures === 1;
                if (stale) {
                  await new Promise((resolve) => setTimeout(resolve, 1500));
                  calls.push({ command: "capture_completed", args: {} });
                }
                if (options.fail || (options.failRefresh && captures > 1))
                  throw {
                    message: "Schema fixture unavailable.",
                    code: "CONNECTION_LOST",
                  };
                return {
                  ...graph,
                  schema: args.schema ?? null,
                  tables: args.schema
                    ? graph.tables.filter(
                        ({ object }) => object.schema === args.schema,
                      )
                    : stale
                      ? []
                      : graph.tables,
                  relationships: stale ? [] : graph.relationships,
                };
              }
              case "stop_query":
                return true;
              case "describe_table":
                return {
                  object: graph.tables[0].object,
                  columns: [],
                  constraints: [],
                  indexes: [],
                  relationships: [],
                  statistics: {
                    estimatedRows: null,
                    totalBytes: null,
                    lastAnalyze: null,
                  },
                };
              case "investigation_list":
                return [
                  {
                    id: "case-1",
                    title: "Fixture case",
                    status: "open",
                    connectionId: profile.id,
                  },
                ];
              case "evidence_capture_schema_diagram":
                return { id: "evidence-1" };
              case "export_schema_diagram":
                return true;
              case "plugin:event|listen":
                return 1;
              default:
                return [];
            }
          },
        },
      });
    },
    { workspace, profile, graph: options.capture ?? graph, theme, options },
  );
  await page.goto("/#/data-explorer");
  await page.getByRole("combobox", { name: "Connection", exact: true }).click();
  await page
    .getByRole("option", {
      name:
        options.engine === "mariadb"
          ? "MariaDB fixture"
          : options.engine === "mysql"
            ? "MySQL fixture"
            : profile.name,
    })
    .click();
  await page.getByRole("link", { name: "View schema ERD" }).click();
}

async function jumpTo(page: Page, label: string) {
  const finder = page.getByRole("combobox", { name: "Find a table" });
  await finder.fill(label);
  await page.getByRole("option", { name: label, exact: true }).click();
}

async function schemaView(page: Page, schema: string) {
  await page.getByRole("combobox", { name: "View schema" }).click();
  await page.getByRole("option", { name: schema, exact: true }).click();
}

for (const theme of ["light", "dark"]) {
  test(`generates, inspects, and reopens an ERD in ${theme} mode`, async ({
    page,
  }) => {
    await openApp(page, theme);
    await page.getByRole("button", { name: "Generate ERD" }).click();
    await expect(page.getByLabel("Captured counts")).toHaveText(
      "2 tables · 2 relationships",
    );
    await expect(page.locator("[data-workspace-theme]")).toHaveAttribute(
      "data-workspace-theme",
      theme,
    );
    await jumpTo(page, "sales.items");
    const inspector = page.getByRole("complementary", {
      name: "Diagram inspector",
    });
    const node = page.locator('.react-flow__node[aria-label="sales.items"]');
    await expect(node.locator(".erd-column")).toHaveText(/customer_id/);
    await expect(node.locator(".erd-table")).toHaveAttribute(
      "data-active",
      "true",
    );
    await node.focus();
    await page.keyboard.press("Enter");
    const beforeMove = await node.getAttribute("style");
    await page.keyboard.press("ArrowRight");
    await expect.poll(() => node.getAttribute("style")).not.toBe(beforeMove);
    await inspector.getByRole("tab", { name: "Columns" }).focus();
    await page.keyboard.press("ArrowRight");
    await expect(
      inspector.getByRole("tab", { name: "Relationships" }),
    ).toHaveAttribute("aria-selected", "true");
    await expect(
      inspector.getByText("customer_id → id", { exact: true }),
    ).toBeVisible();
    await inspector
      .getByRole("button", { name: "public.customers", exact: true })
      .click();
    await expect(
      inspector.getByRole("heading", { name: "customers" }),
    ).toBeVisible();
    await page
      .getByRole("button", { name: "Fit to view", exact: true })
      .click();
    await page.getByRole("button", { name: "Auto-layout" }).click();
    await schemaView(page, "sales");
    await expect(
      page.getByText("1 of 2 tables · 1 relationships"),
    ).toBeVisible();
    await jumpTo(page, "sales.items");
    const viewport = page.locator(".react-flow__viewport");
    const savedViewport = await viewport.evaluate(
      (element) => (element as HTMLElement).style.transform,
    );
    await page
      .getByRole("button", { name: "Save snapshot", exact: true })
      .click();
    const modal = page.getByRole("dialog", { name: "Save snapshot" });
    await modal.getByLabel("Diagram name").fill("Order relationships");
    await modal.getByRole("button", { name: "Save snapshot" }).click();
    await page.getByRole("combobox", { name: "Capture schema" }).click();
    await page.getByRole("option", { name: "public", exact: true }).click();
    await page.getByRole("button", { name: "Generate ERD" }).click();
    await expect(
      page.getByText(
        /Live metadata capture · PostgreSQL fixture · fixture · public/,
      ),
    ).toBeVisible();
    await page.getByRole("button", { name: "Snapshots", exact: true }).click();
    await page
      .getByRole("button", { name: "Open snapshot Order relationships" })
      .click();
    await expect(
      page.getByText(/Saved snapshot · PostgreSQL fixture/),
    ).toBeVisible();
    await expect(
      page.getByRole("combobox", { name: "View schema" }),
    ).toHaveText("sales");
    await expect
      .poll(() =>
        viewport.evaluate(
          (element) => (element as HTMLElement).style.transform,
        ),
      )
      .toEqual(savedViewport);
    await page
      .getByRole("button", { name: "Refresh snapshot from database" })
      .click();
    await expect(
      page.getByText(/Live metadata capture · PostgreSQL fixture/),
    ).toBeVisible();
    await jumpTo(page, "sales.items");
    await page.getByRole("link", { name: "Open table details" }).click();
    await expect(
      page.getByRole("button", { name: "structure", exact: true }),
    ).toBeVisible();
    expect(
      await page.evaluate(() =>
        (
          window as unknown as { erdCalls: { command: string }[] }
        ).erdCalls.filter(({ command }) => command === "preview_table"),
      ),
    ).toHaveLength(0);
  });
}

test("exports all five formats and captures evidence only on request", async ({
  page,
}) => {
  await openApp(page, "light");
  await page.getByRole("button", { name: "Generate ERD" }).click();
  await expect(page.getByText("2 tables · 2 relationships")).toBeVisible();
  for (const format of ["svg", "png", "pdf", "json", "mermaid"]) {
    await page.getByRole("button", { name: "Export", exact: true }).click();
    await page.getByRole("combobox", { name: "Format", exact: true }).click();
    await page
      .getByRole("option", { name: format.toUpperCase(), exact: true })
      .click();
    await page.getByRole("button", { name: "Export diagram" }).click();
    await expect(
      page.getByText("Diagram exported.", { exact: true }),
    ).toBeVisible();
  }
  const exported = await page.evaluate(() =>
    (
      window as unknown as {
        erdCalls: { command: string; args: { encoded: string } }[];
      }
    ).erdCalls
      .filter(({ command }) => command === "export_schema_diagram")
      .map(({ args }) => args.encoded),
  );
  const [svg, png, pdf, json, mermaid] = exported.map((encoded) =>
    Buffer.from(encoded, "base64"),
  );
  expect(svg.toString()).toContain("<metadata>");
  expect(png.subarray(0, 8).toString("hex")).toBe("89504e470d0a1a0a");
  expect(pdf.toString().startsWith("%PDF-")).toBe(true);
  expect(JSON.parse(json.toString()).provenance.connectionId).toBe(profile.id);
  expect(mermaid.toString()).toContain("flowchart LR");
  expect(
    exported
      .map((encoded) => Buffer.from(encoded, "base64").toString())
      .join(""),
  ).not.toContain(profile.config.host);
  await page.getByRole("button", { name: "Choose investigation" }).click();
  await page
    .getByRole("combobox", { name: "Investigation", exact: true })
    .click();
  await page.getByRole("option", { name: "Fixture case" }).click();
  await page.getByRole("button", { name: "Capture as evidence" }).click();
  await expect(
    page.getByRole("link", { name: "Open captured evidence" }),
  ).toBeVisible();
});

test("discarded capture cannot replace the workspace", async ({ page }) => {
  await openApp(page, "light", { delayed: true });
  await page.getByRole("button", { name: "Generate ERD" }).click();
  await page.getByRole("button", { name: "Cancel capture" }).click();
  await expect(
    page.getByText("Schema capture cancelled.", { exact: true }),
  ).toBeVisible();
  await expect
    .poll(() =>
      page.evaluate(() =>
        (
          window as unknown as { erdCalls: { command: string }[] }
        ).erdCalls.some(({ command }) => command === "stop_query"),
      ),
    )
    .toBe(true);
  await page.getByRole("button", { name: "Generate ERD" }).click();
  await expect(page.getByLabel("Captured counts")).toHaveText(
    "2 tables · 2 relationships",
  );
  await expect
    .poll(() =>
      page.evaluate(() =>
        (
          window as unknown as { erdCalls: { command: string }[] }
        ).erdCalls.some(({ command }) => command === "capture_completed"),
      ),
    )
    .toBe(true);
  await expect(page.getByLabel("Captured counts")).toHaveText(
    "2 tables · 2 relationships",
  );
});

test("filters and focuses the 67-table capture, and preserves it on refresh failure", async ({
  page,
}, testInfo) => {
  await openApp(page, "light", {
    capture: largeGraph(graph, 67, 88),
    failRefresh: true,
  });
  await page.getByRole("button", { name: "Generate ERD" }).click();
  await expect(page.getByLabel("Captured counts")).toHaveText(
    "67 tables · 88 relationships",
  );
  const search = page.getByRole("combobox", { name: "Find a table" });
  await search.fill("shared");
  await expect(
    page.getByRole("option", { name: "public.shared" }),
  ).toBeVisible();
  await expect(
    page.getByRole("option", { name: "sales.shared" }),
  ).toBeVisible();
  await schemaView(page, "public");
  await expect(page.getByText(/34 of 67 tables/)).toBeVisible();
  await search.fill("sales.shared");
  await search.press("ArrowDown");
  await search.press("Enter");
  await expect(page.getByRole("combobox", { name: "View schema" })).toHaveText(
    "All schemas",
  );
  await testInfo.attach("erd-67-tables", {
    body: await page.screenshot(),
    contentType: "image/png",
  });
  await page.getByRole("button", { name: "Focus on this table" }).click();
  await expect(
    page.getByRole("status").filter({ hasText: /of 67 tables/ }),
  ).toBeVisible();
  await expect(
    page.getByRole("combobox", { name: "View schema" }),
  ).toBeDisabled();
  await page.getByRole("button", { name: "Show full diagram" }).first().click();
  await expect(page.getByText(/of 67 tables/)).toHaveCount(0);
  await page.getByRole("button", { name: "Refresh diagram" }).click();
  await expect(page.getByRole("alert")).toContainText(
    "Schema fixture unavailable.",
  );
  await expect(page.getByLabel("Captured counts")).toHaveText(
    "67 tables · 88 relationships",
  );
  await expect(
    page.getByRole("button", { name: "Retry capture" }),
  ).toBeEnabled();
});

test("shows compact key columns and can expand them in a narrow workspace", async ({
  page,
}) => {
  await page.setViewportSize({ width: 800, height: 800 });
  const capture = {
    ...graph,
    tables: [
      graph.tables[0],
      {
        ...graph.tables[1],
        columns: [
          ...Array.from({ length: 8 }, (_, index) => ({
            name: `field_${index}`,
            dataType: "text",
            nullable: true,
          })),
          ...graph.tables[1].columns,
        ],
      },
    ],
  };
  await openApp(page, "light", { capture });
  await page.getByRole("button", { name: "Generate ERD" }).click();
  await jumpTo(page, "sales.items");
  const node = page.locator('.react-flow__node[aria-label="sales.items"]');
  await expect(node.locator(".erd-column")).toHaveCount(6);
  await expect(node.getByText("customer_id", { exact: true })).toBeVisible();
  await page.getByRole("button", { name: "Expand canvas columns" }).click();
  await expect(node.locator(".erd-column")).toHaveCount(9);
  await page.getByRole("button", { name: "Collapse canvas columns" }).click();
  await expect(node.locator(".erd-column")).toHaveCount(6);
  await page.getByRole("button", { name: "Collapse inspector" }).click();
  await expect(
    page.getByRole("complementary", { name: "Diagram inspector" }),
  ).toHaveCount(0);
  await page.getByRole("button", { name: "Show inspector" }).click();
  await expect(
    page.getByRole("complementary", { name: "Diagram inspector" }),
  ).toBeVisible();
});

async function diagramTimings(page: Page) {
  return page.evaluate(() =>
    Object.fromEntries(
      ["layout", "definitions"].map((name) => {
        const entry = performance.getEntriesByName(`rowbeacon.erd.${name}`)[0];
        return [name, { start: entry?.startTime, duration: entry?.duration }];
      }),
    ),
  );
}

test("profiles the 500-table, 1,500-edge capture", async ({
  page,
}, testInfo) => {
  await openApp(page, "dark", { capture: largeGraph(graph, 500, 1500) });
  const initialStarted = Date.now();
  await page.getByRole("button", { name: "Generate ERD" }).click();
  await expect(page.getByLabel("Captured counts")).toHaveText(
    "500 tables · 1500 relationships",
  );
  const nodes = page.locator(".react-flow__node");
  await expect(nodes.first()).toBeVisible();
  const initialMs = Date.now() - initialStarted;
  const initialTimings = await diagramTimings(page);
  expect(initialTimings.layout.duration).toBeGreaterThan(0);
  expect(initialTimings.definitions.duration).toBeGreaterThan(0);
  expect(await nodes.count()).toBeLessThan(500);
  await expect(
    page.getByRole("button", { name: "Reset zoom, currently 95%" }),
  ).toBeVisible();
  const search = page.getByRole("combobox", { name: "Find a table" });
  await search.fill("missing_table");
  await expect(page.getByText("No matching tables")).toBeVisible();
  const searchStarted = Date.now();
  await search.fill("sales.table_499");
  await search.press("Enter");
  const node = page.locator('.react-flow__node[aria-label="sales.table_499"]');
  await expect(node.locator(".erd-table")).toHaveAttribute(
    "data-active",
    "true",
  );
  const searchMs = Date.now() - searchStarted;
  const nodeStyle = await node.getAttribute("style");
  await page.getByRole("tab", { name: "Relationships" }).click();
  await expect(node).toHaveAttribute("style", nodeStyle!);
  await page.getByRole("button", { name: "Fit to view", exact: true }).click();
  await expect(
    page.getByRole("button", { name: /Reset zoom, currently [1-6][0-9]?%/ }),
  ).toBeVisible();
  await expect(page.locator(".erd-column")).toHaveCount(0);
  const canvas = await page.locator(".erd-canvas").boundingBox();
  expect(canvas).not.toBeNull();
  const { x, y, width, height } = canvas!;
  await page.mouse.move(x + width / 2, y + height / 2);
  const frames = page.evaluate(
    () =>
      new Promise<number[]>((resolve) => {
        const times: number[] = [];
        const start = performance.now();
        function sample(time: number) {
          times.push(time);
          if (performance.now() - start < 950) requestAnimationFrame(sample);
          else resolve(times.slice(1).map((value, i) => value - times[i]));
        }
        requestAnimationFrame(sample);
      }),
  );
  await page.mouse.wheel(0, -340);
  await page.mouse.move(x + width - 45, y + height - 100);
  await page.mouse.down();
  await page.mouse.move(x + width - 160, y + height - 170, { steps: 12 });
  await page.mouse.up();
  const intervals = (await frames).sort((a, b) => a - b);
  expect(await diagramTimings(page)).toEqual(initialTimings);
  const metrics = {
    initialMs,
    layoutMs: initialTimings.layout.duration,
    definitionsMs: initialTimings.definitions.duration,
    searchMs,
    frames: intervals.length,
    medianFrameMs: intervals[Math.floor(intervals.length / 2)],
    p95FrameMs: intervals[Math.floor(intervals.length * 0.95)],
    maxFrameMs: intervals.at(-1),
  };
  console.log("ERD stress fixture", JSON.stringify(metrics));
  await testInfo.attach("erd-stress-timings", {
    body: JSON.stringify(metrics, null, 2),
    contentType: "application/json",
  });
});

for (const [engine, label] of [
  ["mysql", "MySQL"],
  ["mariadb", "MariaDB"],
] as const) {
  test(`uses a single catalog in the ${label} workspace and diagram`, async ({
    page,
  }) => {
    const captureGraph: SchemaGraphCapture = {
      ...graph,
      engine,
      relationships: [],
      tables: graph.tables.map((table) => ({
        ...table,
        object: { ...table.object, engine, schema: "fixture" },
      })),
    };
    await openApp(page, "light", { engine, capture: captureGraph });
    await expect(
      page.getByRole("combobox", { name: "Capture schema" }),
    ).toHaveCount(0);
    await page.getByRole("button", { name: "Generate ERD" }).click();
    await expect(page.getByText("2 tables", { exact: false })).toBeVisible();
    const capture = await page.evaluate(() =>
      Reflect.get(window, "erdCalls").find(
        ({ command }: { command: string }) => command === "get_schema_graph",
      ),
    );
    expect(capture.args.database).toBe("fixture");
    expect(capture.args.schema ?? null).toBeNull();
    await expect(
      page.getByRole("button", { name: "Choose investigation" }),
    ).toHaveCount(0);
    await expect(
      page.getByRole("button", { name: "Save snapshot" }),
    ).toBeEnabled();
  });

  test(`validates the ${label} connection form and shows its authentication error`, async ({
    page,
  }) => {
    await openApp(page, "light", { engine });
    await page
      .getByRole("button", { name: "New Connection", exact: true })
      .click();
    const wizard = page.getByRole("dialog");
    await wizard.getByRole("radio", { name: label, exact: true }).check();
    await wizard.getByRole("button", { name: "Continue" }).click();
    await expect(wizard.getByLabel("Port")).toHaveValue("3306");
    await expect(
      wizard.getByRole("combobox", { name: "TLS / SSL" }),
    ).toContainText("Verify certificate and hostname (recommended)");
    await wizard.getByRole("button", { name: "Continue" }).click();
    await expect(
      wizard.getByRole("textbox", { name: "Host", exact: true }),
    ).toBeFocused();
    await expect(
      wizard.getByRole("button", { name: "Test Connection" }),
    ).toHaveCount(0);
    await wizard
      .getByRole("textbox", { name: "Host", exact: true })
      .fill("localhost");
    await wizard.getByLabel("Database", { exact: true }).fill("fixture");
    await wizard.getByLabel("Username").fill("fixture_user");
    await wizard.getByRole("button", { name: "Continue" }).click();
    await wizard.getByRole("button", { name: "Test Connection" }).click();
    await expect(
      wizard.getByText(
        "The database server rejected the database credentials.",
      ),
    ).toBeVisible();
  });
}
