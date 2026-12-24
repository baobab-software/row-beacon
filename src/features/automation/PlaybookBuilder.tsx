import { ArrowDown, ArrowUp, Plus, Trash2 } from "lucide-react";
import { operationMessage } from "../database/service";
import { automation } from "./service";
import { useEffect, useState } from "react";
import { ai, type Configuration } from "../ai/service";
import {
  Field,
  fieldControl,
  WorkspaceSelect,
  primaryButton,
} from "../../components/ui/WorkspaceControls";
import { secondaryButton } from "../../components/ui/WorkspaceButtons";
import { useDatabaseWorkspace } from "../database/context";
import type { Rule, Suite } from "../verification/service";
import type {
  Action,
  Condition,
  Definition,
  ParameterKind,
  Playbook,
  Severity,
  Step,
} from "./service";

const actions: Record<Action["kind"], string> = {
  ai_review: "Review verification results with AI",
  use_investigation: "Link to an existing investigation",
  create_investigation: "Create an investigation",
  select_records: "Run an approved record query",
  inspect_table: "Inspect table metadata and relationships",
  compare_records: "Compare record datasets",
  compare_verifications: "Compare verification executions",
  record_note: "Add investigation note",
  record_observation: "Create investigation observation",
  bookmark_records: "Bookmark selected records",
  capture_records: "Capture selected records",
  save_snapshot: "Save a record snapshot",
  verify_rule: "Run verification rule",
  verify_suite: "Run verification suite",
  compare_snapshot: "Compare live data to a snapshot",
  incident: "Record a verification incident",
  notify: "Send an in-app notification",
  open_investigation: "Open a linked investigation",
  capture_summary: "Capture verification summary",
  check_evidence: "Check captured evidence integrity",
  report_draft: "Generate a report draft",
};

const conditions: Record<Condition["kind"], string> = {
  passed: "Verification passed",
  failed: "Verification found violations",
  violations_exceed: "Violations exceed an integer parameter",
  dataset_changed: "Dataset changed",
  numeric_above: "Numeric column sum exceeds a threshold",
  numeric_below: "Numeric column sum is below a threshold",
  records_found: "Query returned records",
  no_records: "Query returned no records",
  count_above: "Record count exceeds an integer parameter",
  count_below: "Record count is below an integer parameter",
  step_succeeded: "Previous step completed",
  step_failed: "Previous step failed",
};

const parameterKinds: ParameterKind[] = [
  "string",
  "integer",
  "decimal",
  "boolean",
  "date",
  "timestamp",
  "uuid",
  "enumeration",
];
export const severities: Severity[] = ["low", "medium", "high", "critical"];

export function OptionField({
  label,
  value,
  choices,
  onChange,
  disabled,
}: {
  label: string;
  value: string;
  choices: [string, string][];
  onChange: (value: string) => void;
  disabled?: boolean;
}) {
  return (
    <Field label={label}>
      <WorkspaceSelect
        aria-label={label}
        value={value}
        disabled={disabled}
        onChange={(event) => onChange(event.target.value)}
      >
        {choices.map(([id, label]) => (
          <option key={id} value={id}>
            {label}
          </option>
        ))}
      </WorkspaceSelect>
    </Field>
  );
}

export function newDefinition(connectionId = ""): Definition {
  return {
    format: 1,
    name: "",
    description: "",
    category: "",
    connectionId,
    parameters: [],
    steps: [],
  };
}

