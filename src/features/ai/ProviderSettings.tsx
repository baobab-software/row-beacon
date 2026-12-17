import { useEffect, useState } from "react";
import {
  controlFocus,
  secondaryButton,
} from "../../components/ui/WorkspaceButtons";
import {
  Feedback,
  Field,
  WorkspaceDialog,
  WorkspaceSelect,
  fieldControl,
  primaryButton,
} from "../../components/ui/WorkspaceControls";
import { operationMessage } from "../database/service";
import {
  ai,
  providers,
  type Configuration,
  type Model,
  type Preferences,
  type Provider,
  type Usage,
} from "./service";

function initialPreferences(provider: Provider): Preferences {
  return {
    provider,
    label: providers[provider],
    endpoint: provider === "ollama" ? "http://127.0.0.1:11434" : "",
    enabled: true,
    defaultModel: "",
    format: provider === "ollama" ? "schema" : "json",
    stream: false,
    timeoutSeconds: 45,
    anthropicVersion: provider === "anthropic" ? "2023-06-01" : null,
  };
}

export function ModelList({
  models,
  onSelect,
}: {
  models: Model[];
  onSelect: (id: string) => void;
}) {
  return (
    <ul className="grid max-h-64 gap-1 overflow-y-auto rounded-xl border border-workspace-border p-2">
      {models.map((model) => (
        <li key={model.id}>
          <button
            type="button"
            className="grid w-full gap-0.5 rounded-lg p-2 text-left hover:bg-workspace-elevated disabled:opacity-55"
            disabled={model.text === false || model.status === "unavailable"}
            onClick={() => onSelect(model.id)}
          >
            <span className="break-all font-medium">{model.name}</span>
            <span className="break-all text-xs text-workspace-secondary">
              {[
                model.id,
                model.status,
                model.contextTokens
                  ? `${model.contextTokens.toLocaleString()} context tokens`
                  : undefined,
                model.text === false
                  ? "No text generation"
                  : model.text
                    ? "Text"
                    : undefined,
                model.structured ? "JSON Schema" : undefined,
                model.streaming ? "Streaming" : undefined,
              ]
                .filter(Boolean)
                .join(" · ")}
            </span>
          </button>
        </li>
      ))}
    </ul>
  );
}

