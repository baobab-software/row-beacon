import { useEffect, useState } from "react";
import {
  Field,
  Feedback,
  fieldControl,
  primaryButton,
} from "../../components/ui/WorkspaceControls";
import { secondaryButton } from "../../components/ui/WorkspaceButtons";
import { useDatabaseWorkspace } from "../database/context";
import { operationMessage } from "../database/service";
import {
  events,
  automation,
  type Delivery,
  type NotificationPreferences,
  type Playbook,
  type Webhook,
} from "./service";
import { OptionField, severities } from "./PlaybookBuilder";

function toggle(values: string[], value: string, checked: boolean) {
  return checked
    ? [...values, value]
    : values.filter((entry) => entry !== value);
}

export function NotificationSettings({
  books,
  rules,
}: {
  books: Playbook[];
  rules: [string, string][];
}) {
  const { profiles } = useDatabaseWorkspace();
  const [prefs, setPrefs] = useState<NotificationPreferences>();
  const [hook, setHook] = useState<Webhook>({
    enabled: false,
    endpoint: "",
    events: ["incident.detected"],
    hasSecret: false,
    authMode: "bearer",
  });
  const [history, setHistory] = useState<Delivery[]>([]);
  const [token, setToken] = useState("");
  const [clear, setClear] = useState(false);
  const [busy, setBusy] = useState(false);
  const [feedback, setFeedback] = useState<{
    message: string;
    error?: boolean;
  }>();
  useEffect(() => {
    let live = true;
    void Promise.all([
      automation.preferences(),
      automation.webhook(),
      automation.deliveryHistory(),
    ]).then(
      ([preferences, webhook, history]) => {
        if (live) {
          setPrefs(preferences);
          if (webhook) setHook(webhook);
          setHistory(history);
        }
      },
      (error) => {
        if (live)
          setFeedback({
            message: operationMessage(
              error,
              "Could not load notification settings.",
            ),
            error: true,
          });
      },
    );
    return () => {
      live = false;
    };
  }, []);
  async function action(work: () => Promise<void>, message: string) {
    setBusy(true);
    setFeedback(undefined);
    try {
      await work();
      setFeedback({ message });
    } catch (error) {
      setFeedback({
        message: operationMessage(
          error,
          "Could not save notification settings.",
        ),
        error: true,
      });
    } finally {
      setBusy(false);
    }
  }
  return (
    <details className="grid gap-3 rounded-xl border border-workspace-border p-3">
      <summary className="cursor-pointer font-semibold">
        Notification preferences and webhooks
      </summary>
      {feedback && (
        <Feedback message={feedback.message} error={feedback.error} />
      )}
      {prefs && (
        <form
          className="mt-3 grid gap-3"
          onSubmit={(event) => {
            event.preventDefault();
            void action(async () => {
              setPrefs(await automation.preferences(prefs));
            }, "Desktop preferences saved.");
          }}
        >
          <h3 className="font-semibold">Desktop notifications</h3>
          <label className="workspace-choice">
            <input
              type="checkbox"
              checked={prefs.desktopEnabled}
              onChange={(event) =>
                setPrefs({ ...prefs, desktopEnabled: event.target.checked })
              }
            />
            Show desktop notifications when supported
          </label>
          <div className="grid gap-2 sm:grid-cols-2">
            <OptionField
              label="Playbook filter"
              value={prefs.playbookId ?? ""}
              choices={[
                ["", "All playbooks"],
                ...books.map((book): [string, string] => [
                  book.id,
                  book.definition.name,
                ]),
              ]}
              onChange={(id) =>
                setPrefs({ ...prefs, playbookId: id || undefined })
              }
            />
            <OptionField
              label="Connection filter"
              value={prefs.connectionId ?? ""}
              choices={[
                ["", "All connections"],
                ...profiles.map((profile): [string, string] => [
                  profile.id,
                  profile.name,
                ]),
              ]}
              onChange={(id) =>
                setPrefs({ ...prefs, connectionId: id || undefined })
              }
            />
          </div>
          <OptionField
            label="Monitoring rule filter"
            value={prefs.ruleId ?? ""}
            choices={[["", "All monitoring rules"], ...rules]}
            onChange={(ruleId) =>
              setPrefs({ ...prefs, ruleId: ruleId || undefined })
            }
          />
          <fieldset className="flex flex-wrap gap-2">
            <legend>Severities</legend>
            {severities.map((severity) => (
              <label className="workspace-choice" key={severity}>
                <input
                  type="checkbox"
                  checked={prefs.severities.includes(severity)}
                  onChange={(event) =>
                    setPrefs({
                      ...prefs,
                      severities: toggle(
                        prefs.severities,
                        severity,
                        event.target.checked,
                      ),
                    })
                  }
                />
                {severity}
              </label>
            ))}
          </fieldset>
          <fieldset className="flex flex-wrap gap-2">
            <legend>Events</legend>
            {events.map((key) => (
              <label className="workspace-choice" key={key}>
                <input
                  type="checkbox"
                  checked={prefs.events.includes(key)}
                  onChange={(event) =>
                    setPrefs({
                      ...prefs,
                      events: toggle(prefs.events, key, event.target.checked),
                    })
                  }
                />
                {key.replace(/[._]/g, " ")}
              </label>
            ))}
          </fieldset>
          <button className={`w-fit ${primaryButton}`} disabled={busy}>
            Save desktop preferences
          </button>
        </form>
      )}
      <form
        className="mt-4 grid gap-3 border-t border-workspace-border pt-3"
        onSubmit={(event) => {
          event.preventDefault();
          void action(async () => {
            const saved = await automation.webhook({
              endpoint: hook.endpoint,
              enabled: hook.enabled,
              events: hook.events,
              bearerToken: token || undefined,
              clearToken: clear,
              authMode: hook.authMode,
            });
            if (saved) setHook(saved);
            setToken("");
            setClear(false);
          }, "Webhook preferences saved.");
        }}
      >
        <h3 className="font-semibold">Outgoing webhook</h3>
        <p className="text-xs text-workspace-secondary">
          The saved HTTPS endpoint receives selected event names, timestamps and
          local identifiers.
        </p>
        <Field label="Public HTTPS endpoint">
          <input
            required
            type="url"
            maxLength={512}
            className={fieldControl}
            value={hook.endpoint}
            onChange={(event) =>
              setHook({ ...hook, endpoint: event.target.value })
            }
          />
        </Field>
        <OptionField
          label="Webhook authentication"
          value={hook.authMode}
          choices={[
            ["bearer", "Bearer token (optional)"],
            ["hmac_sha256", "HMAC-SHA256 signature"],
          ]}
          onChange={(authMode) => {
            setToken("");
            setHook({ ...hook, authMode: authMode as Webhook["authMode"] });
          }}
        />
        <Field
          label={
            hook.authMode === "hmac_sha256"
              ? "Signing secret (32 characters or more)"
              : hook.hasSecret
                ? "Replace saved bearer token"
                : "Bearer token (optional)"
          }
        >
          <input
            type="password"
            autoComplete="off"
            className={fieldControl}
            disabled={clear}
            value={token}
            onChange={(event) => setToken(event.target.value)}
          />
        </Field>
        {hook.hasSecret && (
          <label className="workspace-choice">
            <input
              type="checkbox"
              checked={clear}
              onChange={(event) => {
                setClear(event.target.checked);
                setToken("");
              }}
            />
            Clear saved secret
          </label>
        )}
        <label className="workspace-choice">
          <input
            type="checkbox"
            checked={hook.enabled}
            onChange={(event) =>
              setHook({ ...hook, enabled: event.target.checked })
            }
          />
          Enable delivery to this endpoint
        </label>
        <fieldset className="flex flex-wrap gap-2">
          <legend>Permitted webhook events</legend>
          {events.map((key) => (
            <label className="workspace-choice" key={key}>
              <input
                type="checkbox"
                checked={hook.events.includes(key)}
                onChange={(event) =>
                  setHook({
                    ...hook,
                    events: toggle(hook.events, key, event.target.checked),
                  })
                }
              />
              {key.replace(/[._]/g, " ")}
            </label>
          ))}
        </fieldset>
        <div className="flex flex-wrap gap-2">
          <button className={primaryButton} disabled={busy}>
            Save webhook
          </button>
          <button
            type="button"
            className={secondaryButton}
            disabled={busy}
            onClick={() =>
              void action(async () => {
                await automation.testWebhook();
                setHistory(await automation.deliveryHistory());
              }, "Synthetic delivery queued for the saved endpoint.")
            }
          >
            Test saved endpoint
          </button>
          <button
            type="button"
            className={secondaryButton}
            disabled={busy}
            onClick={() =>
              void action(
                async () => setHistory(await automation.deliveryHistory()),
                "Delivery history refreshed.",
              )
            }
          >
            Refresh deliveries
          </button>
        </div>
        {history.length > 0 && (
          <ul className="grid gap-1 text-xs text-workspace-secondary">
            {history.map((entry) => (
              <li key={entry.id}>
                {entry.id.slice(0, 8)} · {entry.status} · {entry.attempts}{" "}
                attempts
                {entry.httpStatus != null && ` · HTTP ${entry.httpStatus}`}
              </li>
            ))}
          </ul>
        )}
      </form>
    </details>
  );
}
