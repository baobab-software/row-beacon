import { useEffect, useState } from "react";
import {
  Feedback,
  Field,
  fieldControl,
  primaryButton,
} from "../../components/ui/WorkspaceControls";
import { operationMessage } from "../database/service";
import { automation, type AutomationPolicy } from "./service";

export function AutomationPolicyForm({ workspaceId }: { workspaceId: string }) {
  const [policy, setPolicy] = useState<AutomationPolicy>();
  const [busy, setBusy] = useState(false);
  const [feedback, setFeedback] = useState<{
    message: string;
    error?: boolean;
  }>();
  useEffect(() => {
    let live = true;
    void automation.policy().then(
      (value) => {
        if (live) setPolicy(value);
      },
      (failure) => {
        if (live)
          setFeedback({
            message: operationMessage(
              failure,
              "Could not load automation limits.",
            ),
            error: true,
          });
      },
    );
    return () => {
      live = false;
    };
  }, [workspaceId]);

  return (
    <details className="rounded-xl border border-workspace-border p-3">
      <summary className="cursor-pointer font-semibold">
        Execution limits and retention
      </summary>
      {feedback && (
        <Feedback message={feedback.message} error={feedback.error} />
      )}
      {policy && (
        <form
          className="mt-3 grid gap-3"
          onSubmit={(event) => {
            event.preventDefault();
            setBusy(true);
            void automation
              .policy(policy)
              .then(
                (value) => {
                  setPolicy(value);
                  setFeedback({ message: "Automation policy saved." });
                },
                (failure) =>
                  setFeedback({
                    message: operationMessage(
                      failure,
                      "Could not save automation limits.",
                    ),
                    error: true,
                  }),
              )
              .finally(() => setBusy(false));
          }}
        >
          <div className="grid gap-2 sm:grid-cols-2">
            <Field label="Concurrent runs in this workspace">
              <input
                required
                min={1}
                max={4}
                type="number"
                className={fieldControl}
                value={policy.concurrentRuns}
                onChange={(event) =>
                  setPolicy({
                    ...policy,
                    concurrentRuns: Number(event.target.value),
                  })
                }
              />
            </Field>
            <Field label="Execution history retention (days)">
              <input
                required
                min={7}
                max={3650}
                type="number"
                className={fieldControl}
                value={policy.historyDays}
                onChange={(event) =>
                  setPolicy({
                    ...policy,
                    historyDays: Number(event.target.value),
                  })
                }
              />
            </Field>
            <Field label="Managed automation evidence limit (MiB)">
              <input
                required
                min={1}
                max={1024}
                type="number"
                className={fieldControl}
                value={policy.evidenceLimitMib}
                onChange={(event) =>
                  setPolicy({
                    ...policy,
                    evidenceLimitMib: Number(event.target.value),
                  })
                }
              />
            </Field>
            <Field label="Unlinked evidence retention (days)">
              <input
                min={7}
                max={3650}
                type="number"
                className={fieldControl}
                placeholder="Keep indefinitely"
                value={policy.evidenceDays ?? ""}
                onChange={(event) =>
                  setPolicy({
                    ...policy,
                    evidenceDays: event.target.value
                      ? Number(event.target.value)
                      : null,
                  })
                }
              />
            </Field>
          </div>
          <p className="text-xs text-workspace-secondary">
            Each database connection runs one workflow at a time. Evidence
            expiry removes expired automation captures that are free of finding,
            report, and derivation references.
          </p>
          <button className={`w-fit ${primaryButton}`} disabled={busy}>
            Save automation limits
          </button>
        </form>
      )}
    </details>
  );
}
