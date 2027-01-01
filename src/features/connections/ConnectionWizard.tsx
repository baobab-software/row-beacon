import { open } from "@tauri-apps/plugin-dialog";
import {
  ArrowLeft,
  ArrowRight,
  Check,
  FolderOpen,
  Plug,
  Save,
} from "lucide-react";
import { useState, type FormEvent } from "react";
import { secondaryButton } from "../../components/ui/WorkspaceButtons";
import {
  Feedback,
  Field,
  fieldControl,
  primaryButton,
  WorkspaceDialog,
  WorkspaceSelect,
} from "../../components/ui/WorkspaceControls";
import { useDatabaseWorkspace, type WizardRequest } from "../database/context";
import {
  emptyConfig,
  engines,
  usesMysqlProtocol,
  environmentOptions,
  environments,
  importConnectionUrl,
  connectionLocation,
} from "../database/engines";
import { databaseService, operationMessage } from "../database/service";
import type {
  ConnectionConfig,
  ConnectionInput,
  ConnectionProfile,
  Engine,
  SslMode,
} from "../database/types";

const steps = ["Database", "Details", "Test", "Save"] as const;

interface WizardProps {
  request: WizardRequest;
  close: () => void;
  onSaved: (profile: ConnectionProfile, connect: boolean) => Promise<void>;
}

function initialInput(request: WizardRequest): ConnectionInput {
  if (!("profile" in request))
    return {
      config: emptyConfig(),
      name: "",
      environment: "development",
      rememberPassword: true,
    };
  const { profile, mode } = request;
  return {
    id: mode === "edit" ? profile.id : undefined,
    config: { ...profile.config },
    name: mode === "edit" ? profile.name : `${profile.name.slice(0, 95)} copy`,
    environment: profile.environment,
    color: profile.color ?? undefined,
    description:
      mode === "edit" ? (profile.description ?? undefined) : undefined,
    rememberPassword: mode === "edit" ? profile.hasSavedPassword : true,
  };
}

