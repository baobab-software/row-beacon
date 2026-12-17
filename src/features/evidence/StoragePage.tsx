import { useEffect, useState } from "react";
import { secondaryButton } from "../../components/ui/WorkspaceButtons";
import { Feedback, primaryButton } from "../../components/ui/WorkspaceControls";
import { operationMessage } from "../database/service";
import { evidence, formatBytes, type StorageUsage } from "./service";

export default function StoragePage() {
  const [usage, setUsage] = useState<StorageUsage>();
  const [version, refresh] = useState(0);
  const [error, setError] = useState<string>();

  useEffect(() => {
    let live = true;
    void evidence.storageUsage().then(
      (result) => {
        if (live) setUsage(result);
      },
      (failure) => {
        if (live)
          setError(operationMessage(failure, "Could not load storage usage."));
      },
    );
    return () => {
      live = false;
    };
  }, [version]);

  const percent = usage
    ? Math.min(
        100,
        Math.round(
          (usage.evidenceBytes / Math.max(1, usage.evidenceLimit)) * 100,
        ),
      )
    : 0;

  return (
    <section className="grid min-w-0 gap-4">
      <header className="flex flex-wrap items-end justify-between gap-3">
        <div>
          <p className="text-xs font-semibold tracking-wide text-workspace-emerald">
            STORAGE · LOCAL MANAGED FILES
          </p>
          <h1 className="text-3xl font-semibold tracking-tight">
            Storage management
          </h1>
          <p className="text-sm text-workspace-secondary">
            Inspect how much local space evidence, reports, bundles, and
            imported reviews use. RowBeacon never uploads managed content.
          </p>
        </div>
        <button
          type="button"
          className={primaryButton}
          onClick={() => refresh((value) => value + 1)}
        >
          Refresh usage
        </button>
      </header>
      {error && <Feedback message={error} error />}
      {!usage && !error && (
        <p className="text-sm text-workspace-secondary">Measuring storage…</p>
      )}
      {usage && (
        <>
          <article className="grid gap-3 rounded-xl border border-workspace-border bg-workspace-card p-4">
            <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
              <h2 className="text-sm font-semibold">Evidence quota</h2>
              <span className="text-workspace-secondary">
                {formatBytes(usage.evidenceBytes)} of{" "}
                {formatBytes(usage.evidenceLimit)} · {percent}%
              </span>
            </div>
            <div
              className="h-2 overflow-hidden rounded-full bg-workspace-elevated"
              role="progressbar"
              aria-valuemin={0}
              aria-valuemax={100}
              aria-valuenow={percent}
              aria-label="Evidence storage usage"
            >
              <div
                className={`h-full rounded-full ${percent >= 90 ? "bg-workspace-destructive" : "bg-workspace-emerald"}`}
                style={{ width: `${percent}%` }}
              />
            </div>
            <p className="text-xs text-workspace-muted">
              New captures are rejected when they would exceed the evidence
              quota. Delete unused evidence or bundles to reclaim space.
            </p>
          </article>

          <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
            <article className="grid gap-1 rounded-xl border border-workspace-border bg-workspace-card p-4 text-xs">
              <h2 className="text-workspace-secondary">Evidence items</h2>
              <p className="text-2xl font-semibold">{usage.itemCount}</p>
              <p>{formatBytes(usage.evidenceBytes)}</p>
              <a
                href="#/evidence"
                className="mt-1 font-semibold text-workspace-emerald hover:underline"
              >
                Open evidence library
              </a>
            </article>
            <article className="grid gap-1 rounded-xl border border-workspace-border bg-workspace-card p-4 text-xs">
              <h2 className="text-workspace-secondary">Reports</h2>
              <p className="text-2xl font-semibold">{usage.reportCount}</p>
              <p>{formatBytes(usage.reportBytes)}</p>
              <a
                href="#/reports"
                className="mt-1 font-semibold text-workspace-emerald hover:underline"
              >
                Open reports
              </a>
            </article>
            <article className="grid gap-1 rounded-xl border border-workspace-border bg-workspace-card p-4 text-xs">
              <h2 className="text-workspace-secondary">Exported bundles</h2>
              <p className="text-2xl font-semibold">{usage.bundleCount}</p>
              <p>{formatBytes(usage.bundleBytes)}</p>
              <a
                href="#/bundles"
                className="mt-1 font-semibold text-workspace-emerald hover:underline"
              >
                Open bundles
              </a>
            </article>
            <article className="grid gap-1 rounded-xl border border-workspace-border bg-workspace-card p-4 text-xs">
              <h2 className="text-workspace-secondary">Imported reviews</h2>
              <p className="text-2xl font-semibold">
                {formatBytes(usage.reviewBytes)}
              </p>
              <a
                href="#/bundles"
                className="mt-1 font-semibold text-workspace-emerald hover:underline"
              >
                Review imported bundles
              </a>
            </article>
          </div>

          <article className="grid gap-2 rounded-xl border border-workspace-border bg-workspace-card p-4 text-xs">
            <h2 className="text-sm font-semibold">Managed directories</h2>
            <p className="text-workspace-secondary">
              Content files live in the local application data directory under
              managed folders for evidence, reports, bundles, and review
              imports. Files are written atomically and verified against their
              recorded SHA-256 digest before display or export.
            </p>
            <a href="#/evidence" className={`w-fit ${secondaryButton}`}>
              Delete unused evidence
            </a>
          </article>
        </>
      )}
    </section>
  );
}
