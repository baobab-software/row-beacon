import { open } from "@tauri-apps/plugin-dialog";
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
import { investigations, type Investigation } from "../investigations/service";
import { useWorkspaceHash } from "../workspace/navigation";
import { EvidenceDetailView } from "./EvidenceDetailView";
import {
  evidence,
  evidenceLabel,
  evidenceTypes,
  formatBytes,
  integrityStatuses,
  sensitivities,
  sensitivityLabel,
  type EvidenceItem,
  type IntegrityStatus,
  type Sensitivity,
  type StorageUsage,
} from "./service";

function StoragePanel({ usage }: { usage: StorageUsage }) {
  const percent = Math.min(
    100,
    Math.round((usage.evidenceBytes / Math.max(1, usage.evidenceLimit)) * 100),
  );
  return (
    <article className="grid gap-2 rounded-xl border border-workspace-border bg-workspace-card p-4 text-xs">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="text-sm font-semibold">Managed storage</h2>
        <span className="text-workspace-secondary">
          {formatBytes(usage.evidenceBytes)} of{" "}
          {formatBytes(usage.evidenceLimit)} evidence quota · {percent}%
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
      <dl className="grid grid-cols-2 gap-1.5 sm:grid-cols-4">
        <div>
          <dt className="text-workspace-secondary">Evidence items</dt>
          <dd className="font-semibold">{usage.itemCount}</dd>
        </div>
        <div>
          <dt className="text-workspace-secondary">Reports</dt>
          <dd className="font-semibold">
            {usage.reportCount} · {formatBytes(usage.reportBytes)}
          </dd>
        </div>
        <div>
          <dt className="text-workspace-secondary">Bundles</dt>
          <dd className="font-semibold">
            {usage.bundleCount} · {formatBytes(usage.bundleBytes)}
          </dd>
        </div>
        <div>
          <dt className="text-workspace-secondary">Imported reviews</dt>
          <dd className="font-semibold">{formatBytes(usage.reviewBytes)}</dd>
        </div>
      </dl>
      <p className="text-workspace-muted">
        Evidence content lives in the local application data directory. Delete
        unused evidence or exported bundles to reclaim space. Original evidence
        is never modified by redaction or reports.
      </p>
    </article>
  );
}

