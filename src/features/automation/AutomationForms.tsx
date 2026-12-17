import { useEffect, useState } from "react";
import { Play } from "lucide-react";
import {
  Field,
  Feedback,
  fieldControl,
  primaryButton,
} from "../../components/ui/WorkspaceControls";
import { useDatabaseWorkspace } from "../database/context";
import { operationMessage } from "../database/service";
import { ai, type Configuration } from "../ai/service";
import { OptionField, severities } from "./PlaybookBuilder";
import type {
  Cadence,
  Incident,
  IncidentStatus,
  Parameters,
  Playbook,
  Schedule,
  ScheduleSpec,
  Severity,
} from "./service";

function ParameterFields({
  book,
  parameters,
  onChange,
}: {
  book: Playbook;
  parameters: Parameters;
  onChange: (value: Parameters) => void;
}) {
  return book.definition.parameters.map((p) => {
    const value = parameters[p.name];
    const set = (value: string | number | boolean) =>
      onChange({ ...parameters, [p.name]: value });
    if (p.kind === "boolean")
      return (
        <label key={p.name} className="workspace-choice">
          <input
            type="checkbox"
            checked={Boolean(value)}
            onChange={(event) => set(event.target.checked)}
          />
          {p.name}
        </label>
      );
    if (p.kind === "enumeration")
      return (
        <OptionField
          key={p.name}
          label={p.name}
          value={String(value ?? "")}
          choices={[
            ["", "Choose…"],
            ...p.choices.map((choice): [string, string] => [choice, choice]),
          ]}
          onChange={set}
        />
      );
    return (
      <Field key={p.name} label={p.name}>
        <input
          required
          type={
            p.kind === "integer"
              ? "number"
              : p.kind === "date"
                ? "date"
                : "text"
          }
          step={p.kind === "integer" ? 1 : undefined}
          placeholder={
            p.kind === "timestamp" ? "2026-12-17T09:00:00Z" : undefined
          }
          className={fieldControl}
          value={Number.isNaN(value) ? "" : String(value ?? "")}
          onChange={(event) =>
            set(
              p.kind === "integer"
                ? event.target.valueAsNumber
                : event.target.value,
            )
          }
        />
      </Field>
    );
  });
}

export function ScheduleForm({
  book,
  existing,
  onSave,
  busy,
}: {
  book: Playbook;
  existing?: Schedule;
  onSave: (spec: ScheduleSpec, parameters: Parameters) => void;
  busy: boolean;
}) {
  const [spec, setSpec] = useState<ScheduleSpec>(
    existing?.specification ?? {
      cadence: "daily",
      timezone: Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC",
      startsLocal: "",
      missed: "skip",
      intervalMinutes: 15,
    },
  );
  const [parameters, setParameters] = useState<Parameters>(
    existing?.parameters ??
      Object.fromEntries(
        book.definition.parameters
          .filter((p) => p.kind === "boolean")
          .map((p) => [p.name, false]),
      ),
  );
  return (
    <form
      className="grid gap-3 p-4"
      onSubmit={(event) => {
        event.preventDefault();
        onSave(spec, parameters);
      }}
    >
      <p className="text-workspace-secondary">
        {book.definition.name} · version {book.version}
      </p>
      <OptionField
        label="Repeat"
        value={spec.cadence}
        choices={[
          "once",
          "hourly",
          "daily",
          "weekly",
          "monthly",
          "interval",
        ].map((cadence) => [cadence, cadence])}
        onChange={(cadence) =>
          setSpec({ ...spec, cadence: cadence as Cadence })
        }
      />
      <Field label="Time zone (IANA)">
        <input
          required
          className={fieldControl}
          value={spec.timezone}
          onChange={(event) =>
            setSpec({ ...spec, timezone: event.target.value })
          }
        />
      </Field>
      <Field label="First execution (local time)">
        <input
          required
          type="datetime-local"
          className={fieldControl}
          value={spec.startsLocal}
          onChange={(event) =>
            setSpec({ ...spec, startsLocal: event.target.value })
          }
        />
      </Field>
      {spec.cadence === "interval" && (
        <Field label="Minutes between runs">
          <input
            required
            type="number"
            min={1}
            max={10080}
            className={fieldControl}
            value={spec.intervalMinutes}
            onChange={(event) =>
              setSpec({ ...spec, intervalMinutes: event.target.valueAsNumber })
            }
          />
        </Field>
      )}
      <OptionField
        label="Missed runs"
        value={spec.missed}
        choices={[
          ["skip", "Skip"],
          ["latest", "Run the latest missed occurrence once"],
          ["manual", "Request manual review"],
        ]}
        onChange={(missed) =>
          setSpec({ ...spec, missed: missed as ScheduleSpec["missed"] })
        }
      />
      <ParameterFields
        book={book}
        parameters={parameters}
        onChange={setParameters}
      />
      <p className="text-xs text-workspace-secondary">
        Schedules run while RowBeacon is active. Review the existing database
        workload before enabling frequent checks.
      </p>
      <button type="submit" className={primaryButton} disabled={busy}>
        Save and enable schedule
      </button>
    </form>
  );
}

