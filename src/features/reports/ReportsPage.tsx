import { useEffect, useMemo, useState } from "react";
import { secondaryButton } from "../../components/ui/WorkspaceButtons";
import {
  Feedback,
  fieldControl,
  primaryButton,
  WorkspaceDialog,
  WorkspaceSelect,
} from "../../components/ui/WorkspaceControls";
import { AskData } from "../ai/AskDataPage";
import { operationMessage } from "../database/service";
import { evidence, type EvidenceItem } from "../evidence/service";
import {
  investigations,
  label,
  type Entry,
  type Investigation,
} from "../investigations/service";
import { useWorkspaceHash } from "../workspace/navigation";
import {
  reports,
  reportStatusLabel,
  type Report,
  type ReportExportFormat,
  type ReportRevision,
  type ReportSummary,
  type Template,
} from "./service";

function ReportDetail({ id, onBack }: { id: string; onBack: () => void }) {
  const [report, setReport] = useState<Report>();
  const [revisions, setRevisions] = useState<ReportRevision[]>([]);
  const [title, setTitle] = useState("");
  const [sections, setSections] = useState<Report["draft"]["sections"]>([]);
  const [version, refresh] = useState(0);
  const [error, setError] = useState<string>();
  const [notice, setNotice] = useState<string>();
  const [busy, setBusy] = useState(false);
  const [assist, setAssist] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [exporting, setExporting] = useState<ReportExportFormat>();

  useEffect(() => {
    let live = true;
    void Promise.all([reports.get(id), reports.revisions(id)]).then(
      ([loaded, history]) => {
        if (!live) return;
        setReport(loaded);
        setTitle(loaded.title);
        setSections(loaded.draft.sections);
        setRevisions(history);
      },
      (failure) => {
        if (live)
          setError(operationMessage(failure, "Could not open the report."));
      },
    );
    return () => {
      live = false;
    };
  }, [id, version]);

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
        operationMessage(failure, "The report action could not be completed."),
      );
    } finally {
      setBusy(false);
    }
  }

  function moveSection(index: number, delta: number) {
    setSections((current) => {
      const target = index + delta;
      if (target < 0 || target >= current.length) return current;
      const next = [...current];
      const [section] = next.splice(index, 1);
      next.splice(target, 0, section);
      return next;
    });
  }

  if (!report) {
    return (
      <section className="grid gap-3">
        <button
          type="button"
          className={`w-fit ${secondaryButton}`}
          onClick={onBack}
        >
          ← Reports
        </button>
        {error && <Feedback message={error} error />}
        {!error && (
          <p className="text-sm text-workspace-secondary">Loading report…</p>
        )}
      </section>
    );
  }

  const editable = report.status === "draft";
  return (
    <section className="grid min-w-0 gap-4">
      <header className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <button
            type="button"
            className={`mb-2 ${secondaryButton}`}
            onClick={onBack}
          >
            ← Reports
          </button>
          <p className="text-xs font-semibold tracking-wide text-workspace-emerald">
            {report.reference} · {reportStatusLabel(report.status)}
            {report.currentRevision > 0 &&
              ` · revision ${report.currentRevision}`}
          </p>
          <h1 className="text-2xl font-semibold tracking-tight">
            {editable ? title || report.title : report.title}
          </h1>
          <p className="text-xs text-workspace-secondary">
            Template {report.templateId} v{report.templateVersion}
            {report.finalizedAt &&
              ` · finalized ${new Date(report.finalizedAt).toLocaleString()}`}
          </p>
        </div>
        <div className="flex flex-wrap gap-2">
          {editable && (
            <>
              <button
                type="button"
                className={secondaryButton}
                aria-expanded={assist}
                onClick={() => setAssist(!assist)}
              >
                Draft with AI
              </button>
              <button
                type="button"
                className={secondaryButton}
                disabled={busy}
                onClick={() =>
                  void action(async () => {
                    await reports.saveDraft({ id, title, sections });
                  }, "Draft saved.")
                }
              >
                Save draft
              </button>
              <button
                type="button"
                className={primaryButton}
                disabled={busy}
                onClick={() =>
                  void action(async () => {
                    await reports.saveDraft({ id, title, sections });
                    await reports.finalize(id);
                  }, "Report finalized as an immutable revision.")
                }
              >
                Finalize report
              </button>
              {report.currentRevision === 0 && (
                <button
                  type="button"
                  className={secondaryButton}
                  disabled={busy}
                  onClick={() => setDeleting(true)}
                >
                  Delete draft
                </button>
              )}
            </>
          )}
          {report.status === "finalized" && (
            <>
              {(["pdf", "html", "json"] as const).map((format) => (
                <button
                  key={format}
                  type="button"
                  className={secondaryButton}
                  disabled={busy || !!exporting}
                  onClick={() => {
                    setBusy(true);
                    setError(undefined);
                    setNotice(undefined);
                    setExporting(format);
                    void reports
                      .export(id, format)
                      .then(
                        (path) => {
                          if (path) setNotice(`Exported to ${path}.`);
                        },
                        (failure) =>
                          setError(
                            operationMessage(
                              failure,
                              "Could not export the report.",
                            ),
                          ),
                      )
                      .finally(() => {
                        setBusy(false);
                        setExporting(undefined);
                      });
                  }}
                >
                  {exporting === format
                    ? `Exporting ${format.toUpperCase()}…`
                    : `Export ${format.toUpperCase()}`}
                </button>
              ))}
              <button
                type="button"
                className={primaryButton}
                disabled={busy}
                onClick={() =>
                  void action(
                    () => reports.revise(id).then(() => undefined),
                    "Started a new draft revision. The previous finalized revision is preserved.",
                  )
                }
              >
                Start new revision
              </button>
            </>
          )}
        </div>
      </header>
      {editable && assist && (
        <section
          aria-label="AI report drafting"
          className="rounded-xl border border-workspace-border p-4"
        >
          <AskData
            initialTask="report"
            reportId={report.id}
            initialQuestion="Draft a summary of the available evidence and verification outcomes."
            onDraft={(body) => {
              const section = {
                key: `ai-${crypto.randomUUID()}`,
                title: "AI drafting notes",
                body,
              };
              setSections((current) => [...current, section]);
              setAssist(false);
              setNotice("AI drafting notes added. Review and save the draft.");
            }}
          />
        </section>
      )}
      {error && <Feedback message={error} error />}
      {notice && <Feedback message={notice} />}
      <Feedback message="Evidence hashes establish content match to a recorded digest only; they do not prove authorship, trusted time, or a formal chain of custody. Finding status reflects explicit user review." />

      {editable ? (
        <div className="grid gap-3">
          <label className="grid gap-1 text-xs">
            Report title
            <input
              className={fieldControl}
              maxLength={200}
              value={title}
              onChange={(event) => setTitle(event.target.value)}
            />
          </label>
          {sections.map((section, index) => (
            <article
              key={section.key}
              className="grid gap-1 rounded-xl border border-workspace-border bg-workspace-card p-3 text-xs"
            >
              <div className="flex flex-wrap items-end gap-2">
                <label className="grid min-w-48 flex-1 gap-1">
                  Section title
                  <input
                    className={fieldControl}
                    maxLength={200}
                    value={section.title}
                    onChange={(event) =>
                      setSections((current) =>
                        current.map((entry, position) =>
                          position === index
                            ? { ...entry, title: event.target.value }
                            : entry,
                        ),
                      )
                    }
                  />
                </label>
                <span className="pb-2 font-mono text-workspace-muted">
                  {section.key}
                </span>
                <button
                  type="button"
                  className={secondaryButton}
                  disabled={busy || index === 0}
                  onClick={() => moveSection(index, -1)}
                >
                  Move up
                </button>
                <button
                  type="button"
                  className={secondaryButton}
                  disabled={busy || index === sections.length - 1}
                  onClick={() => moveSection(index, 1)}
                >
                  Move down
                </button>
                <button
                  type="button"
                  className={secondaryButton}
                  disabled={busy}
                  onClick={() =>
                    setSections((current) =>
                      current.filter((_, position) => position !== index),
                    )
                  }
                >
                  Remove
                </button>
              </div>
              <textarea
                aria-label={`${section.title} body`}
                className={`min-h-24 ${fieldControl}`}
                value={section.body}
                onChange={(event) =>
                  setSections((current) =>
                    current.map((entry, position) =>
                      position === index
                        ? { ...entry, body: event.target.value }
                        : entry,
                    ),
                  )
                }
              />
            </article>
          ))}
          <button
            type="button"
            className={`w-fit ${secondaryButton}`}
            disabled={busy || sections.length >= 100}
            onClick={() =>
              setSections((current) => [
                ...current,
                {
                  key: `custom_${crypto.randomUUID()}`,
                  title: "Custom section",
                  body: "",
                },
              ])
            }
          >
            Add section
          </button>
        </div>
      ) : (
        <div className="grid gap-3">
          {report.draft.sections.map((section) => (
            <article
              key={section.key}
              className="grid gap-1 rounded-xl border border-workspace-border bg-workspace-card p-4"
            >
              <h2 className="font-semibold">{section.title}</h2>
              <p className="whitespace-pre-wrap break-words text-sm">
                {section.body || "No content."}
              </p>
            </article>
          ))}
        </div>
      )}

      <div className="grid gap-3 lg:grid-cols-2">
        <article className="grid content-start gap-2 rounded-xl border border-workspace-border bg-workspace-card p-4 text-xs">
          <h2 className="text-sm font-semibold">
            Selected findings · {report.draft.findings.length}
          </h2>
          {report.draft.findings.length === 0 && (
            <p className="text-workspace-secondary">No findings selected.</p>
          )}
          {report.draft.findings.map((finding) => (
            <div
              key={finding.id}
              className="rounded-lg border border-workspace-border p-2"
            >
              <p className="font-semibold">{finding.title}</p>
              <p className="text-workspace-secondary">
                {finding.severity} · {label(finding.status)}
              </p>
            </div>
          ))}
        </article>
        <article className="grid content-start gap-2 rounded-xl border border-workspace-border bg-workspace-card p-4 text-xs">
          <h2 className="text-sm font-semibold">
            Selected evidence · {report.draft.evidence.length}
          </h2>
          {report.draft.evidence.length === 0 && (
            <p className="text-workspace-secondary">No evidence selected.</p>
          )}
          {report.draft.evidence.map((item) => (
            <div
              key={item.id}
              className="rounded-lg border border-workspace-border p-2"
            >
              <p className="font-semibold">
                {item.reference} · {item.title}
              </p>
              <p className="text-workspace-secondary">
                {item.evidenceType} · {item.integrityStatus} ·{" "}
                {item.sensitivity}
              </p>
              <p className="break-all font-mono text-workspace-muted">
                {item.contentHash}
              </p>
            </div>
          ))}
        </article>
      </div>

      <article className="grid gap-2 rounded-xl border border-workspace-border bg-workspace-card p-4 text-xs">
        <h2 className="text-sm font-semibold">Revision history</h2>
        {revisions.length === 0 && (
          <p className="text-workspace-secondary">
            No finalized revisions yet.
          </p>
        )}
        {revisions.map((revision) => (
          <details
            key={revision.id}
            className="rounded-lg border border-workspace-border p-2"
          >
            <summary className="cursor-pointer">
              Revision {revision.revision} · {revision.status} ·{" "}
              {new Date(revision.createdAt).toLocaleString()}
            </summary>
            <p className="mt-2 break-all font-mono">
              Content SHA-256: {revision.contentHash}
            </p>
            <p className="text-workspace-secondary">
              Included findings: {revision.includedFindings.length} · included
              evidence: {revision.includedEvidence.length} · RowBeacon{" "}
              {revision.applicationVersion}
            </p>
            <pre className="mt-2 max-h-64 overflow-auto rounded bg-workspace-elevated p-2 whitespace-pre-wrap">
              {JSON.stringify(revision.content, null, 2)}
            </pre>
          </details>
        ))}
      </article>

      {deleting && (
        <WorkspaceDialog
          title="Delete draft report?"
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
                void reports
                  .remove(id)
                  .then(
                    () => {
                      setDeleting(false);
                      onBack();
                    },
                    (failure) => {
                      setDeleting(false);
                      setError(
                        operationMessage(
                          failure,
                          "Could not delete the draft.",
                        ),
                      );
                    },
                  )
                  .finally(() => setBusy(false));
              }}
            >
              Delete draft
            </button>
          </div>
        </WorkspaceDialog>
      )}
    </section>
  );
}

