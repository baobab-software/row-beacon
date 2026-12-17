import { useEffect, useMemo, useState } from "react";
import { secondaryButton } from "../../components/ui/WorkspaceButtons";
import {
  Feedback,
  fieldControl,
  primaryButton,
  WorkspaceDialog,
  WorkspaceSelect,
} from "../../components/ui/WorkspaceControls";
import { operationMessage } from "../database/service";
import {
  investigations,
  label,
  type Entry,
  type Investigation,
} from "../investigations/service";
import {
  evidence,
  evidenceLabel,
  formatBytes,
  integrityStatuses,
  sensitivities,
  sensitivityLabel,
  type EvidenceDetail,
  type RedactionPreview,
  type RedactionSpec,
  type Sensitivity,
} from "./service";

function splitList(value: string) {
  return value
    .split(",")
    .map((item) => item.trim())
    .filter(Boolean);
}

function parseReplacements(value: string) {
  return value
    .split("\n")
    .map((line) => line.trim())
    .filter(Boolean)
    .map((line) => {
      const index = line.indexOf("=>");
      if (index < 0) return { find: line, replace: "[REDACTED]" };
      return {
        find: line.slice(0, index).trim(),
        replace: line.slice(index + 2).trim(),
      };
    })
    .filter((replacement) => replacement.find.length > 0);
}