function ProviderForm({
  configuration,
  onSaved,
}: {
  configuration?: Configuration;
  onSaved: () => Promise<void>;
}) {
  const [preferences, setPreferences] = useState<Preferences>(() => {
    if (!configuration) return initialPreferences("ollama");
    const {
      provider,
      label,
      endpoint,
      enabled,
      defaultModel,
      format,
      stream,
      timeoutSeconds,
      anthropicVersion,
      pricing,
    } = configuration;
    return {
      provider,
      label,
      endpoint,
      enabled,
      defaultModel,
      format,
      stream,
      timeoutSeconds,
      anthropicVersion,
      pricing,
    };
  });
  const [isDefault, setDefault] = useState(configuration?.isDefault ?? false);
  const [key, setKey] = useState("");
  const [clearKey, setClearKey] = useState(false);
  const [models, setModels] = useState<Model[]>([]);
  const [message, setMessage] = useState<{ text: string; error?: boolean }>();
  const [busy, setBusy] = useState(false);
  const [remove, setRemove] = useState(false);

  function update<K extends keyof Preferences>(
    field: K,
    value: Preferences[K],
  ) {
    setPreferences((current) => ({ ...current, [field]: value }));
  }

  async function action(work: () => Promise<void>) {
    setBusy(true);
    setMessage(undefined);
    try {
      await work();
    } catch (error) {
      setMessage({
        text: operationMessage(error, "The provider request failed."),
        error: true,
      });
    } finally {
      setBusy(false);
    }
  }

  return (
    <form
      className="grid min-w-0 gap-4"
      onSubmit={(event) => {
        event.preventDefault();
        void action(async () => {
          await ai.save({
            id: configuration?.id,
            revision: configuration?.revision,
            preferences,
            apiKey: key || undefined,
            clearKey,
            isDefault,
          });
          setKey("");
          setClearKey(false);
          await onSaved();
          setMessage({ text: "Provider saved." });
        });
      }}
    >
      <fieldset disabled={busy} className="grid min-w-0 gap-3 sm:grid-cols-2">
        <Field label="Provider">
          <WorkspaceSelect
            aria-label="Provider"
            value={preferences.provider}
            disabled={busy || Boolean(configuration)}
            onChange={(event) =>
              setPreferences(initialPreferences(event.target.value as Provider))
            }
          >
            {Object.entries(providers).map(([id, label]) => (
              <option key={id} value={id}>
                {label}
              </option>
            ))}
          </WorkspaceSelect>
        </Field>
        <Field label="Configuration name">
          <input
            className={fieldControl}
            required
            maxLength={100}
            value={preferences.label}
            onChange={(event) => update("label", event.target.value)}
          />
        </Field>
        {(preferences.provider === "custom" ||
          preferences.provider === "ollama") && (
          <div className="sm:col-span-2">
            <Field label="Base URL">
              <input
                className={fieldControl}
                type="url"
                placeholder="https://provider.example/v1"
                value={preferences.endpoint}
                onChange={(event) => update("endpoint", event.target.value)}
              />
            </Field>
          </div>
        )}
        {preferences.provider === "anthropic" && (
          <Field label="Anthropic API version">
            <input
              className={fieldControl}
              required
              value={preferences.anthropicVersion ?? ""}
              onChange={(event) =>
                update("anthropicVersion", event.target.value)
              }
            />
          </Field>
        )}
        <Field label="API key">
          <input
            className={fieldControl}
            type="password"
            autoComplete="off"
            maxLength={4096}
            disabled={clearKey}
            placeholder={
              configuration?.hasKey
                ? "Stored in system keyring"
                : "Enter API key"
            }
            value={key}
            onChange={(event) => setKey(event.target.value)}
          />
        </Field>
        <Field label="Default model ID">
          <input
            className={fieldControl}
            maxLength={200}
            value={preferences.defaultModel}
            onChange={(event) => update("defaultModel", event.target.value)}
          />
        </Field>
        <Field label="Structured output">
          <WorkspaceSelect
            aria-label="Structured output"
            disabled={busy}
            value={preferences.format}
            onChange={(event) =>
              update("format", event.target.value as Preferences["format"])
            }
          >
            <option value="json">Validated JSON from prompt</option>
            <option value="schema">Provider JSON Schema support</option>
          </WorkspaceSelect>
        </Field>
        <Field label="Timeout in seconds">
          <input
            className={fieldControl}
            type="number"
            min={5}
            max={120}
            required
            value={preferences.timeoutSeconds}
            onChange={(event) =>
              update("timeoutSeconds", event.target.valueAsNumber)
            }
          />
        </Field>
        <div className="flex flex-wrap gap-3 sm:col-span-2">
          <label className="flex items-center gap-2 text-xs text-workspace-secondary">
            <input
              type="checkbox"
              className={`cursor-pointer accent-workspace-emerald disabled:opacity-45 ${controlFocus}`}
              checked={preferences.enabled}
              onChange={(event) => {
                update("enabled", event.target.checked);
                if (!event.target.checked) setDefault(false);
              }}
            />{" "}
            Enabled
          </label>
          <label className="flex items-center gap-2 text-xs text-workspace-secondary">
            <input
              type="checkbox"
              className={`cursor-pointer accent-workspace-emerald disabled:opacity-45 ${controlFocus}`}
              checked={isDefault}
              disabled={!preferences.enabled}
              onChange={(event) => setDefault(event.target.checked)}
            />{" "}
            Default provider
          </label>
          <label className="flex items-center gap-2 text-xs text-workspace-secondary">
            <input
              type="checkbox"
              className={`cursor-pointer accent-workspace-emerald disabled:opacity-45 ${controlFocus}`}
              checked={preferences.stream}
              onChange={(event) => update("stream", event.target.checked)}
            />{" "}
            Stream responses
          </label>
          {configuration?.hasKey && (
            <label className="flex items-center gap-2 text-xs text-workspace-secondary">
              <input
                type="checkbox"
                className={`cursor-pointer accent-workspace-emerald disabled:opacity-45 ${controlFocus}`}
                checked={clearKey}
                onChange={(event) => {
                  setClearKey(event.target.checked);
                  setKey("");
                }}
              />{" "}
              Remove saved key
            </label>
          )}
        </div>
        <label className="flex items-center gap-2 text-xs text-workspace-secondary sm:col-span-2">
          <input
            type="checkbox"
            className={`cursor-pointer accent-workspace-emerald disabled:opacity-45 ${controlFocus}`}
            checked={Boolean(preferences.pricing)}
            onChange={(event) =>
              update(
                "pricing",
                event.target.checked
                  ? {
                      model: preferences.defaultModel,
                      inputPerMillion: 0,
                      outputPerMillion: 0,
                    }
                  : null,
              )
            }
          />{" "}
          Estimate costs using model pricing I enter
        </label>
        {preferences.pricing && (
          <>
            <div className="sm:col-span-2">
              <Field label="Model ID for these rates">
                <input
                  className={fieldControl}
                  required
                  value={preferences.pricing.model}
                  onChange={(event) =>
                    update("pricing", {
                      ...preferences.pricing!,
                      model: event.target.value,
                    })
                  }
                />
              </Field>
            </div>
            <Field label="USD per million input tokens">
              <input
                className={fieldControl}
                required
                type="number"
                min={0}
                step="any"
                value={preferences.pricing.inputPerMillion}
                onChange={(event) =>
                  update("pricing", {
                    ...preferences.pricing!,
                    inputPerMillion: event.target.valueAsNumber,
                  })
                }
              />
            </Field>
            <Field label="USD per million output tokens">
              <input
                className={fieldControl}
                required
                type="number"
                min={0}
                step="any"
                value={preferences.pricing.outputPerMillion}
                onChange={(event) =>
                  update("pricing", {
                    ...preferences.pricing!,
                    outputPerMillion: event.target.valueAsNumber,
                  })
                }
              />
            </Field>
          </>
        )}
      </fieldset>
      <div className="flex flex-wrap gap-2">
        <button type="submit" className={primaryButton} disabled={busy}>
          Save provider
        </button>
        {configuration && (
          <>
            <button
              type="button"
              className={secondaryButton}
              disabled={busy}
              onClick={() =>
                void action(async () => {
                  setModels([]);
                  const discovered = await ai.discover(configuration);
                  setModels(discovered);
                  setMessage({
                    text: `Connected to the saved endpoint. ${discovered.length} models found.`,
                  });
                })
              }
            >
              Test and discover saved models
            </button>
            <button
              type="button"
              className={secondaryButton}
              disabled={
                busy || !configuration.enabled || !configuration.defaultModel
              }
              onClick={() =>
                void action(async () => {
                  await ai.generate(
                    {
                      id: crypto.randomUUID(),
                      configurationId: configuration.id,
                      consentRevision: configuration.revision,
                      task: "text",
                      model: configuration.defaultModel,
                      includeSchema: false,
                      messages: [
                        {
                          role: "user",
                          content:
                            "Reply with a short greeting for a RowBeacon connectivity test.",
                        },
                      ],
                    },
                    () => {},
                  );
                  await onSaved();
                  setMessage({
                    text: "The saved model responded to a synthetic test prompt.",
                  });
                })
              }
            >
              Send test prompt to saved model
            </button>
            <button
              type="button"
              className={secondaryButton}
              disabled={busy}
              onClick={() => setRemove(true)}
            >
              Remove provider
            </button>
          </>
        )}
      </div>
      {message && <Feedback message={message.text} error={message.error} />}
      {models.length > 0 && (
        <ModelList
          models={models}
          onSelect={(model) => update("defaultModel", model)}
        />
      )}
      {remove && configuration && (
        <WorkspaceDialog
          title={`Remove ${configuration.label}?`}
          close={() => setRemove(false)}
        >
          <div className="flex justify-end gap-2 p-4">
            <button
              type="button"
              className={secondaryButton}
              onClick={() => setRemove(false)}
            >
              Cancel
            </button>
            <button
              type="button"
              className={primaryButton}
              disabled={busy}
              onClick={() =>
                void action(async () => {
                  await ai.remove(configuration.id);
                  setRemove(false);
                  await onSaved();
                })
              }
            >
              Remove
            </button>
          </div>
        </WorkspaceDialog>
      )}
    </form>
  );
}