export default function EvidencePage() {
  const hash = useWorkspaceHash();
  const selectedId = hash.startsWith("#/evidence/")
    ? decodeURIComponent(hash.slice("#/evidence/".length))
    : "";
  const [rows, setRows] = useState<EvidenceItem[]>([]);
  const [total, setTotal] = useState(0);
  const [search, setSearch] = useState("");
  const [evidenceType, setEvidenceType] = useState("");
  const [sensitivity, setSensitivity] = useState("");
  const [integrity, setIntegrity] = useState("");
  const [usage, setUsage] = useState<StorageUsage>();
  const [version, refresh] = useState(0);
  const [error, setError] = useState<string>();
  const [notice, setNotice] = useState<string>();
  const [capturing, setCapturing] = useState(false);
  const [busy, setBusy] = useState(false);
  const [cases, setCases] = useState<Investigation[]>([]);
  const [caseId, setCaseId] = useState("");
  const [title, setTitle] = useState("");
  const [description, setDescription] = useState("");
  const [filePath, setFilePath] = useState("");
  const [fileSensitivity, setFileSensitivity] =
    useState<Sensitivity>("unclassified");

  useEffect(() => {
    let live = true;
    void evidence
      .list({
        search: search.trim() || undefined,
        evidenceType: (evidenceType || undefined) as
          EvidenceItem["evidenceType"] | undefined,
        sensitivity: (sensitivity || undefined) as Sensitivity | undefined,
        integrity: (integrity || undefined) as IntegrityStatus | undefined,
        limit: 100,
      })
      .then(
        (page) => {
          if (live) {
            setRows(page.rows);
            setTotal(page.total);
          }
        },
        (failure) => {
          if (live)
            setError(operationMessage(failure, "Could not load evidence."));
        },
      );
    void evidence.storageUsage().then(
      (result) => {
        if (live) setUsage(result);
      },
      () => undefined,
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
  }, [search, evidenceType, sensitivity, integrity, version, selectedId]);

  async function captureAttachment() {
    if (!caseId || !title.trim() || !filePath) {
      setError("Choose an investigation, title, and attachment file.");
      return;
    }
    setBusy(true);
    setError(undefined);
    setNotice(undefined);
    try {
      const created = await evidence.captureAttachment({
        investigationId: caseId,
        title: title.trim(),
        description,
        sensitivity: fileSensitivity,
        path: filePath,
      });
      setCapturing(false);
      setTitle("");
      setDescription("");
      setFilePath("");
      setNotice(`Captured ${created.reference}.`);
      refresh((value) => value + 1);
    } catch (failure) {
      setError(operationMessage(failure, "Could not capture the attachment."));
    } finally {
      setBusy(false);
    }
  }

  if (selectedId) {
    return (
      <EvidenceDetailView
        id={selectedId}
        onBack={() => {
          window.location.hash = "#/evidence";
        }}
        onOpen={(next) => {
          window.location.hash = `#/evidence/${next}`;
        }}
      />
    );
  }

  return (
    <section className="grid min-w-0 gap-4">
      <header className="flex flex-wrap items-end justify-between gap-3">
        <div>
          <p className="text-xs font-semibold tracking-wide text-workspace-emerald">
            EVIDENCE · LOCAL INTEGRITY
          </p>
          <h1 className="text-3xl font-semibold tracking-tight">
            Evidence library
          </h1>
          <p className="text-sm text-workspace-secondary">
            Captured facts, structured results, and attachments with SHA-256
            integrity records.
          </p>
        </div>
        <button
          type="button"
          className={primaryButton}
          onClick={() => {
            setCapturing(true);
            setError(undefined);
          }}
        >
          Import attachment
        </button>
      </header>
      {error && !capturing && <Feedback message={error} error />}
      {notice && <Feedback message={notice} />}
      {usage && <StoragePanel usage={usage} />}
      <div className="flex flex-wrap gap-2">
        <input
          type="search"
          aria-label="Search evidence"
          placeholder="Search reference, title, source, or hash"
          className={`w-full max-w-xs ${fieldControl}`}
          value={search}
          onChange={(event) => setSearch(event.target.value)}
        />
        <WorkspaceSelect
          aria-label="Filter evidence type"
          value={evidenceType}
          onChange={(event) => setEvidenceType(event.target.value)}
        >
          <option value="">All types</option>
          {evidenceTypes.map((value) => (
            <option key={value} value={value}>
              {evidenceLabel(value)}
            </option>
          ))}
        </WorkspaceSelect>
        <WorkspaceSelect
          aria-label="Filter sensitivity"
          value={sensitivity}
          onChange={(event) => setSensitivity(event.target.value)}
        >
          <option value="">All sensitivity</option>
          {sensitivities.map((value) => (
            <option key={value} value={value}>
              {sensitivityLabel(value)}
            </option>
          ))}
        </WorkspaceSelect>
        <WorkspaceSelect
          aria-label="Filter integrity"
          value={integrity}
          onChange={(event) => setIntegrity(event.target.value)}
        >
          <option value="">All integrity statuses</option>
          {integrityStatuses.map((value) => (
            <option key={value} value={value}>
              {evidenceLabel(value)}
            </option>
          ))}
        </WorkspaceSelect>
        <span className="self-center text-xs text-workspace-secondary">
          {total} item{total === 1 ? "" : "s"}
        </span>
      </div>
      <div className="overflow-x-auto rounded-xl border border-workspace-border">
        <table className="w-full min-w-[52rem] text-left text-xs">
          <thead className="bg-workspace-card">
            <tr>
              {[
                "Reference",
                "Title",
                "Type",
                "Captured",
                "Integrity",
                "Sensitivity",
                "Records",
              ].map((value) => (
                <th key={value} scope="col" className="p-3">
                  {value}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {rows.map((row) => (
              <tr key={row.id} className="border-t border-workspace-border">
                <td className="p-3 font-mono">
                  <a
                    href={`#/evidence/${row.id}`}
                    className="font-semibold text-workspace-emerald hover:underline"
                  >
                    {row.reference}
                  </a>
                </td>
                <td className="p-3">
                  <p className="font-semibold">{row.title}</p>
                  <p className="text-workspace-secondary">
                    {[row.sourceDatabase, row.sourceSchema, row.sourceObject]
                      .filter(Boolean)
                      .join(".") || row.contentMediaType}
                  </p>
                </td>
                <td className="p-3 capitalize">
                  {evidenceLabel(row.evidenceType)}
                </td>
                <td className="p-3">
                  {new Date(row.capturedAt).toLocaleString()}
                </td>
                <td className="p-3 capitalize">
                  {evidenceLabel(row.lastIntegrityStatus)}
                </td>
                <td className="p-3">{sensitivityLabel(row.sensitivity)}</td>
                <td className="p-3">{row.recordCount}</td>
              </tr>
            ))}
          </tbody>
        </table>
        {rows.length === 0 && (
          <p className="p-4 text-sm text-workspace-secondary">
            No evidence matches these filters. Capture records from an
            investigation, capture a verification result, or import a local
            attachment.
          </p>
        )}
      </div>

      {capturing && (
        <WorkspaceDialog
          title="Import local attachment"
          description="Attachments are copied into managed storage and hashed with SHA-256. Treat imported content as untrusted data."
          close={() => !busy && setCapturing(false)}
          busy={busy}
        >
          <form
            className="grid gap-3 p-4 text-xs"
            onSubmit={(event) => {
              event.preventDefault();
              void captureAttachment();
            }}
          >
            {error && <Feedback message={error} error />}
            <label className="grid gap-1">
              Investigation
              <WorkspaceSelect
                aria-label="Investigation"
                value={caseId}
                onChange={(event) => setCaseId(event.target.value)}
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
              Title
              <input
                required
                maxLength={200}
                className={fieldControl}
                value={title}
                onChange={(event) => setTitle(event.target.value)}
              />
            </label>
            <label className="grid gap-1">
              Description
              <textarea
                maxLength={4000}
                className={`min-h-16 ${fieldControl}`}
                value={description}
                onChange={(event) => setDescription(event.target.value)}
              />
            </label>
            <label className="grid gap-1">
              Sensitivity
              <WorkspaceSelect
                value={fileSensitivity}
                onChange={(event) =>
                  setFileSensitivity(event.target.value as Sensitivity)
                }
              >
                {sensitivities.map((value) => (
                  <option key={value} value={value}>
                    {sensitivityLabel(value)}
                  </option>
                ))}
              </WorkspaceSelect>
            </label>
            <div className="flex flex-wrap items-center gap-2">
              <button
                type="button"
                className={secondaryButton}
                onClick={() =>
                  void open({ multiple: false, directory: false }).then(
                    (path) => {
                      if (typeof path === "string") setFilePath(path);
                    },
                  )
                }
              >
                Choose file
              </button>
              <span className="text-workspace-secondary">
                {filePath || "No file chosen (max 16 MiB)"}
              </span>
            </div>
            <div className="flex justify-end gap-2">
              <button
                type="button"
                className={secondaryButton}
                disabled={busy}
                onClick={() => setCapturing(false)}
              >
                Cancel
              </button>
              <button type="submit" className={primaryButton} disabled={busy}>
                Capture attachment
              </button>
            </div>
          </form>
        </WorkspaceDialog>
      )}
    </section>
  );
}
