import { useEffect, useState } from "react";
import { secondaryButton } from "../../components/ui/WorkspaceButtons";
import {
  Feedback,
  fieldControl,
  primaryButton,
  WorkspaceDialog,
  WorkspaceSelect,
} from "../../components/ui/WorkspaceControls";
import { operationMessage } from "../database/service";
import { FindingEvidenceLinks } from "../evidence/FindingEvidenceLinks";
import {
  investigations,
  label,
  recordLabel,
  type Entry,
  type EntryBody,
  type Investigation,
  type RecordRef,
} from "./service";

export function InvestigationEntries({
  item,
  kind,
  openRecord,
}: {
  item: Investigation;
  kind: "note" | "finding" | "bookmark" | "activity";
  openRecord: (record: RecordRef) => void;
}) {
  const [entries, setEntries] = useState<Entry[]>([]);
  const [references, setReferences] = useState<Entry[]>([]);
  const [offset, setOffset] = useState(0);
  const [version, setVersion] = useState(0);
  const [editing, setEditing] = useState<Entry | "new">();
  const [deleting, setDeleting] = useState<Entry>();
  const [error, setError] = useState<string>();
  const [busy, setBusy] = useState(false);
  const writable = item.status !== "archived";

  useEffect(() => {
    let live = true;
    void investigations.entries(item.id, kind, offset).then(
      (result) => {
        if (live) setEntries(result);
      },
      (failure) => {
        if (live)
          setError(
            operationMessage(failure, "Could not load investigation entries."),
          );
      },
    );
    if (kind === "finding") {
      void Promise.all([
        investigations.entries(item.id, "note"),
        investigations.entries(item.id, "query"),
        investigations.entries(item.id, "bookmark"),
      ]).then(
        (groups) => {
          if (live) setReferences(groups.flat());
        },
        (failure) => {
          if (live)
            setError(
              operationMessage(
                failure,
                "Could not load supporting references.",
              ),
            );
        },
      );
    }
    return () => {
      live = false;
    };
  }, [item.id, kind, offset, version]);

  const editingEntry = editing && editing !== "new" ? editing : undefined;
  const body = editingEntry?.body;
  const finding = body?.kind === "finding" ? body : undefined;

  async function save(next: EntryBody, verify = false) {
    setBusy(true);
    setError(undefined);
    try {
      await investigations.saveEntry(item.id, next, editingEntry?.id, verify);
      setEditing(undefined);
      setVersion((value) => value + 1);
    } catch (failure) {
      setError(
        operationMessage(failure, "Could not save the investigation entry."),
      );
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="grid gap-3">
      {error && <Feedback message={error} error />}
      {writable && (kind === "note" || kind === "finding") && (
        <button
          type="button"
          onClick={() => setEditing("new")}
          className={`w-fit ${primaryButton}`}
        >
          {kind === "note" ? "Add note" : "Create finding"}
        </button>
      )}
      {entries.length === 0 && (
        <p className="text-sm text-workspace-secondary">
          No {kind === "activity" ? "activity" : `${kind}s`} here yet.
        </p>
      )}
      {entries.map((entry) => (
        <article
          key={entry.id}
          className="grid gap-2 rounded-xl border border-workspace-border bg-workspace-card p-3"
        >
          <p className="text-xs text-workspace-secondary">
            {new Date(entry.createdAt).toLocaleString()}
          </p>
          {entry.body.kind === "finding" && (
            <>
              <strong>{entry.body.title}</strong>
              <p className="text-xs capitalize text-workspace-secondary">
                {label(entry.body.status)} · {entry.body.severity}
              </p>
              <p className="whitespace-pre-wrap break-words text-sm">
                {entry.body.description}
              </p>
              <div className="grid gap-1 text-xs">
                {entry.body.references.map((id) => {
                  const reference = references.find((item) => item.id === id);
                  return reference?.body.kind === "bookmark" ? (
                    <button
                      type="button"
                      className={`w-fit ${secondaryButton}`}
                      key={id}
                      onClick={() => {
                        if (reference.body.kind === "bookmark")
                          openRecord(reference.body.record);
                      }}
                    >
                      {referenceLabel(reference)}
                    </button>
                  ) : (
                    <details key={id}>
                      <summary>
                        {reference ? referenceLabel(reference) : id}
                      </summary>
                      {reference?.body.kind === "note" && (
                        <p className="whitespace-pre-wrap">
                          {reference.body.text}
                        </p>
                      )}
                      {reference?.body.kind === "query" && (
                        <pre className="whitespace-pre-wrap">
                          {reference.body.sql}
                        </pre>
                      )}
                    </details>
                  );
                })}
              </div>
              <FindingEvidenceLinks
                investigationId={item.id}
                findingId={entry.id}
                writable={writable}
              />
            </>
          )}
          {entry.body.kind === "note" && (
            <p className="whitespace-pre-wrap break-words text-sm">
              {entry.body.text}
            </p>
          )}
          {entry.body.kind === "activity" && (
            <p className="text-sm">{entry.body.message}</p>
          )}
          {entry.body.kind === "bookmark" && (
            <>
              <strong>{recordLabel(entry.body.record)}</strong>
              <span className="text-xs text-workspace-secondary">
                Live reference · {entry.body.record.database}
              </span>
              {entry.body.notes && (
                <p className="whitespace-pre-wrap text-sm">
                  {entry.body.notes}
                </p>
              )}
              <button
                type="button"
                className={`w-fit ${secondaryButton}`}
                onClick={() => {
                  if (entry.body.kind === "bookmark")
                    openRecord(entry.body.record);
                }}
              >
                Inspect current record
              </button>
            </>
          )}
          {entry.body.kind === "query_bookmark" && (
            <p className="text-sm">
              {entry.body.name} · Execution reference · {entry.body.executionId}
            </p>
          )}
          {writable && kind !== "activity" && (
            <div className="flex gap-2">
              <button
                type="button"
                className={secondaryButton}
                disabled={entry.body.kind === "query_bookmark"}
                onClick={() => setEditing(entry)}
              >
                Edit
              </button>
              <button
                type="button"
                className={secondaryButton}
                onClick={() => setDeleting(entry)}
              >
                Delete
              </button>
            </div>
          )}
        </article>
      ))}
      <div className="flex gap-2">
        <button
          type="button"
          className={secondaryButton}
          disabled={!offset}
          onClick={() => setOffset(offset - 100)}
        >
          Previous
        </button>
        <button
          type="button"
          className={secondaryButton}
          disabled={entries.length !== 100}
          onClick={() => setOffset(offset + 100)}
        >
          Next
        </button>
      </div>
      {editing && (
        <WorkspaceDialog
          title={editing === "new" ? `Add ${kind}` : `Edit ${kind}`}
          close={() => !busy && setEditing(undefined)}
          busy={busy}
        >
          <form
            className="grid gap-3 p-4"
            onSubmit={(event) => {
              event.preventDefault();
              const fields = new FormData(event.currentTarget);
              const value = (name: string) => String(fields.get(name) ?? "");
              if (kind === "note") void save({ kind, text: value("text") });
              if (kind === "bookmark" && body?.kind === "bookmark")
                void save({ ...body, notes: value("text") });
              if (kind === "finding") {
                const verify =
                  (event.nativeEvent as SubmitEvent).submitter?.getAttribute(
                    "value",
                  ) === "verify";
                void save(
                  {
                    kind,
                    title: value("title"),
                    description: value("text"),
                    severity: value("severity"),
                    status: verify ? "verified" : value("status"),
                    references: fields.getAll("references").map(String),
                  },
                  verify,
                );
              }
            }}
          >
            {error && <Feedback message={error} error />}
            {kind === "finding" && (
              <>
                <label className="grid gap-1 text-xs">
                  Title
                  <input
                    autoFocus
                    required
                    name="title"
                    maxLength={160}
                    defaultValue={finding?.title}
                    className={fieldControl}
                  />
                </label>
                <label className="grid gap-1 text-xs">
                  Severity
                  <WorkspaceSelect
                    name="severity"
                    defaultValue={finding?.severity ?? "informational"}
                  >
                    {["informational", "low", "medium", "high", "critical"].map(
                      (value) => (
                        <option key={value}>{value}</option>
                      ),
                    )}
                  </WorkspaceSelect>
                </label>
                <label className="grid gap-1 text-xs">
                  Review status
                  <WorkspaceSelect
                    name="status"
                    defaultValue={
                      finding?.status === "verified"
                        ? "under_review"
                        : (finding?.status ?? "observation")
                    }
                  >
                    {["observation", "under_review", "rejected"].map(
                      (value) => (
                        <option value={value} key={value}>
                          {label(value)}
                        </option>
                      ),
                    )}
                  </WorkspaceSelect>
                </label>
                <fieldset className="grid max-h-40 gap-1 overflow-auto text-xs">
                  <legend>Supporting references</legend>
                  {references.map((item) => (
                    <label key={item.id} className="workspace-choice">
                      <input
                        type="checkbox"
                        name="references"
                        value={item.id}
                        defaultChecked={finding?.references.includes(item.id)}
                      />
                      {referenceLabel(item)}
                    </label>
                  ))}
                </fieldset>
              </>
            )}
            <label className="grid gap-1 text-xs">
              {kind === "finding" ? "Description" : "Notes"}
              <textarea
                name="text"
                maxLength={8000}
                rows={5}
                required={kind === "note"}
                autoFocus={kind !== "finding"}
                defaultValue={
                  body?.kind === "note"
                    ? body.text
                    : body?.kind === "bookmark"
                      ? body.notes
                      : finding?.description
                }
                className={`min-h-24 ${fieldControl}`}
              />
            </label>
            <div className="flex justify-end gap-2">
              <button type="submit" className={primaryButton} disabled={busy}>
                Save
              </button>
              {kind === "finding" && (
                <button
                  type="submit"
                  value="verify"
                  className={secondaryButton}
                  disabled={busy}
                >
                  Verify with selected evidence
                </button>
              )}
            </div>
          </form>
        </WorkspaceDialog>
      )}
      {deleting && (
        <WorkspaceDialog
          title={`Delete ${kind}?`}
          close={() => !busy && setDeleting(undefined)}
          busy={busy}
        >
          <div className="flex justify-end p-4">
            <button
              type="button"
              disabled={busy}
              className={secondaryButton}
              onClick={() => {
                setBusy(true);
                setError(undefined);
                void investigations
                  .deleteEntry(item.id, deleting.id)
                  .then(
                    () => {
                      setDeleting(undefined);
                      setVersion((value) => value + 1);
                    },
                    (failure) => {
                      setDeleting(undefined);
                      setError(
                        operationMessage(
                          failure,
                          "Could not delete the entry.",
                        ),
                      );
                    },
                  )
                  .finally(() => setBusy(false));
              }}
            >
              Delete entry
            </button>
          </div>
        </WorkspaceDialog>
      )}
    </section>
  );
}

function referenceLabel(entry: Entry) {
  switch (entry.body.kind) {
    case "note":
      return `Note · ${entry.body.text.slice(0, 60)}`;
    case "bookmark":
      return recordLabel(entry.body.record);
    case "query_bookmark":
      return entry.body.name;
    case "query":
      return `${entry.body.name} · ${entry.body.status}`;
    default:
      return entry.id;
  }
}