function ProviderUsage({ usage }: { usage: Usage }) {
  return (
    <section className="grid gap-2">
      <h3 className="text-lg font-semibold">Usage</h3>
      <p className="text-xs text-workspace-secondary">
        Token counts depend on provider reporting. Estimates use your model
        rates and may differ from your bill.
      </p>
      {usage.totals.length === 0 && <p>No AI requests in this workspace.</p>}
      {usage.totals.map((total, index) => (
        <p key={index}>
          {total.providerLabel} · {total.requests} requests · {total.errors}{" "}
          errors · {total.inputTokens ?? "—"} input tokens ·{" "}
          {total.outputTokens ?? "—"} output tokens ·{" "}
          {(total.durationMs / 1000).toFixed(1)} s total
          {total.estimatedCostUsd != null &&
            ` · $ ${total.estimatedCostUsd.toFixed(6)} estimated`}
        </p>
      ))}
      {usage.recent.length > 0 && (
        <details className="rounded-lg border border-workspace-border p-3">
          <summary>Recent requests</summary>
          <ul className="mt-2 grid gap-2">
            {usage.recent.map((entry, index) => (
              <li key={index} className="break-all">
                {new Date(entry.requestedAt).toLocaleString()} ·{" "}
                {entry.providerLabel} · {entry.model} · {entry.durationMs} ms ·{" "}
                {entry.inputTokens ?? "—"} in / {entry.outputTokens ?? "—"} out
                · {entry.errorCode ?? "Completed"}
                {entry.httpStatus != null && ` · HTTP ${entry.httpStatus}`}
                {entry.estimatedCostUsd != null &&
                  ` · $ ${entry.estimatedCostUsd.toFixed(6)} estimated`}
              </li>
            ))}
          </ul>
        </details>
      )}
    </section>
  );
}