function actionFor(kind: Action["kind"]): Action {
  switch (kind) {
    case "use_investigation":
      return { kind, investigationId: "" };
    case "create_investigation":
      return { kind, title: "" };
    case "ai_review":
      return {
        kind,
        source: "",
        providerId: "",
        consentRevision: "",
        model: "",
        mode: "explain",
        shareAggregate: false,
      };
    case "select_records":
      return {
        kind,
        query: {
          database: "",
          schema: "public",
          table: "",
          keyColumn: "id",
          columns: [],
          maxRecords: 20,
        },
      };
    case "inspect_table":
      return { kind, database: "", schema: "public", table: "" };
    case "compare_records":
      return { kind, before: "", after: "" };
    case "compare_verifications":
      return { kind, source: "", baselineRunId: "" };
    case "record_note":
      return { kind, source: "", text: "" };
    case "record_observation":
      return { kind, source: "", title: "", text: "", severity: "medium" };
    case "bookmark_records":
      return { kind, source: "", records: "" };
    case "capture_records":
      return {
        kind,
        source: "",
        records: "",
        columns: [],
        maskColumns: [],
        maxRecords: 10,
      };
    case "save_snapshot":
      return { kind, source: "", name: "" };
    case "verify_rule":
      return { kind, ruleId: "" };
    case "verify_suite":
      return { kind, suiteId: "" };
    case "compare_snapshot":
      return { kind, baselineId: "" };
    case "incident":
      return { kind, source: "", severity: "high", cooldownSeconds: 3600 };
    case "report_draft":
      return { kind, source: "", templateId: "" };
    default:
      return { kind, source: "" };
  }
}

const placeholder: [string, string] = ["", "Choose…"];