export function EvidenceDetailView({
  id,
  onBack,
  onOpen,
}: {
  id: string;
  onBack: () => void;
  onOpen: (id: string) => void;
}) {
  const [detail, setDetail] = useState<EvidenceDetail>();
  const [version, refresh] = useState(0);
  const [error, setError] = useState<string>();
  const [notice, setNotice] = useState<string>();
  const [busy, setBusy] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [cases, setCases] = useState<Investigation[]>([]);
  const [caseId, setCaseId] = useState("");
  const [findings, setFindings] = useState<Entry[]>([]);
  const [findingId, setFindingId] = useState("");
  const [redactOpen, setRedactOpen] = useState(false);
  const [removeColumns, setRemoveColumns] = useState("");
  const [maskColumns, setMaskColumns] = useState("");
  const [excludeRows, setExcludeRows] = useState("");
  const [replacements, setReplacements] = useState("");
  const [preview, setPreview] = useState<RedactionPreview>();
  const [copyTitle, setCopyTitle] = useState("");
  const [copyDescription, setCopyDescription] = useState("");
  const [copySensitivity, setCopySensitivity] =
    useState<Sensitivity>("confidential");

  useEffect(() => {
    let live = true;
    void evidence.detail(id).then(
      (result) => {
        if (live) setDetail(result);
      },
      (failure) => {
        if (live)
          setError(
            operationMessage(failure, "Could not load the evidence item."),
          );
      },
    );
    void investigations.listAll().then(
      (result) => {
        if (live) setCases(result);
      },
      () => undefined,
    );
    return () => {
      live = false;
    };
  }, [id, version]);

  useEffect(() => {
    let live = true;
    if (!caseId) {
      setFindings([]);
      return;
    }
    void investigations.entries(caseId, "finding", 0).then(
      (result) => {
        if (live) setFindings(result);
      },
      () => {
        if (live) setFindings([]);
      },
    );
    return () => {
      live = false;
    };
  }, [caseId]);

  const spec = useMemo<RedactionSpec>(
    () => ({
      removeColumns: splitList(removeColumns),
      maskColumns: splitList(maskColumns),
      excludeRows: splitList(excludeRows)
        .map((value) => Number(value))
        .filter((value) => Number.isInteger(value) && value >= 0),
      replaceText: parseReplacements(replacements),
    }),
    [removeColumns, maskColumns, excludeRows, replacements],
  );

  async function action(work: () => Promise<void>, success?: string) {
    setBusy(true);
    setError(undefined);
    setNotice(undefined);
    try {
      await work();
      if (success) setNotice(success);
      refresh((value) => value + 1);
    } catch (failure) {
      setError(
        operationMessage(
          failure,
          "The evidence action could not be completed.",
        ),
      );
    } finally {
      setBusy(false);
    }
  }

  if (!detail) {
    return (
      <section className="grid gap-3">
        <button
          type="button"
          className={`w-fit ${secondaryButton}`}
          onClick={onBack}
        >
          Back to evidence library
        </button>
        {error && <Feedback message={error} error />}
        {!error && (
          <p className="text-sm text-workspace-secondary">Loading evidence…</p>
        )}
      </section>
    );
  }

  const item = detail.item;
  const structured =
    item.evidenceType !== "attachment" &&
    detail.integrity.status === "verified";
  const findingTitle = (entryId: string | null) => {
    if (!entryId) return "Investigation-level reference";
    const match = findings.find((entry) => entry.id === entryId);
    return match?.body.kind === "finding" ? match.body.title : entryId;
  };

  return (
    <section className="grid min-w-0 gap-4">
      <header className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <button
            type="button"
            className={`mb-2 ${secondaryButton}`}
            onClick={onBack}
          >
            ← Evidence library
          </button>
          <p className="text-xs font-semibold tracking-wide text-workspace-emerald">
            {item.reference} · {evidenceLabel(item.evidenceType)}
          </p>
          <h1 className="text-2xl font-semibold tracking-tight">
            {item.title}
          </h1>
          {item.description && (
            <p className="mt-1 whitespace-pre-wrap text-sm text-workspace-secondary">
              {item.description}
            </p>
          )}
        </div>
        <div className="flex flex-wrap gap-2">
          <button
            type="button"
            className={secondaryButton}
            disabled={busy}
            onClick={() =>
              void action(async () => {
                const report = await evidence.verify(id);
                setNotice(
                  `Integrity check: ${integrityStatuses.includes(report.status) ? evidenceLabel(report.status) : report.status}.`,
                );
              })
            }
          >
            Verify integrity
          </button>
          {structured && (
            <button
              type="button"
              className={primaryButton}
              onClick={() => setRedactOpen(true)}
            >
              Create redacted copy
            </button>
          )}
          <button
            type="button"
            className={secondaryButton}
            onClick={() => setDeleting(true)}
          >
            Delete
          </button>
        </div>
      </header>
      {error && <Feedback message={error} error />}
      {notice && <Feedback message={notice} />}

      <div className="grid gap-3 lg:grid-cols-2">
        <article className="grid gap-2 rounded-xl border border-workspace-border bg-workspace-card p-4 text-xs">
          <h2 className="text-sm font-semibold">Integrity and provenance</h2>
          <dl className="grid grid-cols-[max-content_1fr] gap-x-3 gap-y-1.5">
            <dt className="text-workspace-secondary">Integrity status</dt>
            <dd className="font-semibold capitalize">
              {evidenceLabel(detail.integrity.status)}
            </dd>
            <dt className="text-workspace-secondary">SHA-256</dt>
            <dd className="break-all font-mono">{item.contentHash}</dd>
            <dt className="text-workspace-secondary">Stored size</dt>
            <dd>{formatBytes(item.contentSize)}</dd>
            <dt className="text-workspace-secondary">Captured</dt>
            <dd>{new Date(item.capturedAt).toLocaleString()}</dd>
            <dt className="text-workspace-secondary">Last checked</dt>
            <dd>
              {item.lastCheckedAt
                ? new Date(item.lastCheckedAt).toLocaleString()
                : "Never"}
            </dd>
            <dt className="text-workspace-secondary">Sensitivity</dt>
            <dd>{sensitivityLabel(item.sensitivity)}</dd>
            <dt className="text-workspace-secondary">Redaction</dt>
            <dd>{evidenceLabel(item.redactionStatus)}</dd>
            <dt className="text-workspace-secondary">Records</dt>
            <dd>{item.recordCount}</dd>
            <dt className="text-workspace-secondary">Provenance</dt>
            <dd>{evidenceLabel(item.provenanceKind)}</dd>
            {item.sourceObject && (
              <>
                <dt className="text-workspace-secondary">Source object</dt>
                <dd className="break-all">
                  {[item.sourceDatabase, item.sourceSchema, item.sourceObject]
                    .filter(Boolean)
                    .join(".")}
                </dd>
              </>
            )}
            <dt className="text-workspace-secondary">Format version</dt>
            <dd>
              {item.formatVersion} · RowBeacon {item.applicationVersion}
            </dd>
            {item.derivedFrom && (
              <>
                <dt className="text-workspace-secondary">Derived from</dt>
                <dd>
                  <button
                    type="button"
                    className="text-workspace-emerald hover:underline"
                    onClick={() => onOpen(item.derivedFrom!)}
                  >
                    View source evidence
                  </button>
                </dd>
              </>
            )}
          </dl>
          {detail.integrity.notes && (
            <p className="rounded-lg border border-workspace-border bg-workspace-elevated p-2 text-workspace-secondary">
              {detail.integrity.notes} Integrity checks detect mismatch against
              the recorded digest only; they do not prove authorship, trusted
              time, or a formal chain of custody.
            </p>
          )}
        </article>

        <article className="grid content-start gap-2 rounded-xl border border-workspace-border bg-workspace-card p-4 text-xs">
          <h2 className="text-sm font-semibold">Linked findings</h2>
          {detail.references.length === 0 && (
            <p className="text-workspace-secondary">
              Not linked to a finding yet.
            </p>
          )}
          {detail.references.map((reference) => (
            <div
              key={reference.id}
              className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-workspace-border p-2"
            >
              <span>
                {reference.relation} · {findingTitle(reference.findingId)}
              </span>
              {reference.findingId && (
                <button
                  type="button"
                  className={secondaryButton}
                  disabled={busy}
                  onClick={() =>
                    void action(() =>
                      evidence.unlinkFinding(
                        item.id,
                        reference.investigationId,
                        reference.findingId!,
                      ),
                    )
                  }
                >
                  Unlink
                </button>
              )}
            </div>
          ))}
          <div className="mt-2 grid gap-2 sm:grid-cols-2">
            <label className="grid gap-1">
              Investigation
              <WorkspaceSelect
                value={caseId}
                onChange={(event) => {
                  setCaseId(event.target.value);
                  setFindingId("");
                }}
              >
                <option value="">Choose investigation</option>
                {cases
                  .filter((entry) => entry.status !== "archived")
                  .map((entry) => (
                    <option key={entry.id} value={entry.id}>
                      {entry.reference} · {entry.title}
                    </option>
                  ))}
              </WorkspaceSelect>
            </label>
            <label className="grid gap-1">
              Finding
              <WorkspaceSelect
                value={findingId}
                onChange={(event) => setFindingId(event.target.value)}
              >
                <option value="">Choose finding</option>
                {findings.map((entry) => (
                  <option key={entry.id} value={entry.id}>
                    {entry.body.kind === "finding"
                      ? `${entry.body.title} (${label(entry.body.status)})`
                      : entry.id}
                  </option>
                ))}
              </WorkspaceSelect>
            </label>
          </div>
          <button
            type="button"
            className={`w-fit ${secondaryButton}`}
            disabled={busy || !caseId || !findingId}
            onClick={() =>
              void action(
                () => evidence.linkFinding(item.id, caseId, findingId),
                "Linked evidence to the finding.",
              )
            }
          >
            Link to finding
          </button>
          <p className="text-workspace-muted">
            Linking records a reference only. It does not change the finding
            review status.
          </p>
        </article>
      </div>

      {detail.integrity.status !== "verified" && (
        <Feedback
          error
          message={`Preview is unavailable because integrity status is ${evidenceLabel(item.lastIntegrityStatus)}.`}
        />
      )}
      {detail.preview && (
        <article className="grid gap-2 rounded-xl border border-workspace-border bg-workspace-card p-4">
          <h2 className="text-sm font-semibold">
            Preview · {detail.preview.mediaType} ·{" "}
            {formatBytes(detail.preview.byteLength)}
          </h2>
          {detail.preview.json != null ? (
            <pre className="max-h-96 overflow-auto rounded-lg bg-workspace-elevated p-3 text-xs whitespace-pre-wrap break-all">
              {JSON.stringify(detail.preview.json, null, 2)}
            </pre>
          ) : detail.preview.text != null ? (
            <pre className="max-h-96 overflow-auto rounded-lg bg-workspace-elevated p-3 text-xs whitespace-pre-wrap break-all">
              {detail.preview.text}
            </pre>
          ) : (
            <p className="text-xs text-workspace-secondary">
              Binary preview is not available. The managed file is preserved and
              can be included in reports and bundles by reference.
            </p>
          )}
        </article>
      )}

      <article className="grid gap-2 rounded-xl border border-workspace-border bg-workspace-card p-4">
        <h2 className="text-sm font-semibold">Activity history</h2>
        {detail.activity.length === 0 && (
          <p className="text-xs text-workspace-secondary">
            No activity recorded.
          </p>
        )}
        <ol className="grid gap-1.5 text-xs">
          {detail.activity.map((entry) => (
            <li key={entry.eventId} className="flex flex-wrap gap-2">
              <span className="text-workspace-secondary">
                {new Date(entry.occurredAt).toLocaleString()}
              </span>
              <span className="font-semibold">
                {evidenceLabel(entry.eventType)}
              </span>
              <span className="text-workspace-secondary">{entry.actor}</span>
            </li>
          ))}
        </ol>
      </article>

      {redactOpen && (
        <WorkspaceDialog
          title="Create redacted copy"
          description="The original evidence is never modified. A new derived evidence item is created with its own SHA-256 digest."
          close={() => !busy && setRedactOpen(false)}
          busy={busy}
        >
          <form
            className="grid gap-3 p-4 text-xs"
            onSubmit={(event) => {
              event.preventDefault();
              void (async () => {
                setBusy(true);
                setError(undefined);
                try {
                  const created = await evidence.redact({
                    id,
                    spec,
                    title: copyTitle.trim() || `${item.title} (redacted)`,
                    description: copyDescription || item.description,
                    sensitivity: copySensitivity,
                  });
                  setRedactOpen(false);
                  setNotice(`Created redacted copy ${created.reference}.`);
                  onOpen(created.id);
                } catch (failure) {
                  setError(
                    operationMessage(
                      failure,
                      "Could not create the redacted copy.",
                    ),
                  );
                } finally {
                  setBusy(false);
                }
              })();
            }}
          >
            {error && <Feedback message={error} error />}
            <label className="grid gap-1">
              Remove columns (comma-separated names)
              <input
                className={fieldControl}
                value={removeColumns}
                onChange={(event) => setRemoveColumns(event.target.value)}
              />
            </label>
            <label className="grid gap-1">
              Mask columns with [REDACTED] (comma-separated names)
              <input
                className={fieldControl}
                value={maskColumns}
                onChange={(event) => setMaskColumns(event.target.value)}
              />
            </label>
            <label className="grid gap-1">
              Exclude row indexes (comma-separated, zero-based)
              <input
                className={fieldControl}
                value={excludeRows}
                onChange={(event) => setExcludeRows(event.target.value)}
              />
            </label>
            <label className="grid gap-1">
              Text replacements (one per line: find =&gt; replace)
              <textarea
                className={`min-h-16 ${fieldControl}`}
                value={replacements}
                onChange={(event) => setReplacements(event.target.value)}
              />
            </label>
            <div className="flex flex-wrap gap-2">
              <button
                type="button"
                className={secondaryButton}
                disabled={busy}
                onClick={() => {
                  setBusy(true);
                  setError(undefined);
                  void evidence
                    .redactionPreview(id, spec)
                    .then(
                      (result) => setPreview(result),
                      (failure) => {
                        setError(
                          operationMessage(
                            failure,
                            "Could not preview redaction.",
                          ),
                        );
                      },
                    )
                    .finally(() => setBusy(false));
                }}
              >
                Preview redaction
              </button>
            </div>
            {preview && (
              <div className="grid gap-1 rounded-lg border border-workspace-border p-2">
                <p>
                  Remaining rows: {preview.summary.remainingRows}. Removed
                  columns: {preview.summary.removedColumns.join(", ") || "none"}
                  . Masked columns:{" "}
                  {preview.summary.maskedColumns.join(", ") || "none"}. Text
                  replacements: {preview.summary.replacedText}.
                </p>
                <pre className="max-h-48 overflow-auto rounded bg-workspace-elevated p-2 whitespace-pre-wrap break-all">
                  {JSON.stringify(preview.content, null, 2)}
                </pre>
              </div>
            )}
            <label className="grid gap-1">
              New evidence title
              <input
                className={fieldControl}
                maxLength={200}
                value={copyTitle}
                placeholder={`${item.title} (redacted)`}
                onChange={(event) => setCopyTitle(event.target.value)}
              />
            </label>
            <label className="grid gap-1">
              Description
              <textarea
                className={`min-h-14 ${fieldControl}`}
                maxLength={4000}
                value={copyDescription}
                placeholder={item.description}
                onChange={(event) => setCopyDescription(event.target.value)}
              />
            </label>
            <label className="grid gap-1">
              Sensitivity
              <WorkspaceSelect
                value={copySensitivity}
                onChange={(event) =>
                  setCopySensitivity(event.target.value as Sensitivity)
                }
              >
                {sensitivities.map((value) => (
                  <option key={value} value={value}>
                    {sensitivityLabel(value)}
                  </option>
                ))}
              </WorkspaceSelect>
            </label>
            <div className="flex justify-end gap-2">
              <button
                type="button"
                className={secondaryButton}
                disabled={busy}
                onClick={() => setRedactOpen(false)}
              >
                Cancel
              </button>
              <button type="submit" className={primaryButton} disabled={busy}>
                Create redacted copy
              </button>
            </div>
          </form>
        </WorkspaceDialog>
      )}

      {deleting && (
        <WorkspaceDialog
          title="Delete evidence?"
          description="The managed content file is removed and the evidence becomes missing. Existing references and history are retained."
          close={() => !busy && setDeleting(false)}
          busy={busy}
        >
          <div className="flex justify-end gap-2 p-4">
            <button
              type="button"
              className={secondaryButton}
              disabled={busy}
              onClick={() => setDeleting(false)}
            >
              Cancel
            </button>
            <button
              type="button"
              className={primaryButton}
              disabled={busy}
              onClick={() => {
                setBusy(true);
                setError(undefined);
                void evidence
                  .remove(id)
                  .then(
                    () => {
                      setDeleting(false);
                      onBack();
                      refresh((value) => value + 1);
                    },
                    (failure) => {
                      setDeleting(false);
                      setError(
                        operationMessage(
                          failure,
                          "Could not delete the evidence.",
                        ),
                      );
                    },
                  )
                  .finally(() => setBusy(false));
              }}
            >
              Delete evidence
            </button>
          </div>
        </WorkspaceDialog>
      )}
    </section>
  );
}