export function ProviderSettings() {
  const [data, setData] = useState<{
    configurations: Configuration[];
    usage: Usage;
  }>();
  const [selected, setSelected] = useState("");
  const [error, setError] = useState<string>();
  const configuration = data?.configurations.find(
    (entry) => entry.id === selected,
  );

  async function load() {
    const [configurations, usage] = await Promise.all([
      ai.configurations(),
      ai.usage(),
    ]);
    setData({ configurations, usage });
    return configurations;
  }

  useEffect(() => {
    let active = true;
    void Promise.all([ai.configurations(), ai.usage()]).then(
      ([configurations, usage]) => {
        if (active) {
          setData({ configurations, usage });
          setSelected(configurations[0]?.id ?? "");
        }
      },
      (error) => {
        if (active)
          setError(operationMessage(error, "Could not load AI settings."));
      },
    );
    return () => {
      active = false;
    };
  }, []);

  if (!data)
    return error ? (
      <Feedback message={error} error />
    ) : (
      <p role="status">Loading AI settings…</p>
    );

  return (
    <>
      <Field label="Configuration">
        <WorkspaceSelect
          aria-label="Configuration"
          value={configuration?.id ?? ""}
          onChange={(event) => setSelected(event.target.value)}
        >
          <option value="">Add a provider</option>
          {data.configurations.map((entry) => (
            <option key={entry.id} value={entry.id}>
              {entry.label} · {entry.local ? "Loopback" : "Remote"}
              {entry.enabled ? "" : " · Disabled"}
            </option>
          ))}
        </WorkspaceSelect>
      </Field>
      <ProviderForm
        key={configuration?.id ?? "new"}
        configuration={configuration}
        onSaved={async () => {
          const refreshed = await load();
          if (
            configuration &&
            !refreshed.some((entry) => entry.id === configuration.id)
          )
            setSelected("");
          if (!configuration)
            setSelected(
              refreshed.find(
                (entry) =>
                  !data.configurations.some((old) => old.id === entry.id),
              )?.id ?? "",
            );
        }}
      />
      <ProviderUsage usage={data.usage} />
    </>
  );
}
