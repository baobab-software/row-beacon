import { useEffect, useState } from "react";
import { secondaryButton } from "../../components/ui/WorkspaceButtons";
import {
  Feedback,
  primaryButton,
  WorkspaceDialog,
  WorkspaceSelect,
} from "../../components/ui/WorkspaceControls";
import { operationMessage } from "../database/service";
import {
  evidence,
  evidenceLabel,
  formatBytes,
  type EvidenceItem,
} from "../evidence/service";
import {
  investigations,
  label,
  type Entry,
  type Investigation,
} from "../investigations/service";
import {
  reports,
  reportStatusLabel,
  type ReportSummary,
} from "../reports/service";
import {
  bundles,
  type BundleRecord,
  type ImportedReview,
  type ReviewVerification,
} from "./service";

export default function BundlesPage() {
  const [tab, setTab] = useState<"exported" | "imported">("exported");
  const [exported, setExported] = useState<BundleRecord[]>([]);
  const [reviews, setReviews] = useState<ImportedReview[]>([]);
  const [verifications, setVerifications] = useState<
    Record<string, ReviewVerification>
  >({});
  const [version, refresh] = useState(0);
  const [error, setError] = useState<string>();
  const [notice, setNotice] = useState<string>();
  const [busy, setBusy] = useState(false);
  const [exporting, setExporting] = useState(false);
  const [cases, setCases] = useState<Investigation[]>([]);
  const [reportsList, setReportsList] = useState<ReportSummary[]>([]);
  const [caseId, setCaseId] = useState("");
  const [findings, setFindings] = useState<Entry[]>([]);
  const [evidenceRows, setEvidenceRows] = useState<EvidenceItem[]>([]);
  const [selectedFindings, setSelectedFindings] = useState<string[]>([]);
  const [selectedEvidence, setSelectedEvidence] = useState<string[]>([]);
  const [selectedReports, setSelectedReports] = useState<string[]>([]);
  const [deleting, setDeleting] = useState<
    { kind: "bundle" | "review"; id: string } | undefined
  >();

  useEffect(() => {
    let live = true;
    void Promise.all([bundles.list(0), bundles.reviews(0)]).then(
      ([bundleList, reviewList]) => {
        if (live) {
          setExported(bundleList);
          setReviews(reviewList);
        }
      },
      (failure) => {
        if (live)
          setError(
            operationMessage(failure, "Could not load evidence bundles."),
          );
      },
    );
    void Promise.all([investigations.listAll(), reports.list(0)]).then(
      ([caseList, reportList]) => {
        if (live) {
          setCases(caseList);
          setReportsList(reportList);
        }
      },
      () => undefined,
    );
    return () => {
      live = false;
    };
  }, [version]);

  useEffect(() => {
    let live = true;
    setFindings([]);
    setEvidenceRows([]);
    setSelectedFindings([]);
    setSelectedEvidence([]);
    setSelectedReports([]);
    if (!caseId) return;
    void investigations.entries(caseId, "finding", 0).then(
      (entries) => {
        if (live) {
          setFindings(entries);
          setSelectedFindings(entries.map((entry) => entry.id));
        }
      },
      () => undefined,
    );
    void evidence.list({ investigationId: caseId, limit: 100 }).then(
      (page) => {
        if (live) {
          setEvidenceRows(page.rows);
          setSelectedEvidence(page.rows.map((item) => item.id));
        }
      },
      () => undefined,
    );
    const linkedReports = reportsList.filter(
      (item) => item.investigationId === caseId && item.currentRevision >= 1,
    );
    setSelectedReports(linkedReports.map((item) => item.id));
    return () => {
      live = false;
    };
  }, [caseId, reportsList]);

  function toggle(
    list: string[],
    setList: (next: string[]) => void,
    id: string,
  ) {
    setList(
      list.includes(id) ? list.filter((item) => item !== id) : [...list, id],
    );
  }

  async function exportBundle() {
    setBusy(true);
    setError(undefined);
    setNotice(undefined);
    try {
      const result = await bundles.exportBundle({
        investigationId: caseId || null,
        findingIds: caseId ? selectedFindings : undefined,
        evidenceIds: caseId ? selectedEvidence : undefined,
        reportIds: caseId ? selectedReports : undefined,
      });
      if (result) {
        setExporting(false);
        setNotice(
          `Exported ${result.reference} (${formatBytes(result.byteLength)}) with SHA-256 ${result.bundleHash}.`,
        );
        refresh((value) => value + 1);
      }
    } catch (failure) {
      setError(
        operationMessage(failure, "Could not export the evidence bundle."),
      );
    } finally {
      setBusy(false);
    }
  }

  async function importBundle() {
    setBusy(true);
    setError(undefined);
    setNotice(undefined);
    try {
      const review = await bundles.importBundle();
      if (review) {
        setNotice(
          `Imported bundle for isolated review (${review.manifest.entries.length} files verified). It is not linked into the active workspace.`,
        );
        refresh((value) => value + 1);
      }
    } catch (failure) {
      setError(
        operationMessage(failure, "The selected bundle could not be imported."),
      );
    } finally {
      setBusy(false);
    }
  }

  async function verifyReview(id: string) {
    setBusy(true);
    setError(undefined);
    setNotice(undefined);
    try {
      const result = await bundles.verifyReview(id);
      setVerifications((current) => ({ ...current, [id]: result }));
      setNotice(
        result.status === "verified"
          ? `Review verified: ${result.filesChecked} files match the manifest.`
          : `Review verification: ${evidenceLabel(result.status)}. ${result.issues.join(" ")}`,
      );
      refresh((value) => value + 1);
    } catch (failure) {
      setError(
        operationMessage(failure, "Could not verify the imported bundle."),
      );
    } finally {
      setBusy(false);
    }
  }

  const linkedReports = reportsList.filter(
    (item) =>
      item.investigationId === caseId &&
      item.currentRevision >= 1 &&
      item.status !== "superseded",
  );

  return (
    <section className="grid min-w-0 gap-4">
      <header className="flex flex-wrap items-end justify-between gap-3">
        <div>
          <p className="text-xs font-semibold tracking-wide text-workspace-emerald">
            EVIDENCE BUNDLES · PORTABLE & CHECKED
          </p>
          <h1 className="text-3xl font-semibold tracking-tight">
            Bundles & integrity
          </h1>
          <p className="text-sm text-workspace-secondary">
            Export ZIP bundles with manifest checksums, then import them into
            isolated review storage to verify integrity.
          </p>
        </div>
        <div className="flex flex-wrap gap-2">
          <button
            type="button"
            className={primaryButton}
            disabled={busy}
            onClick={() => {
              setExporting(true);
              setError(undefined);
            }}
          >
            Export bundle
          </button>
          <button
            type="button"
            className={secondaryButton}
            disabled={busy}
            onClick={() => void importBundle()}
          >
            Import bundle
          </button>
        </div>
      </header>
      {error && !exporting && <Feedback message={error} error />}
      {notice && <Feedback message={notice} />}
      <nav aria-label="Bundle sections" className="flex gap-2">
        {(
          [
            ["exported", "Exported bundles"],
            ["imported", "Imported reviews"],
          ] as const
        ).map(([key, labelText]) => (
          <button
            key={key}
            type="button"
            aria-pressed={tab === key}
            className={`${secondaryButton} aria-pressed:text-workspace-emerald`}
            onClick={() => setTab(key)}
          >
            {labelText}
          </button>
        ))}
      </nav>

      {tab === "exported" && (
        <div className="grid gap-3">
          {exported.length === 0 && (
            <p className="text-sm text-workspace-secondary">
              No exported bundles yet. Export a bundle to create a portable
              package with a manifest and SHA-256 checksums.
            </p>
          )}
          {exported.map((bundle) => (
            <article
              key={bundle.id}
              className="grid gap-2 rounded-xl border border-workspace-border bg-workspace-card p-4 text-xs"
            >
              <div className="flex flex-wrap items-start justify-between gap-2">
                <div>
                  <h2 className="font-mono text-sm font-semibold">
                    {bundle.reference}
                  </h2>
                  <p className="text-workspace-secondary">
                    {bundle.fileName} · {formatBytes(bundle.byteLength)} ·{" "}
                    {new Date(bundle.createdAt).toLocaleString()}
                  </p>
                </div>
                <button
                  type="button"
                  className={secondaryButton}
                  onClick={() => setDeleting({ kind: "bundle", id: bundle.id })}
                >
                  Delete
                </button>
              </div>
              <p className="break-all font-mono text-workspace-secondary">
                Bundle SHA-256: {bundle.bundleHash}
              </p>
              {bundle.manifest.investigation && (
                <p className="text-workspace-secondary">
                  Investigation: {bundle.manifest.investigation.reference} ·{" "}
                  {bundle.manifest.investigation.title}
                </p>
              )}
              <details>
                <summary className="cursor-pointer">
                  Manifest entries · {bundle.manifest.entries.length}
                </summary>
                <ul className="mt-1 grid gap-1">
                  {bundle.manifest.entries.map((entry) => (
                    <li key={entry.path} className="break-all font-mono">
                      {entry.path} · {entry.kind} ·{" "}
                      {formatBytes(entry.byteSize)} · {entry.sha256}
                    </li>
                  ))}
                </ul>
              </details>
            </article>
          ))}
        </div>
      )}

      {tab === "imported" && (
        <div className="grid gap-3">
          {reviews.length === 0 && (
            <p className="text-sm text-workspace-secondary">
              No imported bundles yet. Imported bundles are extracted only into
              review storage and are never applied automatically.
            </p>
          )}
          {reviews.map((review) => {
            const verified = verifications[review.id];
            return (
              <article
                key={review.id}
                className="grid gap-2 rounded-xl border border-workspace-border bg-workspace-card p-4 text-xs"
              >
                <div className="flex flex-wrap items-start justify-between gap-2">
                  <div>
                    <h2 className="font-semibold">
                      {review.sourceFileName ?? review.bundleId}
                    </h2>
                    <p className="text-workspace-secondary">
                      Format v{review.formatVersion} · imported{" "}
                      {new Date(review.importedAt).toLocaleString()} ·{" "}
                      {review.summary.investigationReference ??
                        "No linked investigation"}
                    </p>
                  </div>
                  <div className="flex flex-wrap gap-2">
                    <button
                      type="button"
                      className={secondaryButton}
                      disabled={busy}
                      onClick={() => void verifyReview(review.id)}
                    >
                      Verify integrity
                    </button>
                    <button
                      type="button"
                      className={secondaryButton}
                      onClick={() =>
                        setDeleting({ kind: "review", id: review.id })
                      }
                    >
                      Delete
                    </button>
                  </div>
                </div>
                <p className="capitalize">
                  Integrity: {evidenceLabel(review.integrityStatus)}
                  {review.lastCheckedAt &&
                    ` · last checked ${new Date(review.lastCheckedAt).toLocaleString()}`}
                </p>
                <p className="text-workspace-secondary">
                  {review.summary.evidenceCount ?? 0} evidence items ·{" "}
                  {review.summary.findingCount ?? 0} findings ·{" "}
                  {review.summary.reportCount ?? 0} reports ·{" "}
                  {review.summary.verificationRunCount ?? 0} verification runs ·{" "}
                  {formatBytes(review.summary.totalBytes ?? 0)}
                </p>
                {verified && (
                  <p className="text-workspace-secondary">
                    {verified.filesChecked} files checked.{" "}
                    {verified.issues.length > 0
                      ? verified.issues.join(" ")
                      : "All manifest entries match."}
                  </p>
                )}
                <details>
                  <summary className="cursor-pointer">
                    Manifest entries · {review.manifest.entries.length}
                  </summary>
                  <ul className="mt-1 grid gap-1">
                    {review.manifest.entries.map((entry) => (
                      <li key={entry.path} className="break-all font-mono">
                        {entry.path} · {entry.kind} ·{" "}
                        {formatBytes(entry.byteSize)} · {entry.sha256}
                      </li>
                    ))}
                  </ul>
                </details>
              </article>
            );
          })}
        </div>
      )}

      <Feedback message="Evidence hashes and bundle checksums establish content match to recorded digests only. They do not provide signatures, trusted timestamps, notarization, or a formal chain of custody." />

      {exporting && (
        <WorkspaceDialog
          title="Export evidence bundle"
          description="Only the selected findings, evidence, and finalized reports are included. Evidence must pass integrity checks first."
          close={() => !busy && setExporting(false)}
          busy={busy}
        >
          <form
            className="grid gap-3 p-4 text-xs"
            onSubmit={(event) => {
              event.preventDefault();
              void exportBundle();
            }}
          >
            {error && <Feedback message={error} error />}
            <label className="grid gap-1">
              Investigation
              <WorkspaceSelect
                value={caseId}
                onChange={(event) => setCaseId(event.target.value)}
              >
                <option value="">No investigation</option>
                {cases.map((entry) => (
                  <option key={entry.id} value={entry.id}>
                    {entry.reference} · {entry.title}
                  </option>
                ))}
              </WorkspaceSelect>
            </label>
            {caseId && (
              <>
                <fieldset className="grid max-h-36 gap-1 overflow-auto rounded-lg border border-workspace-border p-2">
                  <legend>Findings to include</legend>
                  {findings.map((entry) => (
                    <label key={entry.id} className="workspace-choice">
                      <input
                        type="checkbox"
                        checked={selectedFindings.includes(entry.id)}
                        onChange={() =>
                          toggle(
                            selectedFindings,
                            setSelectedFindings,
                            entry.id,
                          )
                        }
                      />
                      {entry.body.kind === "finding"
                        ? `${entry.body.title} (${label(entry.body.status)})`
                        : entry.id}
                    </label>
                  ))}
                </fieldset>
                <fieldset className="grid max-h-36 gap-1 overflow-auto rounded-lg border border-workspace-border p-2">
                  <legend>Evidence to include</legend>
                  {evidenceRows.map((item) => (
                    <label key={item.id} className="workspace-choice">
                      <input
                        type="checkbox"
                        checked={selectedEvidence.includes(item.id)}
                        onChange={() =>
                          toggle(selectedEvidence, setSelectedEvidence, item.id)
                        }
                      />
                      {item.reference} · {item.title}
                    </label>
                  ))}
                </fieldset>
                <fieldset className="grid max-h-36 gap-1 overflow-auto rounded-lg border border-workspace-border p-2">
                  <legend>Finalized reports to include</legend>
                  {linkedReports.length === 0 && (
                    <p className="text-workspace-secondary">
                      No finalized reports are linked to this investigation.
                    </p>
                  )}
                  {linkedReports.map((item) => (
                    <label key={item.id} className="workspace-choice">
                      <input
                        type="checkbox"
                        checked={selectedReports.includes(item.id)}
                        onChange={() =>
                          toggle(selectedReports, setSelectedReports, item.id)
                        }
                      />
                      {item.reference} · {item.title} ·
                      {reportStatusLabel(item.status)} r{item.currentRevision}
                    </label>
                  ))}
                </fieldset>
              </>
            )}
            <div className="flex justify-end gap-2">
              <button
                type="button"
                className={secondaryButton}
                disabled={busy}
                onClick={() => setExporting(false)}
              >
                Cancel
              </button>
              <button type="submit" className={primaryButton} disabled={busy}>
                Choose destination and export
              </button>
            </div>
          </form>
        </WorkspaceDialog>
      )}

      {deleting && (
        <WorkspaceDialog
          title={
            deleting.kind === "bundle"
              ? "Delete exported bundle?"
              : "Delete imported bundle review?"
          }
          description={
            deleting.kind === "bundle"
              ? "The managed bundle copy is removed. Previously saved external copies are unaffected."
              : "The isolated extracted files and review metadata are removed."
          }
          close={() => !busy && setDeleting(undefined)}
          busy={busy}
        >
          <div className="flex justify-end gap-2 p-4">
            <button
              type="button"
              className={secondaryButton}
              disabled={busy}
              onClick={() => setDeleting(undefined)}
            >
              Cancel
            </button>
            <button
              type="button"
              className={primaryButton}
              disabled={busy}
              onClick={() => {
                const target = deleting;
                setBusy(true);
                setError(undefined);
                void (
                  target.kind === "bundle"
                    ? bundles.remove(target.id)
                    : bundles.removeReview(target.id)
                )
                  .then(
                    () => {
                      setDeleting(undefined);
                      refresh((value) => value + 1);
                    },
                    (failure) => {
                      setDeleting(undefined);
                      setError(
                        operationMessage(
                          failure,
                          "Could not delete the selected bundle record.",
                        ),
                      );
                    },
                  )
                  .finally(() => setBusy(false));
              }}
            >
              Delete
            </button>
          </div>
        </WorkspaceDialog>
      )}
    </section>
  );
}