export function PlaybookBuilder({
  initial,
  book,
  rules,
  suites,
  snapshots,
  templates,
  onSave,
  busy,
}: {
  initial: Definition;
  book?: Playbook;
  rules: Rule[];
  suites: Suite[];
  snapshots: [string, string][];
  templates: [string, string][];
  onSave: (definition: Definition) => void;
  busy: boolean;
}) {
  const { profiles, engineCapabilities } = useDatabaseWorkspace();
  const [draft, setDraft] = useState<Definition>(() => ({
    ...initial,
    parameters: initial.parameters ?? [],
    steps: (initial.steps ?? []).map((step) => ({
      ...step,
      dependsOn: step.dependsOn ?? [],
    })),
  }));
  const [validation, setValidation] = useState("");
  const [active, setActive] = useState(draft.steps[0]?.id ?? "");
  const stepIndex = draft.steps.findIndex(({ id }) => id === active);
  const selected = draft.steps[stepIndex];
  const prior = draft.steps.slice(0, Math.max(0, stepIndex));
  const priorChoices: [string, string][] = [
    placeholder,
    ...prior.map(({ id, action }): [string, string] => [
      id,
      actions[action.kind],
    ]),
  ];
  const parameters = draft.parameters.filter(
    (entry) =>
      entry.kind === "integer" ||
      (selected?.when && "column" in selected.when && entry.kind === "decimal"),
  );
  const scopedRules = rules.filter(
    (rule) =>
      rule.enabled &&
      !rule.archived &&
      rule.config.connectionId === draft.connectionId,
  );

  function update(step: Step) {
    setDraft((value) => ({
      ...value,
      steps: value.steps.map((item) => (item.id === step.id ? step : item)),
    }));
  }

  function move(by: number) {
    const next = stepIndex + by;
    if (next < 0 || next >= draft.steps.length) return;
    const steps = [...draft.steps];
    [steps[stepIndex], steps[next]] = [steps[next], steps[stepIndex]];
    setDraft({ ...draft, steps });
  }

  function add(kind: Action["kind"]) {
    const step = {
      id: crypto.randomUUID(),
      action: actionFor(kind),
      dependsOn: [],
    };
    setDraft({ ...draft, steps: [...draft.steps, step] });
    setActive(step.id);
  }

  function changeAction(action: Action) {
    if (selected) update({ ...selected, action });
  }

  const action = selected?.action;
  const readChoices = priorChoices.filter(
    ([id]) =>
      !id ||
      prior.some(
        (step) => step.id === id && step.action.kind === "select_records",
      ),
  );
  const hasLimit = (
    kind?: string,
  ): kind is "violations_exceed" | "count_above" | "count_below" =>
    kind === "violations_exceed" ||
    kind === "count_above" ||
    kind === "count_below";
  return (
    <form
      className="grid gap-4"
      onSubmit={(event) => {
        event.preventDefault();
        onSave(draft);
      }}
    >
      <div className="grid gap-3 sm:grid-cols-2">
        <Field label="Playbook name">
          <input
            required
            maxLength={120}
            className={fieldControl}
            value={draft.name}
            onChange={(event) =>
              setDraft({ ...draft, name: event.target.value })
            }
          />
        </Field>
        <OptionField
          label="Read-only connection"
          value={draft.connectionId}
          choices={[
            placeholder,
            ...profiles
              .filter(
                (profile) =>
                  profile.config.readOnly &&
                  engineCapabilities(profile.config.engine)?.supportsAutomation,
              )
              .map((profile): [string, string] => [profile.id, profile.name]),
          ]}
          onChange={(connectionId) => setDraft({ ...draft, connectionId })}
        />
        <Field label="Description">
          <input
            maxLength={500}
            className={fieldControl}
            value={draft.description}
            onChange={(event) =>
              setDraft({ ...draft, description: event.target.value })
            }
          />
        </Field>
        <Field label="Category">
          <input
            maxLength={80}
            className={fieldControl}
            value={draft.category}
            onChange={(event) =>
              setDraft({ ...draft, category: event.target.value })
            }
          />
        </Field>
      </div>
      <details className="rounded-xl border border-workspace-border p-3">
        <summary className="cursor-pointer font-semibold">
          Input parameters
        </summary>
        <div className="mt-3 grid gap-2">
          {draft.parameters.map((parameter, index) => (
            <div key={index} className="grid gap-2 sm:grid-cols-[1fr_1fr_auto]">
              <Field label="Parameter ID">
                <input
                  className={fieldControl}
                  value={parameter.name}
                  onChange={(event) =>
                    setDraft({
                      ...draft,
                      parameters: draft.parameters.map((p, i) =>
                        i === index ? { ...p, name: event.target.value } : p,
                      ),
                    })
                  }
                />
              </Field>
              <OptionField
                label="Type"
                value={parameter.kind}
                choices={parameterKinds.map((kind) => [kind, kind])}
                onChange={(kind) =>
                  setDraft({
                    ...draft,
                    parameters: draft.parameters.map((p, i) =>
                      i === index
                        ? { ...p, kind: kind as ParameterKind, choices: [] }
                        : p,
                    ),
                  })
                }
              />
              <button
                type="button"
                className={`self-end ${secondaryButton}`}
                aria-label="Remove parameter"
                onClick={() =>
                  setDraft({
                    ...draft,
                    parameters: draft.parameters.filter((_, i) => i !== index),
                  })
                }
              >
                <Trash2 size={14} />
              </button>
              {parameter.kind === "enumeration" && (
                <Field label="Choices separated by commas">
                  <input
                    className={fieldControl}
                    value={parameter.choices.join(",")}
                    onChange={(event) =>
                      setDraft({
                        ...draft,
                        parameters: draft.parameters.map((p, i) =>
                          i === index
                            ? { ...p, choices: event.target.value.split(",") }
                            : p,
                        ),
                      })
                    }
                  />
                </Field>
              )}
            </div>
          ))}
          <button
            type="button"
            disabled={draft.parameters.length >= 16}
            className={`w-fit ${secondaryButton}`}
            onClick={() =>
              setDraft({
                ...draft,
                parameters: [
                  ...draft.parameters,
                  { name: "", kind: "string", choices: [] },
                ],
              })
            }
          >
            Add parameter
          </button>
        </div>
      </details>
      <div className="grid gap-3 @min-[45rem]:grid-cols-[minmax(0,1fr)_minmax(0,1fr)]">
        <section className="grid content-start gap-2 rounded-xl border border-workspace-border p-3">
          <h3 className="font-semibold">Workflow</h3>
          <ol className="grid gap-2">
            {draft.steps.map((step, index) => (
              <li key={step.id}>
                <button
                  type="button"
                  aria-pressed={step.id === active}
                  className={`w-full justify-start ${secondaryButton} aria-pressed:border-workspace-accent aria-pressed:bg-workspace-card`}
                  onClick={() => setActive(step.id)}
                >
                  {index + 1}. {actions[step.action.kind]}
                  {step.when ? ` · ${conditions[step.when.kind]}` : ""}
                </button>
              </li>
            ))}
          </ol>
          {!draft.steps.length && (
            <p className="text-workspace-secondary">
              Add a verification step to start.
            </p>
          )}
          <WorkspaceSelect
            aria-label="Add workflow step"
            value=""
            disabled={draft.steps.length >= 24}
            onChange={(event) => add(event.target.value as Action["kind"])}
          >
            <option value="" disabled>
              Add a step
            </option>
            {Object.entries(actions).map(([kind, label]) => (
              <option value={kind} key={kind}>
                {label}
              </option>
            ))}
          </WorkspaceSelect>
        </section>
        {selected && action && (
          <section className="grid content-start gap-3 rounded-xl border border-workspace-border p-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <h3 className="font-semibold">{actions[action.kind]}</h3>
              <div className="flex gap-1">
                <button
                  type="button"
                  aria-label="Move step up"
                  disabled={stepIndex === 0}
                  className={secondaryButton}
                  onClick={() => move(-1)}
                >
                  <ArrowUp size={14} />
                </button>
                <button
                  type="button"
                  aria-label="Move step down"
                  disabled={stepIndex === draft.steps.length - 1}
                  className={secondaryButton}
                  onClick={() => move(1)}
                >
                  <ArrowDown size={14} />
                </button>
                <button
                  type="button"
                  aria-label="Remove step"
                  className={secondaryButton}
                  onClick={() => {
                    const steps = draft.steps.filter(
                      (step) => step.id !== active,
                    );
                    setDraft({ ...draft, steps });
                    setActive(steps[0]?.id ?? "");
                  }}
                >
                  <Trash2 size={14} />
                </button>
              </div>
            </div>
            {action.kind === "verify_rule" && (
              <OptionField
                label="Verification rule"
                value={action.ruleId}
                choices={[
                  placeholder,
                  ...scopedRules.map((rule): [string, string] => [
                    rule.id,
                    `${rule.config.name} · ${rule.config.schema}.${rule.config.table}`,
                  ]),
                ]}
                onChange={(ruleId) => changeAction({ ...action, ruleId })}
              />
            )}
            {action.kind === "verify_suite" && (
              <OptionField
                label="Verification suite"
                value={action.suiteId}
                choices={[
                  placeholder,
                  ...suites
                    .filter((suite) =>
                      suite.ruleIds.every((id) =>
                        scopedRules.some((rule) => rule.id === id),
                      ),
                    )
                    .map((suite): [string, string] => [suite.id, suite.name]),
                ]}
                onChange={(suiteId) => changeAction({ ...action, suiteId })}
              />
            )}
            {action.kind === "compare_snapshot" && (
              <OptionField
                label="Baseline snapshot"
                value={action.baselineId}
                choices={[placeholder, ...snapshots]}
                onChange={(baselineId) =>
                  changeAction({ ...action, baselineId })
                }
              />
            )}
            {"source" in action && (
              <OptionField
                label="Source step"
                value={action.source}
                choices={priorChoices}
                onChange={(source) => changeAction({ ...action, source })}
              />
            )}
            <RecordActionFields
              action={action}
              changeAction={changeAction}
              readChoices={readChoices}
              parameters={draft.parameters.map((p) => p.name)}
            />
            {action.kind === "incident" && (
              <>
                <OptionField
                  label="Severity"
                  value={action.severity}
                  choices={severities.map((severity) => [severity, severity])}
                  onChange={(severity) =>
                    changeAction({ ...action, severity: severity as Severity })
                  }
                />
                <OptionField
                  label="After a resolved incident recurs"
                  value={action.recurrence ?? "reopen"}
                  choices={[
                    ["reopen", "Reopen the incident"],
                    ["linked_incident", "Create a linked incident"],
                  ]}
                  onChange={(recurrence) =>
                    changeAction({
                      ...action,
                      recurrence: recurrence as "reopen" | "linked_incident",
                    })
                  }
                />
                <Field label="Notification cooldown (seconds)">
                  <input
                    type="number"
                    min={0}
                    max={604800}
                    className={fieldControl}
                    value={action.cooldownSeconds}
                    onChange={(event) =>
                      changeAction({
                        ...action,
                        cooldownSeconds: event.target.valueAsNumber,
                      })
                    }
                  />
                </Field>
              </>
            )}
            {action.kind === "report_draft" && (
              <OptionField
                label="Report template"
                value={action.templateId}
                choices={[placeholder, ...templates]}
                onChange={(templateId) =>
                  changeAction({ ...action, templateId })
                }
              />
            )}
            <OptionField
              label="Run when"
              value={selected.when?.kind ?? ""}
              choices={[
                ["", "Always"],
                ...(Object.entries(conditions) as [string, string][]),
              ]}
              onChange={(kind) => {
                const step = selected.when?.step ?? "";
                const when: Condition | null =
                  kind === "numeric_above" || kind === "numeric_below"
                    ? { kind, step, parameter: "", column: "" }
                    : hasLimit(kind)
                      ? { kind, step, parameter: "" }
                      : kind
                        ? {
                            kind: kind as Exclude<
                              Condition["kind"],
                              | "violations_exceed"
                              | "count_above"
                              | "count_below"
                              | "numeric_above"
                              | "numeric_below"
                            >,
                            step,
                          }
                        : null;
                update({ ...selected, when });
              }}
            />
            {selected.when && (
              <OptionField
                label="Condition source"
                value={selected.when.step}
                choices={priorChoices}
                onChange={(step) => {
                  if (selected.when)
                    update({ ...selected, when: { ...selected.when, step } });
                }}
              />
            )}
            {selected.when && "column" in selected.when && (
              <TextField
                label="Numeric column from the selected record read"
                value={selected.when.column}
                onChange={(column) => {
                  if (selected.when && "column" in selected.when)
                    update({ ...selected, when: { ...selected.when, column } });
                }}
              />
            )}
            {selected.when && "parameter" in selected.when && (
              <OptionField
                label="Threshold parameter"
                value={selected.when.parameter}
                choices={[
                  placeholder,
                  ...parameters.map((p): [string, string] => [p.name, p.name]),
                ]}
                onChange={(parameter) => {
                  if (selected.when && "parameter" in selected.when)
                    update({
                      ...selected,
                      when: { ...selected.when, parameter },
                    });
                }}
              />
            )}
            {prior.length > 0 && (
              <fieldset className="grid gap-1">
                <legend className="text-xs text-workspace-secondary">
                  Requires these steps to complete
                </legend>
                {prior.map((step) => (
                  <label key={step.id} className="workspace-choice">
                    <input
                      type="checkbox"
                      checked={selected.dependsOn.includes(step.id)}
                      onChange={(event) =>
                        update({
                          ...selected,
                          dependsOn: event.target.checked
                            ? [...selected.dependsOn, step.id]
                            : selected.dependsOn.filter((id) => id !== step.id),
                        })
                      }
                    />
                    {actions[step.action.kind]}
                  </label>
                ))}
              </fieldset>
            )}
          </section>
        )}
      </div>
      <details className="rounded-xl border border-workspace-border p-3">
        <summary className="cursor-pointer font-semibold">
          Execution preview
        </summary>
        <ol className="list-decimal space-y-1 pl-5 pt-2">
          {draft.steps.map((step) => (
            <li key={step.id}>
              {actions[step.action.kind]}
              {step.when
                ? ` · ${conditions[step.when.kind]} (${step.when.step})`
                : ""}
              {step.dependsOn.length
                ? ` · requires ${step.dependsOn.join(", ")}`
                : ""}
            </li>
          ))}
        </ol>
        <button
          type="button"
          className={`mt-2 ${secondaryButton}`}
          onClick={() =>
            void automation.validate(JSON.stringify(draft)).then(
              () => setValidation("Workflow definition is valid."),
              (error) =>
                setValidation(
                  operationMessage(error, "Workflow validation failed."),
                ),
            )
          }
        >
          Validate workflow
        </button>
        <p role="status" className="mt-2 text-sm">
          {validation}
        </p>
      </details>
      <button
        type="submit"
        className={`w-fit ${primaryButton}`}
        disabled={busy || !draft.connectionId || !draft.steps.length}
      >
        <Plus size={14} aria-hidden="true" />
        {book ? "Save new version" : "Save draft"}
      </button>
    </form>
  );
}