export default function ReportsPage() {
  const hash = useWorkspaceHash();
  const selectedId = hash.startsWith("#/reports/")
    ? decodeURIComponent(hash.slice("#/reports/".length))
    : "";
  const [items, setItems] = useState<ReportSummary[]>([]);
  const [templates, setTemplates] = useState<Template[]>([]);
  const [cases, setCases] = useState<Investigation[]>([]);
  const [version] = useState(0);
  const [error, setError] = useState<string>();
  const [generating, setGenerating] = useState(false);
  const [busy, setBusy] = useState(false);
  const [caseId, setCaseId] = useState("");
  const [templateId, setTemplateId] = useState("");
  const [reportTitle, setReportTitle] = useState("");
  const [findings, setFindings] = useState<Entry[]>([]);
  const [evidenceRows, setEvidenceRows] = useState<EvidenceItem[]>([]);
  const [selectedFindings, setSelectedFindings] = useState<string[]>([]);
  const [selectedEvidence, setSelectedEvidence] = useState<string[]>([]);
  const selectedTemplate = useMemo(
    () => templates.find((template) => template.id === templateId),
    [templates, templateId],
  );

  useEffect(() => {
    let live = true;
    void reports.list(0).then(
      (list) => {
        if (live) setItems(list);
      },
      (failure) => {
        if (live)
          setError(operationMessage(failure, "Could not load reports."));
      },
    );
    void reports.templates().then(
      (list) => {
        if (live) {
          setTemplates(list);
          setTemplateId((current) => current || list[0]?.id || "");
        }
      },
      () => undefined,
    );
    void investigations.listAll().then(
      (list) => {
        if (live) setCases(list);
      },
      () => undefined,
    );
    return () => {
      live = false;
    };
  }, [version, selectedId]);

  useEffect(() => {
    let live = true;
    setFindings([]);
    setEvidenceRows([]);
    setSelectedFindings([]);
    setSelectedEvidence([]);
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
    return () => {
      live = false;
    };
  }, [caseId]);

  function toggle(
    list: string[],
    setList: (next: string[]) => void,
    id: string,
  ) {
    setList(
      list.includes(id) ? list.filter((item) => item !== id) : [...list, id],
    );
  }

  if (selectedId) {
    return (
      <ReportDetail
        id={selectedId}
        onBack={() => {
          window.location.hash = "#/reports";
        }}
      />
    );
  }

  return (
    <section className="grid min-w-0 gap-4">
      <header className="flex flex-wrap items-end justify-between gap-3">
        <div>
          <p className="text-xs font-semibold tracking-wide text-workspace-emerald">
            REPORTS · FACTUAL RECORDS
          </p>
          <h1 className="text-3xl font-semibold tracking-tight">Reports</h1>
          <p className="text-sm text-workspace-secondary">
            Generate drafts from recorded findings, evidence, and verification
            outcomes; finalize immutable revisions and export them.
          </p>
        </div>
        <button
          type="button"
          className={primaryButton}
          onClick={() => {
            setGenerating(true);
            setError(undefined);
          }}
        >
          New report
        </button>
      </header>
      {error && !generating && <Feedback message={error} error />}
      <div className="overflow-x-auto rounded-xl border border-workspace-border">
        <table className="w-full min-w-[44rem] text-left text-xs">
          <thead className="bg-workspace-card">
            <tr>
              {[
                "Reference",
                "Title",
                "Template",
                "Status",
                "Revision",
                "Updated",
              ].map((value) => (
                <th key={value} scope="col" className="p-3">
                  {value}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {items.map((item) => (
              <tr key={item.id} className="border-t border-workspace-border">
                <td className="p-3 font-mono">
                  <a
                    href={`#/reports/${item.id}`}
                    className="font-semibold text-workspace-emerald hover:underline"
                  >
                    {item.reference}
                  </a>
                </td>
                <td className="p-3 font-semibold">{item.title}</td>
                <td className="p-3">
                  {item.templateId} v{item.templateVersion}
                </td>
                <td className="p-3">{reportStatusLabel(item.status)}</td>
                <td className="p-3">{item.currentRevision || "—"}</td>
                <td className="p-3">
                  {new Date(item.updatedAt).toLocaleString()}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
        {items.length === 0 && (
          <p className="p-4 text-sm text-workspace-secondary">
            No reports yet. Create a report from an investigation to populate
            sections and snapshots.
          </p>
        )}
      </div>

      {generating && (
        <WorkspaceDialog
          title="New report draft"
          description="Drafts include selected snapshots. Finalized revisions are immutable."
          close={() => !busy && setGenerating(false)}
          busy={busy}
        >
          <form
            className="grid gap-3 p-4 text-xs"
            onSubmit={(event) => {
              event.preventDefault();
              if (!templateId) return;
              setBusy(true);
              setError(undefined);
              void reports
                .generate({
                  investigationId: caseId || null,
                  templateId,
                  title: reportTitle.trim() || null,
                  findingIds: caseId ? selectedFindings : undefined,
                  evidenceIds: caseId ? selectedEvidence : undefined,
                })
                .then(
                  (created) => {
                    setGenerating(false);
                    setReportTitle("");
                    window.location.hash = `#/reports/${created.id}`;
                  },
                  (failure) =>
                    setError(
                      operationMessage(
                        failure,
                        "Could not generate the report.",
                      ),
                    ),
                )
                .finally(() => setBusy(false));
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
            <label className="grid gap-1">
              Template
              <WorkspaceSelect
                value={templateId}
                onChange={(event) => setTemplateId(event.target.value)}
              >
                {templates.map((template) => (
                  <option key={template.id} value={template.id}>
                    {template.name}
                  </option>
                ))}
              </WorkspaceSelect>
            </label>
            {selectedTemplate && (
              <p className="text-workspace-secondary">
                {selectedTemplate.description}
              </p>
            )}
            <label className="grid gap-1">
              Title (optional)
              <input
                className={fieldControl}
                maxLength={200}
                value={reportTitle}
                placeholder="Generated from template and investigation"
                onChange={(event) => setReportTitle(event.target.value)}
              />
            </label>
            {caseId && (
              <>
                <fieldset className="grid max-h-40 gap-1 overflow-auto rounded-lg border border-workspace-border p-2">
                  <legend>Findings to include</legend>
                  {findings.length === 0 && (
                    <p className="text-workspace-secondary">
                      This investigation has no findings.
                    </p>
                  )}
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
                <fieldset className="grid max-h-40 gap-1 overflow-auto rounded-lg border border-workspace-border p-2">
                  <legend>Evidence to include</legend>
                  {evidenceRows.length === 0 && (
                    <p className="text-workspace-secondary">
                      No evidence is associated with this investigation.
                    </p>
                  )}
                  {evidenceRows.map((item) => (
                    <label key={item.id} className="workspace-choice">
                      <input
                        type="checkbox"
                        checked={selectedEvidence.includes(item.id)}
                        onChange={() =>
                          toggle(selectedEvidence, setSelectedEvidence, item.id)
                        }
                      />
                      {item.reference} · {item.title} ({item.sensitivity})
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
                onClick={() => setGenerating(false)}
              >
                Cancel
              </button>
              <button type="submit" className={primaryButton} disabled={busy}>
                Generate draft
              </button>
            </div>
          </form>
        </WorkspaceDialog>
      )}
    </section>
  );
}