export function IncidentForm({
  incident,
  onSave,
  busy,
}: {
  incident: Incident;
  onSave: (status: IncidentStatus, severity: Severity, note: string) => void;
  busy: boolean;
}) {
  const [status, setStatus] = useState(incident.status);
  const [severity, setSeverity] = useState(incident.severity);
  const [note, setNote] = useState(incident.note);
  return (
    <form
      className="grid gap-3 p-4"
      onSubmit={(event) => {
        event.preventDefault();
        onSave(status, severity, note);
      }}
    >
      <OptionField
        label="Incident status"
        value={status}
        choices={[
          "new",
          "acknowledged",
          "investigating",
          "resolved",
          "dismissed",
        ].map((value) => [value, value])}
        onChange={(value) => setStatus(value as IncidentStatus)}
      />
      <OptionField
        label="Severity"
        value={severity}
        choices={severities.map((value) => [value, value])}
        onChange={(value) => setSeverity(value as Severity)}
      />
      <Field label="Review or resolution note">
        <textarea
          maxLength={1000}
          rows={3}
          value={note}
          onChange={(event) => setNote(event.target.value)}
          className={`h-auto! py-2 ${fieldControl}`}
        />
      </Field>
      <button type="submit" disabled={busy} className={primaryButton}>
        Save incident
      </button>
    </form>
  );
}

export function RunForm({
  book,
  onRun,
  busy,
  step,
}: {
  book: Playbook;
  onRun: (parameters: Parameters) => void;
  step?: string;
  busy: boolean;
}) {
  const [parameters, setParameters] = useState<Parameters>(
    Object.fromEntries(
      book.definition.parameters
        .filter((p) => p.kind === "boolean")
        .map((p) => [p.name, false]),
    ),
  );
  return (
    <form
      className="grid gap-3 p-4"
      onSubmit={(event) => {
        event.preventDefault();
        onRun(parameters);
      }}
    >
      <p>
        {step
          ? `Run step ${step} independently from approved version ${book.version}.`
          : `Run version ${book.version} using the approved read-only connection.`}
      </p>
      <ParameterFields
        book={book}
        parameters={parameters}
        onChange={setParameters}
      />
      <button type="submit" disabled={busy} className={primaryButton}>
        <Play size={14} /> {step ? "Run approved step" : "Run playbook"}
      </button>
    </form>
  );
}

export function ProposalForm({
  onProposal,
  busy,
  incident,
}: {
  onProposal: (input: Parameters) => void;
  busy: boolean;
  incident?: Incident;
}) {
  const { profiles } = useDatabaseWorkspace();
  const [providers, setProviders] = useState<Configuration[]>([]);
  const [connection, setConnection] = useState("");
  const [provider, setProvider] = useState("");
  const [model, setModel] = useState("");
  const [description, setDescription] = useState("");
  const [error, setError] = useState("");
  useEffect(() => {
    let live = true;
    void ai.configurations().then(
      (values) => {
        if (live) setProviders(values.filter((entry) => entry.enabled));
      },
      (error) => {
        if (live)
          setError(operationMessage(error, "Could not load providers."));
      },
    );
    return () => {
      live = false;
    };
  }, []);
  const selected = providers.find(({ id }) => id === provider);
  return (
    <form
      className="grid gap-3 p-4"
      onSubmit={(event) => {
        event.preventDefault();
        if (selected)
          onProposal({
            connectionId: connection,
            incidentId: incident?.id ?? "",
            providerId: selected.id,
            consentRevision: selected.revision,
            model,
            description,
          });
      }}
    >
      {error && <Feedback message={error} error />}
      {!incident && (
        <OptionField
          label="Read-only connection"
          value={connection}
          choices={[
            ["", "Choose…"],
            ...profiles
              .filter((profile) => profile.config.readOnly)
              .map((profile): [string, string] => [profile.id, profile.name]),
          ]}
          onChange={setConnection}
        />
      )}
      <OptionField
        label="Provider"
        value={provider}
        choices={[
          ["", "Choose…"],
          ...providers.map((entry): [string, string] => [
            entry.id,
            entry.label,
          ]),
        ]}
        onChange={(id) => {
          setProvider(id);
          setModel(
            providers.find((entry) => entry.id === id)?.defaultModel ?? "",
          );
        }}
      />
      <Field label="Model ID">
        <input
          className={fieldControl}
          required
          value={model}
          onChange={(event) => setModel(event.target.value)}
        />
      </Field>
      {!incident && (
        <Field label="What should this playbook do?">
          <textarea
            rows={4}
            required
            maxLength={1800}
            className={`h-auto! py-2 ${fieldControl}`}
            value={description}
            onChange={(event) => setDescription(event.target.value)}
          />
        </Field>
      )}
      {selected && (
        <p className="break-all text-xs text-workspace-secondary">
          Sending uses {selected.endpoint}.{" "}
          {incident
            ? "The provider receives aggregate verification counts and the outcome."
            : "The provider receives your description and enabled rule names and identifiers."}
        </p>
      )}
      <button
        type="submit"
        className={primaryButton}
        disabled={busy || !selected || (!incident && !connection)}
      >
        {incident ? "Send and explain incident" : "Send and draft playbook"}
      </button>
    </form>
  );
}