function RecordActionFields({
  action,
  changeAction,
  readChoices,
  parameters,
}: {
  action: Action;
  changeAction: (action: Action) => void;
  readChoices: [string, string][];
  parameters: string[];
}) {
  if (action.kind === "ai_review")
    return <AiReviewFields action={action} changeAction={changeAction} />;
  if (action.kind === "select_records" || action.kind === "inspect_table") {
    const target = action.kind === "select_records" ? action.query : action;
    const changeTarget = (
      field: "database" | "schema" | "table",
      value: string,
    ) => {
      if (action.kind === "select_records")
        changeAction({ ...action, query: { ...action.query, [field]: value } });
      else changeAction({ ...action, [field]: value });
    };
    return (
      <>
        <TextField
          label="Database"
          value={target.database}
          onChange={(value) => changeTarget("database", value)}
        />
        <TextField
          label="Schema"
          value={target.schema}
          onChange={(value) => changeTarget("schema", value)}
        />
        <TextField
          label="Table"
          value={target.table}
          onChange={(value) => changeTarget("table", value)}
        />
        {action.kind === "select_records" && (
          <>
            <TextField
              label="Unique matching key column"
              value={action.query.keyColumn}
              onChange={(keyColumn) =>
                changeAction({
                  ...action,
                  query: { ...action.query, keyColumn },
                })
              }
            />
            <TextField
              label="Read columns, separated by commas"
              value={action.query.columns.join(",")}
              onChange={(value) =>
                changeAction({
                  ...action,
                  query: { ...action.query, columns: value.split(",") },
                })
              }
            />
            <OptionField
              label="Match key to parameter"
              value={action.query.keyParameter ?? ""}
              choices={[
                ["", "No key filter"],
                ...parameters.map((p): [string, string] => [p, p]),
              ]}
              onChange={(keyParameter) =>
                changeAction({
                  ...action,
                  query: {
                    ...action.query,
                    keyParameter: keyParameter || null,
                  },
                })
              }
            />
            <RecordLimit
              value={action.query.maxRecords}
              onChange={(maxRecords) =>
                changeAction({
                  ...action,
                  query: { ...action.query, maxRecords },
                })
              }
            />
          </>
        )}
      </>
    );
  }
  switch (action.kind) {
    case "use_investigation":
      return (
        <TextField
          label="Investigation ID"
          value={action.investigationId}
          onChange={(investigationId) =>
            changeAction({ ...action, investigationId })
          }
        />
      );
    case "create_investigation":
      return (
        <TextField
          label="Investigation title"
          value={action.title}
          onChange={(title) => changeAction({ ...action, title })}
        />
      );
    case "compare_records":
      return (
        <>
          <OptionField
            label="Baseline read"
            value={action.before}
            choices={readChoices}
            onChange={(before) => changeAction({ ...action, before })}
          />
          <OptionField
            label="Follow-up read"
            value={action.after}
            choices={readChoices}
            onChange={(after) => changeAction({ ...action, after })}
          />
        </>
      );
    case "compare_verifications":
      return (
        <TextField
          label="Baseline verification execution ID"
          value={action.baselineRunId}
          onChange={(baselineRunId) =>
            changeAction({ ...action, baselineRunId })
          }
        />
      );
    case "record_note":
      return (
        <TextField
          label="Note"
          value={action.text}
          onChange={(text) => changeAction({ ...action, text })}
        />
      );
    case "record_observation":
      return (
        <>
          <TextField
            label="Observation title"
            value={action.title}
            onChange={(title) => changeAction({ ...action, title })}
          />
          <TextField
            label="Observation"
            value={action.text}
            onChange={(text) => changeAction({ ...action, text })}
          />
          <OptionField
            label="Severity"
            value={action.severity}
            choices={severities.map((severity) => [severity, severity])}
            onChange={(severity) =>
              changeAction({ ...action, severity: severity as Severity })
            }
          />
        </>
      );
    case "bookmark_records":
      return (
        <OptionField
          label="Record read"
          value={action.records}
          choices={readChoices}
          onChange={(records) => changeAction({ ...action, records })}
        />
      );
    case "capture_records":
      return (
        <>
          <OptionField
            label="Record read"
            value={action.records}
            choices={readChoices}
            onChange={(records) => changeAction({ ...action, records })}
          />
          <TextField
            label="Permitted evidence columns, separated by commas"
            value={action.columns.join(",")}
            onChange={(value) =>
              changeAction({ ...action, columns: value.split(",") })
            }
          />
          <TextField
            label="Columns to mask, separated by commas"
            value={action.maskColumns.join(",")}
            onChange={(value) =>
              changeAction({
                ...action,
                maskColumns: value ? value.split(",") : [],
              })
            }
          />
          <RecordLimit
            value={action.maxRecords}
            onChange={(maxRecords) => changeAction({ ...action, maxRecords })}
          />
        </>
      );
    case "save_snapshot":
      return (
        <TextField
          label="Snapshot name"
          value={action.name}
          onChange={(name) => changeAction({ ...action, name })}
        />
      );
    default:
      return null;
  }
}

