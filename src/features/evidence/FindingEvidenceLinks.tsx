import { useEffect, useState } from "react";
import { secondaryButton } from "../../components/ui/WorkspaceButtons";
import {
  Feedback,
  WorkspaceSelect,
} from "../../components/ui/WorkspaceControls";
import { operationMessage } from "../database/service";
import {
  evidence,
  evidenceLabel,
  type EvidenceItem,
  type EvidenceReference,
} from "./service";

export function FindingEvidenceLinks({
  investigationId,
  findingId,
  writable,
}: {
  investigationId: string;
  findingId: string;
  writable: boolean;
}) {
  const [references, setReferences] = useState<EvidenceReference[]>([]);
  const [available, setAvailable] = useState<EvidenceItem[]>([]);
  const [selected, setSelected] = useState("");
  const [version, refresh] = useState(0);
  const [error, setError] = useState<string>();
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    let live = true;
    void evidence.findingReferences(investigationId, findingId).then(
      (result) => {
        if (live) setReferences(result);
      },
      (failure) => {
        if (live)
          setError(
            operationMessage(failure, "Could not load linked evidence."),
          );
      },
    );
    void evidence.list({ investigationId, limit: 100 }).then(
      (page) => {
        if (live) setAvailable(page.rows);
      },
      () => undefined,
    );
    return () => {
      live = false;
    };
  }, [investigationId, findingId, version]);

  const linkedIds = new Set(references.map((item) => item.evidenceId));
  const linkable = available.filter(
    (item) => !linkedIds.has(item.id) && !item.deletedAt,
  );

  async function link() {
    if (!selected) return;
    setBusy(true);
    setError(undefined);
    try {
      await evidence.linkFinding(selected, investigationId, findingId);
      setSelected("");
      refresh((value) => value + 1);
    } catch (failure) {
      setError(operationMessage(failure, "Could not link the evidence."));
    } finally {
      setBusy(false);
    }
  }

  async function unlink(evidenceId: string) {
    setBusy(true);
    setError(undefined);
    try {
      await evidence.unlinkFinding(evidenceId, investigationId, findingId);
      refresh((value) => value + 1);
    } catch (failure) {
      setError(operationMessage(failure, "Could not unlink the evidence."));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="grid gap-1.5 rounded-lg border border-workspace-border bg-workspace-elevated/40 p-2 text-xs">
      <p className="font-semibold">Linked evidence</p>
      {error && <Feedback message={error} error />}
      {references.length === 0 && (
        <p className="text-workspace-secondary">
          No evidence linked to this finding.
        </p>
      )}
      {references.map((reference) => (
        <div
          key={reference.id}
          className="flex flex-wrap items-center justify-between gap-2"
        >
          <span className="min-w-0 break-words">
            <a
              href={`#/evidence/${reference.evidenceId}`}
              className="font-mono font-semibold text-workspace-emerald hover:underline"
            >
              {reference.reference}
            </a>{" "}
            · {reference.title} ·{" "}
            <span className="text-workspace-secondary">
              {evidenceLabel(reference.integrityStatus)}
            </span>
          </span>
          {writable && (
            <button
              type="button"
              className={secondaryButton}
              disabled={busy}
              onClick={() => void unlink(reference.evidenceId)}
            >
              Unlink
            </button>
          )}
        </div>
      ))}
      {writable && linkable.length > 0 && (
        <div className="flex flex-wrap items-center gap-2">
          <WorkspaceSelect
            aria-label="Evidence to link"
            value={selected}
            onChange={(event) => setSelected(event.target.value)}
          >
            <option value="">Choose evidence to link</option>
            {linkable.map((item) => (
              <option key={item.id} value={item.id}>
                {item.reference} · {item.title} ({item.sensitivity})
              </option>
            ))}
          </WorkspaceSelect>
          <button
            type="button"
            className={secondaryButton}
            disabled={busy || !selected}
            onClick={() => void link()}
          >
            Link evidence
          </button>
        </div>
      )}
      <p className="text-workspace-muted">
        Linking records a reference only and never changes this finding's review
        status.
      </p>
    </div>
  );
}