export function ConnectionWizard({ request, close, onSaved }: WizardProps) {
  const [input, setInput] = useState(() => initialInput(request));
  const [step, setStep] = useState("profile" in request ? 1 : 0);
  const [url, setUrl] = useState(request.mode === "import" ? "" : undefined);
  const [notice, setNotice] = useState("");
  const [error, setError] = useState("");
  const [pending, setPending] = useState<"test" | "save" | null>(null);
  const { engines: definitions } = useDatabaseWorkspace();
  const config = input.config;
  const definition = definitions.find(({ id }) => id === config.engine);
  const canContinue =
    url !== undefined
      ? definitions.some(
          ({ capabilities }) => capabilities.supportsConnectionUrl,
        )
      : Boolean(definition?.available);
  const engine = engines[config.engine];
  const sqlite = config.engine === "sqlite";
  const title = request.mode === "edit" ? "Edit Connection" : "New Connection";
  const canReusePassword =
    request.mode === "edit" &&
    request.profile.config.engine === config.engine &&
    request.profile.config.host === config.host &&
    request.profile.config.port === config.port &&
    request.profile.config.username === config.username &&
    request.profile.config.sslMode === config.sslMode;

  function updateConfig(changes: Partial<ConnectionConfig>) {
    setInput((current) => ({
      ...current,
      config: { ...current.config, ...changes },
    }));
    setNotice("");
    setError("");
  }

  function chooseEngine(next: Engine) {
    if (next === config.engine) return;
    setInput((current) => ({
      ...current,
      config: emptyConfig(next),
      password: "",
    }));
    setNotice("");
  }

  function goTo(next: number) {
    setError("");
    setStep(next);
  }

  function submittedInput(): ConnectionInput {
    return {
      ...input,
      config: sqlite
        ? { ...emptyConfig("sqlite"), filePath: config.filePath.trim() }
        : {
            ...config,
            host: config.host.trim(),
            database: config.database.trim(),
            username: config.username.trim(),
            filePath: "",
          },
      password: sqlite
        ? undefined
        : (input.password ?? (canReusePassword ? undefined : "")),
    };
  }

  async function test() {
    if (pending || !definition?.available) return;
    setPending("test");
    setError("");
    setNotice("");
    const { id, config, password } = submittedInput();
    try {
      const result = await databaseService.test({ id, config, password });
      if (!result.success) {
        setError(result.error?.message ?? "The connection test failed.");
        return;
      }
      const details = [
        result.serverVersion,
        result.sslStatus ? `SSL ${result.sslStatus}` : undefined,
      ].filter(Boolean);
      setNotice(
        `Connection successful · ${result.connectionLatencyMs} ms${
          details.length ? ` · ${details.join(" · ")}` : ""
        }`,
      );
    } catch (failure) {
      setError(operationMessage(failure, "The connection test failed."));
    } finally {
      setPending(null);
    }
  }

  async function save(connect: boolean) {
    if (pending || !definition?.available) return;
    if (!input.name.trim()) {
      setError("Enter a name for this connection.");
      return;
    }
    setPending("save");
    setError("");
    try {
      const profile = await databaseService.save(submittedInput());
      await onSaved(profile, connect);
    } catch (failure) {
      setError(operationMessage(failure, "Could not save this connection."));
    } finally {
      setPending(null);
    }
  }

  async function submit(event: FormEvent) {
    event.preventDefault();
    if (!canContinue) return;
    if (url !== undefined) {
      try {
        setInput(await importConnectionUrl(url));
        setUrl(undefined);
        goTo(1);
      } catch (failure) {
        setError(
          operationMessage(
            failure,
            "Enter a valid PostgreSQL, MySQL or MariaDB connection URL.",
          ),
        );
      }
    } else if (step < 3) {
      goTo(step + 1);
    } else {
      await save(false);
    }
  }

  async function browse() {
    try {
      const path = await open({
        title: "Choose a SQLite database",
        multiple: false,
        directory: false,
      });
      if (typeof path === "string") updateConfig({ filePath: path });
    } catch {
      setError(
        "Could not open the file picker. Enter the database file path instead.",
      );
    }
  }

  return (
    <WorkspaceDialog
      title={url !== undefined ? "Import from URL" : title}
      description="Configure a database connection in your local workspace."
      close={close}
      busy={pending !== null}
    >
      <form onSubmit={submit}>
        {url === undefined && (
          <ol
            aria-label="Connection setup steps"
            className="grid grid-cols-4 border-b border-workspace-border px-2 sm:px-5"
          >
            {steps.map((label, index) => (
              <li
                key={label}
                aria-current={step === index ? "step" : undefined}
                className={`flex min-w-0 items-center justify-center gap-1 border-b-2 py-3 text-center text-[10px] font-semibold sm:gap-1.5 sm:text-xs ${step === index ? "border-workspace-accent text-workspace-text" : "border-transparent text-workspace-muted"}`}
              >
                <span
                  className={
                    step >= index ? "text-workspace-emerald" : undefined
                  }
                >
                  {String(index + 1).padStart(2, "0")}
                </span>{" "}
                {label}
              </li>
            ))}
          </ol>
        )}
        <div className="grid gap-4 px-5 py-5">
          {url !== undefined ? (
            <Field label="Database URL">
              <input
                autoFocus
                type="password"
                autoComplete="off"
                required
                value={url}
                onChange={(event) => setUrl(event.target.value)}
                className={fieldControl}
                placeholder="postgresql://… / mysql://… / mariadb://…"
              />
            </Field>
          ) : step === 0 ? (
            <fieldset>
              <legend className="mb-3 text-sm font-semibold">
                Choose a database engine
              </legend>
              <div className="grid gap-2 sm:grid-cols-2">
                {definitions.map(({ id: key, available, label }) => {
                  return (
                    <label
                      key={key}
                      aria-disabled={!available}
                      className="workspace-choice"
                    >
                      <input
                        type="radio"
                        name="engine"
                        value={key}
                        disabled={!available}
                        checked={config.engine === key}
                        onChange={() => chooseEngine(key)}
                      />
                      <span className="grid gap-0.5">
                        <span className="flex min-w-0 items-center gap-2 font-semibold">
                          <img
                            src={engines[key].logo}
                            alt=""
                            className="size-5 shrink-0 object-contain"
                          />
                          <span className="min-w-0 break-words">{label}</span>
                        </span>
                        {!available && (
                          <span className="text-[11px] text-workspace-muted">
                            Coming soon
                          </span>
                        )}
                      </span>
                    </label>
                  );
                })}
              </div>
            </fieldset>
          ) : step === 1 ? (
            sqlite ? (
              <Field label="SQLite database file">
                <span className="flex min-w-0 gap-2">
                  <input
                    autoFocus
                    required
                    value={config.filePath}
                    onChange={(event) =>
                      updateConfig({ filePath: event.target.value })
                    }
                    placeholder="Path to an existing database file"
                    className={`flex-1 ${fieldControl}`}
                  />
                  <button
                    type="button"
                    onClick={() => void browse()}
                    className={secondaryButton}
                  >
                    <FolderOpen size={15} /> Browse
                  </button>
                </span>
              </Field>
            ) : (
              <>
                <div className="grid grid-cols-[minmax(0,1fr)_7rem] gap-3">
                  <Field label="Host">
                    <input
                      autoFocus
                      required
                      value={config.host}
                      onChange={(event) =>
                        updateConfig({ host: event.target.value })
                      }
                      placeholder="localhost"
                      className={fieldControl}
                    />
                  </Field>
                  <Field label="Port">
                    <input
                      type="number"
                      min={1}
                      max={65535}
                      value={config.port ?? ""}
                      placeholder={String(engine.port)}
                      onChange={(event) =>
                        updateConfig({
                          port: event.target.value
                            ? event.target.valueAsNumber
                            : null,
                        })
                      }
                      className={fieldControl}
                    />
                  </Field>
                </div>
                <Field label="Database">
                  <input
                    required={usesMysqlProtocol(config.engine)}
                    value={config.database}
                    onChange={(event) =>
                      updateConfig({ database: event.target.value })
                    }
                    placeholder={
                      usesMysqlProtocol(config.engine)
                        ? "Database name"
                        : "Default database"
                    }
                    className={fieldControl}
                  />
                </Field>
                <div className="grid gap-3 sm:grid-cols-2">
                  <Field label="Username">
                    <input
                      required
                      autoComplete="off"
                      value={config.username}
                      onChange={(event) =>
                        updateConfig({ username: event.target.value })
                      }
                      className={fieldControl}
                    />
                  </Field>
                  <Field label="Password">
                    <input
                      type="password"
                      autoComplete="new-password"
                      value={input.password ?? ""}
                      placeholder={
                        canReusePassword && request.profile.hasSavedPassword
                          ? "Keep saved password"
                          : "Database password"
                      }
                      onChange={(event) => {
                        setInput({ ...input, password: event.target.value });
                        setNotice("");
                      }}
                      className={fieldControl}
                    />
                  </Field>
                </div>
                {definition?.capabilities.supportsSsl && (
                  <Field label="TLS / SSL">
                    <WorkspaceSelect
                      value={config.sslMode}
                      onChange={(event) =>
                        updateConfig({ sslMode: event.target.value as SslMode })
                      }
                    >
                      <option value="verify-full">
                        Verify certificate and hostname (recommended)
                      </option>
                      <option value="verify-ca">
                        Verify certificate authority only
                      </option>
                      <option value="require">
                        Require encryption without verification
                      </option>
                      <option value="prefer">
                        Prefer encryption, allow plaintext fallback
                      </option>
                      <option value="disable">Disable TLS</option>
                    </WorkspaceSelect>
                  </Field>
                )}
                {definition?.available && (
                  <div className="grid grid-cols-2 gap-3">
                    <Field label="Connection timeout (seconds)">
                      <input
                        type="number"
                        className={fieldControl}
                        min={1}
                        max={120}
                        value={
                          config.connectionTimeoutMs
                            ? config.connectionTimeoutMs / 1000
                            : ""
                        }
                        onChange={(event) =>
                          updateConfig({
                            connectionTimeoutMs:
                              Number(event.target.value) * 1000,
                          })
                        }
                      />
                    </Field>
                    <Field label="Query timeout (seconds)">
                      <input
                        type="number"
                        className={fieldControl}
                        min={1}
                        max={120}
                        value={
                          config.queryTimeoutMs
                            ? config.queryTimeoutMs / 1000
                            : ""
                        }
                        onChange={(event) =>
                          updateConfig({
                            queryTimeoutMs: Number(event.target.value) * 1000,
                          })
                        }
                      />
                    </Field>
                  </div>
                )}
                <label className="workspace-choice">
                  <input
                    type="checkbox"
                    checked={
                      config.readOnly || input.environment === "production"
                    }
                    disabled={
                      input.environment === "production" ||
                      !definition?.capabilities.supportsReadOnlySessions
                    }
                    onChange={(event) =>
                      updateConfig({ readOnly: event.target.checked })
                    }
                  />
                  <span>Open this connection in read-only mode.</span>
                </label>
                <label className="workspace-choice">
                  <input
                    type="checkbox"
                    checked={input.rememberPassword}
                    onChange={(event) =>
                      setInput({
                        ...input,
                        rememberPassword: event.target.checked,
                      })
                    }
                  />
                  <span>
                    Save password in the system credential store. If cleared,
                    the password is kept for this session.
                  </span>
                </label>
              </>
            )
          ) : step === 2 ? (
            <>
              <div className="flex items-center gap-3 rounded-xl border border-workspace-border bg-workspace-card p-3">
                <img
                  src={engine.logo}
                  alt=""
                  className="size-8 object-contain"
                />
                <div className="min-w-0">
                  <p className="font-semibold">{engine.label}</p>
                  <p className="truncate text-xs text-workspace-secondary">
                    {connectionLocation(config)}
                  </p>
                </div>
              </div>
              <p className="text-sm text-workspace-secondary">
                Test connectivity and authentication with these settings.
              </p>
              <button
                type="button"
                disabled={pending !== null}
                onClick={() => void test()}
                className={`w-fit disabled:opacity-50 ${secondaryButton}`}
              >
                <Plug size={15} />{" "}
                {pending === "test" ? "Testing connection…" : "Test Connection"}
              </button>
            </>
          ) : (
            <>
              <Field label="Connection name">
                <input
                  autoFocus
                  required
                  maxLength={100}
                  value={input.name}
                  onChange={(event) =>
                    setInput({ ...input, name: event.target.value })
                  }
                  placeholder="Name this connection"
                  className={fieldControl}
                />
              </Field>
              <Field label="Environment">
                <WorkspaceSelect
                  value={input.environment}
                  onChange={(event) =>
                    setInput({
                      ...input,
                      environment: event.target
                        .value as ConnectionInput["environment"],
                    })
                  }
                >
                  {environmentOptions.map((key) => (
                    <option key={key} value={key}>
                      {environments[key].label}
                    </option>
                  ))}
                </WorkspaceSelect>
              </Field>
              <Field label="Description (optional)">
                <input
                  maxLength={500}
                  value={input.description ?? ""}
                  onChange={(event) =>
                    setInput({ ...input, description: event.target.value })
                  }
                  placeholder="What is this database used for?"
                  className={fieldControl}
                />
              </Field>
              <Field label="Colour (optional)">
                <span className="flex items-center gap-2">
                  <input
                    type="color"
                    aria-label="Connection colour"
                    value={input.color ?? "#10b981"}
                    onChange={(event) =>
                      setInput({ ...input, color: event.target.value })
                    }
                    className="h-9 w-12 cursor-pointer rounded-lg border border-workspace-border bg-workspace-card"
                  />
                  {input.color && (
                    <button
                      type="button"
                      className={secondaryButton}
                      onClick={() => setInput({ ...input, color: undefined })}
                    >
                      Clear
                    </button>
                  )}
                </span>
              </Field>
            </>
          )}
          {notice && (
            <p
              role="status"
              className="flex items-center gap-2 text-xs text-workspace-success"
            >
              <Check size={16} />
              {notice}
            </p>
          )}
          {error && <Feedback message={error} error />}
        </div>
        <div className="flex flex-wrap justify-between gap-2 border-t border-workspace-border px-5 py-3.5">
          {step > 0 && url === undefined ? (
            <button
              type="button"
              disabled={pending !== null}
              onClick={() => goTo(step - 1)}
              className={secondaryButton}
            >
              <ArrowLeft size={14} /> Back
            </button>
          ) : (
            <button type="button" onClick={close} className={secondaryButton}>
              Cancel
            </button>
          )}
          <div className="ml-auto flex flex-wrap justify-end gap-2">
            {step === 3 && (
              <button
                type="button"
                disabled={
                  !canContinue || pending !== null || !input.name.trim()
                }
                onClick={() => void save(true)}
                className={`disabled:opacity-50 ${secondaryButton}`}
              >
                <Plug size={14} /> Save &amp; Connect
              </button>
            )}
            <button
              type="submit"
              disabled={!canContinue || pending !== null}
              className={primaryButton}
            >
              {step === 3 ? (
                <>
                  <Save size={15} />{" "}
                  {pending === "save" ? "Saving…" : "Save Connection"}
                </>
              ) : (
                <>
                  {step === 2 && !notice ? "Continue without test" : "Continue"}{" "}
                  <ArrowRight size={15} />
                </>
              )}
            </button>
          </div>
        </div>
      </form>
    </WorkspaceDialog>
  );
}