function TextField({
  label,
  value,
  onChange,
}: {
  label: string;
  value: string;
  onChange: (value: string) => void;
}) {
  return (
    <Field label={label}>
      <input
        className={fieldControl}
        value={value}
        onChange={(event) => onChange(event.target.value)}
      />
    </Field>
  );
}

function RecordLimit({
  value,
  onChange,
}: {
  value: number;
  onChange: (value: number) => void;
}) {
  return (
    <Field label="Maximum records">
      <input
        className={fieldControl}
        type="number"
        min={1}
        max={100}
        value={value}
        onChange={(event) => onChange(Number(event.target.value))}
      />
    </Field>
  );
}

function AiReviewFields({
  action,
  changeAction,
}: {
  action: Extract<Action, { kind: "ai_review" }>;
  changeAction: (action: Action) => void;
}) {
  const [providers, setProviders] = useState<Configuration[]>([]);
  const [error, setError] = useState("");
  useEffect(() => {
    let live = true;
    void ai.configurations().then(
      (values) => {
        if (live) setProviders(values.filter((provider) => provider.enabled));
      },
      (error) => {
        if (live)
          setError(operationMessage(error, "Could not load AI providers."));
      },
    );
    return () => {
      live = false;
    };
  }, []);
  const provider = providers.find(
    (provider) => provider.id === action.providerId,
  );
  return (
    <>
      {error && <p role="alert">{error}</p>}
      <OptionField
        label="AI mode"
        value={action.mode}
        choices={[
          ["explain", "Explain verification results"],
          ["suggest_actions", "Suggest investigation actions"],
          ["draft_summary", "Draft a summary"],
        ]}
        onChange={(mode) =>
          changeAction({ ...action, mode: mode as typeof action.mode })
        }
      />
      <OptionField
        label="AI provider"
        value={action.providerId}
        choices={[
          placeholder,
          ...providers.map((provider): [string, string] => [
            provider.id,
            provider.label,
          ]),
        ]}
        onChange={(providerId) => {
          const chosen = providers.find(
            (provider) => provider.id === providerId,
          );
          changeAction({
            ...action,
            providerId,
            consentRevision: chosen?.revision ?? "",
            model: chosen?.defaultModel ?? "",
            shareAggregate: false,
          });
        }}
      />
      <TextField
        label="Model ID"
        value={action.model}
        onChange={(model) =>
          changeAction({ ...action, model, shareAggregate: false })
        }
      />
      {provider && (
        <label className="workspace-choice">
          <input
            type="checkbox"
            checked={
              action.shareAggregate &&
              action.consentRevision === provider.revision
            }
            onChange={(event) =>
              changeAction({
                ...action,
                consentRevision: provider.revision,
                shareAggregate: event.target.checked,
              })
            }
          />{" "}
          Allow approved runs, including scheduled runs, to send aggregate
          verification counts and outcomes to {provider.endpoint}
        </label>
      )}
    </>
  );
}
