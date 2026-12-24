import { useEffect, useState } from "react";
import { secondaryButton } from "../../components/ui/WorkspaceButtons";
import {
  Feedback,
  Field,
  fieldControl,
  primaryButton,
  WorkspaceDialog,
  WorkspaceSelect,
} from "../../components/ui/WorkspaceControls";
import { useDatabaseWorkspace } from "../database/context";
import { databaseService, operationMessage } from "../database/service";
import {
  ruleTypes,
  verification,
  type Check,
  type Rule,
  type RuleConfig,
} from "./service";

const templates = [
  {
    name: "Payment integrity",
    description: "Check that populated payment references are unique.",
    kind: "duplicate",
  },
  {
    name: "Customer completeness",
    description: "Find missing required customer values.",
    kind: "missing",
  },
  {
    name: "Order integrity",
    description:
      "Check whether each populated order link resolves to its parent.",
    kind: "orphan",
  },
  {
    name: "Registration integrity",
    description: "Check that the configured onboarding field is populated.",
    kind: "missing",
  },
] as const;

export function RuleForm({
  rule,
  close,
  saved,
}: {
  rule?: Rule;
  close: () => void;
  saved: () => void;
}) {
  const { profiles, sessions, refresh, engineCapabilities } =
    useDatabaseWorkspace();
  const connections = profiles.filter(
    (profile) =>
      profile.config.readOnly &&
      engineCapabilities(profile.config.engine)?.supportsVerification,
  );
  const config = rule?.config;
  const original = config?.check;
  const [kind, setKind] = useState<Check["kind"]>(original?.kind ?? "missing");
  const [title, setTitle] = useState(config?.name ?? "");
  const [description, setDescription] = useState(config?.description ?? "");
  const [connection, setConnection] = useState(config?.connectionId ?? "");
  const [database, setDatabase] = useState(config?.database ?? "");
  const [schema, setSchema] = useState(config?.schema ?? "public");
  const [table, setTable] = useState(config?.table ?? "");
  const [schemas, setSchemas] = useState<string[]>([]);
  const [tables, setTables] = useState<string[]>([]);
  const [columns, setColumns] = useState<string[]>([]);
  const [selectedColumns, setSelectedColumns] = useState({
    column: config?.column ?? "",
    keyColumn: config?.keyColumn ?? "",
  });
  const connected = sessions.some(
    ({ connectionId }) => connectionId === connection,
  );
  useEffect(() => {
    let live = true;
    if (connection && connected && database) {
      void databaseService.schemas(connection, database).then(
        (values) => {
          if (live) setSchemas(values);
        },
        () => {
          if (live) setSchemas([]);
        },
      );
    }
    return () => {
      live = false;
    };
  }, [connection, connected, database]);
  useEffect(() => {
    let live = true;
    if (connection && connected && database && schema) {
      void databaseService.objects(connection, database, schema).then(
        (values) => {
          if (live)
            setTables(
              values
                .filter(({ kind }) => kind === "table")
                .map(({ name }) => name),
            );
        },
        () => {
          if (live) setTables([]);
        },
      );
    }
    return () => {
      live = false;
    };
  }, [connection, connected, database, schema]);
  useEffect(() => {
    let live = true;
    if (
      connection &&
      connected &&
      database &&
      schema &&
      tables.includes(table)
    ) {
      void databaseService
        .structure(connection, database, { schema, name: table, kind: "table" })
        .then(
          (value) => {
            if (live) setColumns(value.columns.map(({ name }) => name));
          },
          () => {
            if (live) setColumns([]);
          },
        );
    }
    return () => {
      live = false;
    };
  }, [connection, connected, database, schema, table, tables]);
  const [sql, setSql] = useState("");
  const [error, setError] = useState<string>();
  const [busy, setBusy] = useState(false);

  return (
    <WorkspaceDialog
      title={rule ? "Edit verification rule" : "New verification rule"}
      close={close}
      busy={busy}
    >
      <form
        className="grid gap-3 p-4"
        onChange={() => setSql("")}
        onSubmit={(event) => {
          event.preventDefault();
          const fields = new FormData(event.currentTarget);
          const value = (name: string) => String(fields.get(name) ?? "").trim();
          let check: Check;
          switch (kind) {
            case "row_count":
              check = {
                kind,
                minimum: Number(value("minimum")),
                maximum: Number(value("maximum")),
              };
              break;
            case "range":
              check = {
                kind,
                minimum: value("minimum"),
                maximum: value("maximum"),
              };
              break;
            case "allowed":
              check = {
                kind,
                values: value("allowed")
                  .split("\n")
                  .map((part) => part.trim())
                  .filter(Boolean),
              };
              break;
            case "ordered":
              check = { kind, otherColumn: value("otherColumn") };
              break;
            case "balance":
              check = {
                kind,
                sourceTotal: value("sourceTotal"),
                sourceJoin: value("sourceJoin"),
                relatedSchema: value("relatedSchema"),
                relatedTable: value("relatedTable"),
                relatedJoin: value("relatedJoin"),
                relatedAmount: value("relatedAmount"),
                relatedStatus: value("relatedStatus"),
                includedStatus: value("includedStatus"),
                tolerance: value("tolerance"),
              };
              break;
            case "orphan":
              check = {
                kind,
                relatedSchema: value("relatedSchema"),
                relatedTable: value("relatedTable"),
                relatedColumn: value("relatedColumn"),
              };
              break;
            default:
              check = { kind };
          }
          const input: RuleConfig = {
            name: title,
            description,
            severity: value("severity"),
            connectionId: connection,
            database,
            schema,
            table,
            column: value("column"),
            keyColumn: value("keyColumn"),
            check,
            permittedViolations:
              kind === "row_count" ? 0 : Number(value("permittedViolations")),
            tags: value("tags")
              .split(",")
              .map((tag) => tag.trim())
              .filter(Boolean),
          };
          const preview =
            (event.nativeEvent as SubmitEvent).submitter?.getAttribute(
              "value",
            ) === "preview";
          setBusy(true);
          setError(undefined);
          void (
            preview
              ? verification.preview(input).then(setSql)
              : verification
                  .save(
                    input,
                    rule?.enabled ?? true,
                    rule?.archived ?? false,
                    rule?.id,
                  )
                  .then(saved)
          )
            .catch((failure) =>
              setError(
                operationMessage(
                  failure,
                  "Could not validate or save the rule.",
                ),
              ),
            )
            .finally(() => setBusy(false));
        }}
      >
        {error && <Feedback message={error} error />}
        {!rule && (
          <Field label="Template">
            <WorkspaceSelect
              defaultValue=""
              onChange={(event) => {
                const template = templates.find(
                  (item) => item.name === event.target.value,
                );
                if (template) {
                  setTitle(template.name);
                  setDescription(template.description);
                  setKind(template.kind);
                }
              }}
            >
              <option value="">Choose a starting point</option>
              {templates.map((item) => (
                <option key={item.name}>{item.name}</option>
              ))}
            </WorkspaceSelect>
          </Field>
        )}
        <Field label="Name">
          <input
            required
            maxLength={120}
            className={fieldControl}
            value={title}
            onChange={(event) => setTitle(event.target.value)}
          />
        </Field>
        <Field label="Business expectation">
          <textarea
            maxLength={3000}
            className={`min-h-15 p-2 ${fieldControl}`}
            value={description}
            onChange={(event) => setDescription(event.target.value)}
          />
        </Field>
        <Field label="Tags, separated by commas">
          <input
            name="tags"
            maxLength={400}
            className={fieldControl}
            defaultValue={config?.tags?.join(", ") ?? ""}
          />
        </Field>
        <Field label="Read-only connection">
          <WorkspaceSelect
            value={connection}
            onChange={(event) => {
              setConnection(event.target.value);
              setSchemas([]);
              setTables([]);
              setColumns([]);
              setTable("");
              setDatabase(
                connections.find(({ id }) => id === event.target.value)?.config
                  .database ?? "",
              );
            }}
          >
            <option value="">Select a connection</option>
            {connections.map((profile) => (
              <option key={profile.id} value={profile.id}>
                {profile.name}
              </option>
            ))}
          </WorkspaceSelect>
        </Field>
        <div className="grid gap-2 sm:grid-cols-3">
          <Field label="Database">
            <input
              required
              className={fieldControl}
              value={database}
              onChange={(event) => {
                setDatabase(event.target.value);
                setSchemas([]);
                setTables([]);
                setColumns([]);
              }}
            />
          </Field>
          <Field label="Schema">
            {connected && schemas.length ? (
              <WorkspaceSelect
                value={schema}
                onChange={(event) => {
                  setSchema(event.target.value);
                  setTable("");
                  setTables([]);
                  setColumns([]);
                }}
              >
                <option value="">Select schema</option>
                {schemas.map((name) => (
                  <option key={name}>{name}</option>
                ))}
              </WorkspaceSelect>
            ) : (
              <input
                required
                value={schema}
                className={fieldControl}
                onChange={(event) => setSchema(event.target.value)}
              />
            )}
          </Field>
          <Field label="Table">
            {connected && tables.length ? (
              <WorkspaceSelect
                value={table}
                onChange={(event) => {
                  setTable(event.target.value);
                  setColumns([]);
                }}
              >
                <option value="">Select table</option>
                {tables.map((name) => (
                  <option key={name}>{name}</option>
                ))}
              </WorkspaceSelect>
            ) : (
              <input
                required
                value={table}
                className={fieldControl}
                onChange={(event) => setTable(event.target.value)}
              />
            )}
          </Field>
        </div>
        {!!connection && !connected && (
          <button
            type="button"
            className={`w-fit ${secondaryButton}`}
            onClick={() => {
              void databaseService
                .open(connection)
                .then(refresh, (error) =>
                  setError(
                    operationMessage(error, "Could not load database choices."),
                  ),
                );
            }}
          >
            Connect to load database choices
          </button>
        )}
        {kind !== "row_count" && (
          <div
            className="grid gap-2 sm:grid-cols-2"
            key={`${connection}/${database}/${schema}/${table}`}
          >
            {(
              [
                ["column", "Checked column"],
                ["keyColumn", "Primary or unique key column"],
              ] as const
            ).map(([field, name]) => (
              <Field label={name} key={field}>
                {connected && columns.length ? (
                  <WorkspaceSelect
                    name={field}
                    value={selectedColumns[field]}
                    onChange={(event) => {
                      const value = event.target.value;
                      setSelectedColumns((current) => ({
                        ...current,
                        [field]: value,
                      }));
                    }}
                  >
                    <option value="">Select column</option>
                    {selectedColumns[field] &&
                      !columns.includes(selectedColumns[field]) && (
                        <option>{selectedColumns[field]}</option>
                      )}
                    {columns.map((column) => (
                      <option key={column}>{column}</option>
                    ))}
                  </WorkspaceSelect>
                ) : (
                  <input
                    required
                    name={field}
                    value={selectedColumns[field]}
                    onChange={(event) => {
                      const value = event.target.value;
                      setSelectedColumns((current) => ({
                        ...current,
                        [field]: value,
                      }));
                    }}
                    className={fieldControl}
                  />
                )}
              </Field>
            ))}
          </div>
        )}
        <Field label="Check">
          <WorkspaceSelect
            value={kind}
            onChange={(event) => setKind(event.target.value as Check["kind"])}
          >
            {Object.entries(ruleTypes).map(([value, name]) => (
              <option value={value} key={value}>
                {name}
              </option>
            ))}
          </WorkspaceSelect>
        </Field>
        {kind === "allowed" && (
          <Field label="Allowed values, one per line">
            <textarea
              name="allowed"
              required
              defaultValue={
                original?.kind === "allowed" ? original.values.join("\n") : ""
              }
              className={`min-h-20 p-2 ${fieldControl}`}
            />
          </Field>
        )}
        {kind === "row_count" && (
          <div className="grid gap-2 sm:grid-cols-2">
            <Field label="Minimum rows">
              <input
                type="number"
                required
                min={0}
                max={4294967295}
                name="minimum"
                defaultValue={
                  original?.kind === "row_count" ? original.minimum : 0
                }
                className={fieldControl}
              />
            </Field>
            <Field label="Maximum rows">
              <input
                type="number"
                required
                min={0}
                max={4294967295}
                name="maximum"
                defaultValue={
                  original?.kind === "row_count" ? original.maximum : ""
                }
                className={fieldControl}
              />
            </Field>
          </div>
        )}
        {kind === "range" && (
          <div className="grid gap-2 sm:grid-cols-2">
            <Field label="Minimum">
              <input
                required
                name="minimum"
                defaultValue={
                  original?.kind === "range" ? original.minimum : ""
                }
                className={fieldControl}
              />
            </Field>
            <Field label="Maximum">
              <input
                required
                name="maximum"
                defaultValue={
                  original?.kind === "range" ? original.maximum : ""
                }
                className={fieldControl}
              />
            </Field>
          </div>
        )}
        {kind === "ordered" && (
          <Field label="Column that must be greater than or equal to the checked column">
            <input
              required
              name="otherColumn"
              defaultValue={
                original?.kind === "ordered" ? original.otherColumn : ""
              }
              className={fieldControl}
            />
          </Field>
        )}
        {kind === "balance" && (
          <>
            <p className="text-xs text-workspace-secondary">
              The checked column is the stored balance. Compare it with the
              total minus payments in the selected status. Use a single currency
              and matching units.
            </p>
            <div className="grid gap-2 sm:grid-cols-3">
              {(
                [
                  ["sourceTotal", "Invoice total column"],
                  ["sourceJoin", "Invoice join key"],
                  ["relatedSchema", "Payment schema"],
                  ["relatedTable", "Payment table"],
                  ["relatedJoin", "Payment join column"],
                  ["relatedAmount", "Payment amount column"],
                  ["relatedStatus", "Payment status column"],
                  ["includedStatus", "Included payment status"],
                  ["tolerance", "Permitted difference"],
                ] as const
              ).map(([key, label]) => (
                <Field key={key} label={label}>
                  <input
                    required
                    name={key}
                    className={fieldControl}
                    defaultValue={
                      original?.kind === "balance"
                        ? original[key]
                        : key === "tolerance"
                          ? "0"
                          : key === "relatedSchema"
                            ? "public"
                            : ""
                    }
                  />
                </Field>
              ))}
            </div>
          </>
        )}
        {kind === "orphan" && (
          <div className="grid gap-2 sm:grid-cols-3">
            <Field label="Related schema">
              <input
                required
                name="relatedSchema"
                defaultValue={
                  original?.kind === "orphan"
                    ? original.relatedSchema
                    : "public"
                }
                className={fieldControl}
              />
            </Field>
            <Field label="Related table">
              <input
                required
                name="relatedTable"
                defaultValue={
                  original?.kind === "orphan" ? original.relatedTable : ""
                }
                className={fieldControl}
              />
            </Field>
            <Field label="Related key">
              <input
                required
                name="relatedColumn"
                defaultValue={
                  original?.kind === "orphan" ? original.relatedColumn : ""
                }
                className={fieldControl}
              />
            </Field>
          </div>
        )}
        <div className="grid gap-2 sm:grid-cols-2">
          <Field label="Severity">
            <WorkspaceSelect
              name="severity"
              defaultValue={config?.severity ?? "medium"}
            >
              {["informational", "low", "medium", "high", "critical"].map(
                (value) => (
                  <option key={value}>{value}</option>
                ),
              )}
            </WorkspaceSelect>
          </Field>
          {kind !== "row_count" && (
            <Field label="Permitted violations">
              <input
                type="number"
                min={0}
                max={4294967295}
                step={1}
                required
                name="permittedViolations"
                defaultValue={config?.permittedViolations ?? 0}
                className={fieldControl}
              />
            </Field>
          )}
        </div>
        <p className="text-xs text-workspace-secondary">
          Counts apply to rows visible to the role in the selected base table.
          Reports retain at most 50 violating keys.
        </p>
        {sql && (
          <pre
            aria-label="Generated SQL"
            className="max-h-56 overflow-auto whitespace-pre-wrap rounded bg-workspace-elevated p-3 text-xs"
          >
            {sql}
          </pre>
        )}
        <div className="flex flex-wrap justify-end gap-2">
          <button
            type="submit"
            value="preview"
            disabled={busy}
            className={secondaryButton}
          >
            Preview SQL
          </button>
          <button type="submit" disabled={busy} className={primaryButton}>
            Save rule
          </button>
        </div>
      </form>
    </WorkspaceDialog>
  );
}
