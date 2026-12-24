import { useEffect, useRef, useState } from "react";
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
  snapshotLabel,
  snapshots,
  type DatasetDifference,
  type SnapshotData,
  type SnapshotSummary,
} from "./service";

export function Snapshots({ investigationId }: { investigationId?: string }) {
  const { profiles, sessions, refresh, engineCapabilities } =
    useDatabaseWorkspace();
  const [items, setItems] = useState<SnapshotSummary[]>([]);
  const [version, update] = useState(0);
  const [error, setError] = useState<string>();
  const [capture, setCapture] = useState(false);
  const [busy, setBusy] = useState(false);
  const [profile, chooseProfile] = useState("");
  const [database, setDatabase] = useState("");
  const [baseline, setBaseline] = useState("");
  const [followup, setFollowup] = useState("");
  const [difference, setDifference] = useState<DatasetDifference>();
  const comparisonRequest = useRef(0);
  const inspectionRequest = useRef(0);
  const [view, setView] = useState<{
    item: SnapshotSummary;
    data: SnapshotData;
  }>();
  const [deleting, remove] = useState<SnapshotSummary>();
  const available = profiles.filter(
    ({ config }) =>
      config.readOnly &&
      engineCapabilities(config.engine)?.supportsVerification,
  );
  function failure(error: unknown) {
    setError(
      operationMessage(error, "Could not complete the snapshot operation."),
    );
  }

  useEffect(() => {
    let live = true;
    void snapshots.list(investigationId).then(
      (result) => {
        if (live) setItems(result);
      },
      (error) => {
        if (live)
          setError(operationMessage(error, "Could not load snapshots."));
      },
    );
    return () => {
      live = false;
    };
  }, [investigationId, version]);

  return (
    <section className="grid gap-3">
      {error && <Feedback message={error} error />}
      <p className="text-xs text-workspace-secondary">
        Snapshots store up to 100 rows and only the columns you select. Two
        captures can observe different points in time.
      </p>
      <div className="flex flex-wrap items-center gap-3">
        <button
          type="button"
          className={primaryButton}
          onClick={() => {
            setError(undefined);
            setCapture(true);
          }}
        >
          Capture snapshot
        </button>
        <span className="text-xs text-workspace-secondary">
          {items
            .reduce((total, item) => total + item.bytes, 0)
            .toLocaleString()}{" "}
          bytes shown
        </span>
      </div>
      {items.map((item) => (
        <article
          key={item.id}
          className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-workspace-border bg-workspace-card p-3"
        >
          <div>
            <h3 className="font-semibold">{item.source.name}</h3>
            <p className="text-xs text-workspace-secondary">
              {item.source.database} · {item.source.schema}.{item.source.table}{" "}
              · {new Date(item.capturedAt).toLocaleString()}
            </p>
          </div>
          <div className="flex gap-2">
            <button
              type="button"
              className={secondaryButton}
              onClick={() => {
                const requestId = ++inspectionRequest.current;
                void snapshots.data(item.id).then(
                  (data) => {
                    if (inspectionRequest.current === requestId)
                      setView({ item, data });
                  },
                  (error) => {
                    if (inspectionRequest.current === requestId) failure(error);
                  },
                );
              }}
            >
              Inspect
            </button>
            <button
              type="button"
              className={secondaryButton}
              onClick={() => remove(item)}
            >
              Delete
            </button>
          </div>
        </article>
      ))}
      <div className="grid gap-2 sm:grid-cols-2">
        <Field label="Baseline snapshot">
          <WorkspaceSelect
            value={baseline}
            onChange={(event) => {
              comparisonRequest.current += 1;
              setBaseline(event.target.value);
              setDifference(undefined);
            }}
          >
            <option value="">Choose a snapshot</option>
            {items.map((item) => (
              <option value={item.id} key={item.id}>
                {snapshotLabel(
                  item,
                  profiles.find(
                    (profile) => profile.id === item.source.connectionId,
                  )?.name,
                )}
              </option>
            ))}
          </WorkspaceSelect>
        </Field>
        <Field label="Follow-up snapshot">
          <WorkspaceSelect
            value={followup}
            onChange={(event) => {
              comparisonRequest.current += 1;
              setFollowup(event.target.value);
              setDifference(undefined);
            }}
          >
            <option value="">Choose a snapshot</option>
            {items
              .filter((item) => item.id !== baseline)
              .map((item) => (
                <option value={item.id} key={item.id}>
                  {snapshotLabel(
                    item,
                    profiles.find(
                      (profile) => profile.id === item.source.connectionId,
                    )?.name,
                  )}
                </option>
              ))}
          </WorkspaceSelect>
        </Field>
      </div>
      <button
        type="button"
        disabled={!baseline || !followup || baseline === followup}
        className={`w-fit ${secondaryButton}`}
        onClick={() => {
          const requestId = ++comparisonRequest.current;
          setError(undefined);
          setDifference(undefined);
          void snapshots.compare(baseline, followup).then(
            (result) => {
              if (comparisonRequest.current === requestId)
                setDifference(result);
            },
            (error) => {
              if (comparisonRequest.current === requestId) failure(error);
            },
          );
        }}
      >
        Compare snapshots
      </button>
      {difference && (
        <div className="grid gap-2 rounded-xl border border-workspace-border p-3 text-sm">
          <p>
            {difference.added.length} added · {difference.missing.length}{" "}
            missing · {difference.changed.length} changed ·{" "}
            {difference.unchanged} unchanged
          </p>
          {difference.added.length > 0 && (
            <p className="break-words">
              Added keys {difference.added.join(", ")}
            </p>
          )}
          {difference.missing.length > 0 && (
            <p className="break-words">
              Missing keys {difference.missing.join(", ")}
            </p>
          )}
          <ul>
            {difference.changed.map((item) => (
              <li key={item.key}>
                {item.key} · {item.columns.join(", ")}
              </li>
            ))}
          </ul>
        </div>
      )}
      {capture && (
        <WorkspaceDialog
          title="Capture a local snapshot"
          close={() => !busy && setCapture(false)}
          busy={busy}
        >
          <form
            className="grid gap-3 p-4"
            onSubmit={(event) => {
              event.preventDefault();
              const fields = new FormData(event.currentTarget);
              if (fields.get("confirmed") !== "on" || !profile) return;
              const value = (name: string) =>
                String(fields.get(name) ?? "").trim();
              setBusy(true);
              setError(undefined);
              const action = async () => {
                if (
                  !sessions.some(({ connectionId }) => connectionId === profile)
                ) {
                  await databaseService.open(profile);
                  await refresh();
                }
                await snapshots.capture(
                  {
                    name: value("name"),
                    connectionId: profile,
                    database,
                    schema: value("schema"),
                    table: value("table"),
                    keyColumn: value("key"),
                    keyFilter: fields.has("filterByKey")
                      ? String(fields.get("keyFilter") ?? "")
                      : undefined,
                    columns: value("columns")
                      .split(",")
                      .map((column) => column.trim())
                      .filter(Boolean),
                  },
                  investigationId,
                );
              };
              void action()
                .then(() => {
                  setCapture(false);
                  update((value) => value + 1);
                }, failure)
                .finally(() => setBusy(false));
            }}
          >
            {error && <Feedback message={error} error />}
            <Field label="Name">
              <input
                required
                maxLength={120}
                className={fieldControl}
                name="name"
              />
            </Field>
            <Field label="Read-only connection">
              <WorkspaceSelect
                value={profile}
                onChange={(event) => {
                  chooseProfile(event.target.value);
                  setDatabase(
                    available.find(({ id }) => id === event.target.value)
                      ?.config.database ?? "",
                  );
                }}
              >
                <option value="">Choose profile</option>
                {available.map(({ id, name }) => (
                  <option key={id} value={id}>
                    {name}
                  </option>
                ))}
              </WorkspaceSelect>
            </Field>
            <div className="grid gap-2 sm:grid-cols-3">
              <Field label="Database">
                <input
                  required
                  value={database}
                  onChange={(event) => setDatabase(event.target.value)}
                  className={fieldControl}
                />
              </Field>
              <Field label="Schema">
                <input
                  required
                  name="schema"
                  defaultValue="public"
                  className={fieldControl}
                />
              </Field>
              <Field label="Table">
                <input required name="table" className={fieldControl} />
              </Field>
            </div>
            <Field label="Primary or unique key">
              <input required name="key" className={fieldControl} />
            </Field>
            <label className="workspace-choice">
              <input type="checkbox" name="filterByKey" />
              Capture only the specified record key
            </label>
            <Field label="Exact record key">
              <input
                name="keyFilter"
                maxLength={1024}
                className={fieldControl}
              />
            </Field>
            <Field label="Included columns, separated by commas">
              <input
                required
                name="columns"
                placeholder="Choose up to six columns"
                className={fieldControl}
              />
            </Field>
            <label className="workspace-choice">
              <input type="checkbox" name="confirmed" required />
              Store these selected values and their record keys on this device.
            </label>
            <button
              type="submit"
              disabled={busy || !profile}
              className={`w-fit ${primaryButton}`}
            >
              Capture
            </button>
          </form>
        </WorkspaceDialog>
      )}
      {view && (
        <WorkspaceDialog
          title={view.item.source.name}
          close={() => {
            inspectionRequest.current += 1;
            setView(undefined);
          }}
        >
          <div className="grid gap-2 p-4">
            <p className="text-sm">
              {view.data.rows.length} stored rows
              {view.data.truncated && " · Incomplete capture"}
            </p>
            <div className="overflow-auto">
              <table className="w-full text-left text-xs">
                <thead>
                  <tr>
                    {[
                      view.item.source.keyColumn,
                      ...view.item.source.columns,
                    ].map((name) => (
                      <th scope="col" key={name} className="p-2">
                        {name}
                      </th>
                    ))}
                  </tr>
                </thead>
                <tbody>
                  {view.data.rows.map((row, index) => (
                    <tr key={index}>
                      {row.map((cell, col) => (
                        <td
                          className="max-w-52 break-words border-t border-workspace-border p-2"
                          key={col}
                        >
                          {cell ?? "NULL"}
                        </td>
                      ))}
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </div>
        </WorkspaceDialog>
      )}
      {deleting && (
        <WorkspaceDialog
          title="Delete snapshot?"
          close={() => remove(undefined)}
        >
          <div className="flex justify-end p-4">
            <button
              type="button"
              className={primaryButton}
              onClick={() => {
                comparisonRequest.current += 1;
                inspectionRequest.current += 1;
                void snapshots.remove(deleting.id).then(
                  () => {
                    if (baseline === deleting.id) setBaseline("");
                    if (followup === deleting.id) setFollowup("");
                    setDifference(undefined);
                    remove(undefined);
                    update((value) => value + 1);
                  },
                  (error) => {
                    remove(undefined);
                    failure(error);
                  },
                );
              }}
            >
              Delete snapshot
            </button>
          </div>
        </WorkspaceDialog>
      )}
    </section>
  );
}
