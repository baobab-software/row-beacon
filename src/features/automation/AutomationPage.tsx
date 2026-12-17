import { useEffect, useRef, useState } from "react";
import { CirclePause, Plus, RefreshCw, Workflow } from "lucide-react";
import {
  Feedback,
  fieldControl,
  WorkspaceDialog,
  primaryButton,
} from "../../components/ui/WorkspaceControls";
import { secondaryButton } from "../../components/ui/WorkspaceButtons";
import { AutomationPolicyForm } from "./AutomationPolicyForm";
import { NotificationSettings } from "./NotificationSettings";
import { useDatabaseWorkspace } from "../database/context";
import { operationMessage } from "../database/service";
import {
  IncidentForm,
  ProposalForm,
  RunForm,
  ScheduleForm,
} from "./AutomationForms";
import { reports, type Template } from "../reports/service";
import {
  snapshots,
  verification,
  type Rule,
  type Suite,
  type SnapshotSummary,
} from "../verification/service";
import { useWorkspaceHash } from "../workspace/navigation";
import {
  newDefinition,
  OptionField,
  PlaybookBuilder,
  severities,
} from "./PlaybookBuilder";
import {
  automation,
  independentActions,
  time,
  type Definition,
  type Incident,
  type Notification,
  type Playbook,
  type Schedule,
  type TimelineItem,
} from "./service";

const tabs = [
  "Overview",
  "Playbooks",
  "Schedules",
  "Monitoring",
  "Incidents",
  "History",
  "Notifications",
] as const;
type Tab = (typeof tabs)[number];
type Dashboard = Awaited<ReturnType<typeof load>>;
const card =
  "grid content-start gap-2 rounded-xl border border-workspace-border bg-workspace-card/45 p-3";
const statusLabel = (value: string) => value.replace(/_/g, " ");

function load(offset = 0) {
  return Promise.all([
    automation.playbooks(),
    automation.schedules(),
    automation.incidents(offset),
    automation.runs(offset),
    automation.notifications(),
    automation.paused(),
  ]).then(([books, schedules, incidents, runs, notifications, paused]) => ({
    books,
    schedules,
    incidents,
    runs,
    notifications,
    paused,
  }));
}

function exportDefinition(definition: Definition) {
  const url = URL.createObjectURL(
    new Blob([JSON.stringify(definition, null, 2)], {
      type: "application/json",
    }),
  );
  const link = document.createElement("a");
  link.href = url;
  link.download = "rowbeacon-playbook.json";
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

const presetNames = [
  "Payment Integrity",
  "Customer Data Completeness",
  "Deployment Verification",
  "Order Integrity",
  "Registration Monitoring",
] as const;

function preset(name: string, connectionId: string, rules: Rule[]): Definition {
  const book = newDefinition(connectionId);
  const scoped = rules.filter(
    (rule) =>
      rule.enabled &&
      !rule.archived &&
      rule.config.connectionId === connectionId,
  );
  const checks: Record<string, string[]> = {
    "Payment Integrity": ["duplicate", "orphan", "balance"],
    "Customer Data Completeness": ["missing", "duplicate", "allowed"],
    "Deployment Verification": ["row_count", "range"],
    "Order Integrity": ["orphan", "range", "allowed"],
    "Registration Monitoring": ["missing", "row_count"],
  };
  book.name = name;
  book.category = name;
  book.description =
    "Review each rule and replace any unmapped step before approval.";
  book.steps = (checks[name] ?? []).flatMap((kind, index) => {
    const verify = `verify-${index + 1}`;
    const incident = `incident-${index + 1}`;
    return [
      {
        id: verify,
        dependsOn: [],
        action: {
          kind: "verify_rule" as const,
          ruleId:
            scoped.find((rule) => rule.config.check.kind === kind)?.id ?? "",
        },
      },
      {
        id: incident,
        dependsOn: [verify],
        when: { kind: "failed" as const, step: verify },
        action: {
          kind: "incident" as const,
          source: verify,
          severity: "high" as const,
          cooldownSeconds: 3600,
        },
      },
      {
        id: `notify-${index + 1}`,
        dependsOn: [incident],
        action: { kind: "notify" as const, source: incident },
      },
    ];
  });
  if (name === "Deployment Verification") {
    book.steps.push(
      {
        id: "compare",
        dependsOn: ["verify-1"],
        action: {
          kind: "compare_verifications",
          source: "verify-1",
          baselineRunId: "",
        },
      },
      {
        id: "case",
        dependsOn: ["compare"],
        action: {
          kind: "create_investigation",
          title: "Deployment verification review",
        },
      },
      {
        id: "report",
        dependsOn: ["case"],
        action: { kind: "report_draft", source: "case", templateId: "" },
      },
    );
  }
  return book;
}

export default function AutomationPage() {
  const { profiles, workspace } = useDatabaseWorkspace();
  const hash = useWorkspaceHash();
  const params = new URLSearchParams(hash.split("?")[1]);
  const requested = params.get("view");
  const tab = tabs.includes(requested as Tab) ? (requested as Tab) : "Overview";
  const [dashboard, setDashboard] = useState<Dashboard>();
  const [catalog, setCatalog] = useState<{
    rules: Rule[];
    suites: Suite[];
    snapshots: SnapshotSummary[];
    templates: Template[];
  }>({ rules: [], suites: [], snapshots: [], templates: [] });
  const [editor, setEditor] = useState<{
    key: string;
    definition: Definition;
    book?: Playbook;
  }>();
  const [dialog, setDialog] = useState<
    | {
        kind: "run" | "approve" | "delete" | "versions";
        book: Playbook;
        step?: string;
      }
    | { kind: "schedule"; book: Playbook; existing?: Schedule }
    | { kind: "incident" | "explain"; incident: Incident }
    | { kind: "propose" }
  >();
  const [timeline, setTimeline] = useState<{
    id: string;
    steps: TimelineItem[];
  }>();
  const [summary, setSummary] = useState("");
  const [testStep, setTestStep] = useState("");
  const [versions, setVersions] = useState<Playbook[]>([]);
  const [filter, setFilter] = useState("");
  const [severity, setSeverity] = useState("");
  const [notificationGrouping, setNotificationGrouping] = useState("");
  const [offset, setOffset] = useState(0);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [dialogError, setDialogError] = useState("");
  const [notice, setNotice] = useState("");
  const upload = useRef<HTMLInputElement>(null);
  const previous = useRef(0);
  const connectionName = (id: string) =>
    profiles.find((profile) => profile.id === id)?.name ??
    "Unavailable connection";
  const bookName = (id: string) =>
    dashboard?.books.find((book) => book.id === id)?.definition.name ??
    "Playbook";

  useEffect(() => {
    let live = true;
    const refresh = () => {
      const request = ++previous.current;
      void load(offset).then(
        (data) => {
          if (live && request === previous.current) setDashboard(data);
        },
        (failure) => {
          if (live)
            setError(operationMessage(failure, "Could not load automation."));
        },
      );
    };
    refresh();
    const timer = window.setInterval(refresh, 4000);
    return () => {
      live = false;
      window.clearInterval(timer);
    };
  }, [workspace.id, offset]);

  useEffect(() => {
    let live = true;
    void Promise.all([
      verification.list(),
      verification.suites(),
      snapshots.list(),
      reports.templates(),
    ]).then(
      ([rules, suites, snapshots, templates]) => {
        if (live) setCatalog({ rules, suites, snapshots, templates });
      },
      () => {
        if (live) setError("Could not load the workflow step catalog.");
      },
    );
    return () => {
      live = false;
    };
  }, [workspace.id]);

  async function action(work: () => Promise<void>, success?: string) {
    setBusy(true);
    setError("");
    setDialogError("");
    setNotice("");
    try {
      await work();
      const request = ++previous.current;
      const next = await load(offset);
      if (request === previous.current) setDashboard(next);
      if (success) setNotice(success);
    } catch (failure) {
      const message = operationMessage(
        failure,
        "Could not complete the automation action.",
      );
      if (dialog) setDialogError(message);
      else setError(message);
    } finally {
      setBusy(false);
    }
  }

  function edit(definition: Definition, book?: Playbook) {
    setEditor({ key: crypto.randomUUID(), definition, book });
    window.location.hash = "/automation?view=Playbooks";
  }

  async function importFile(file?: File) {
    if (!file) return;
    if (file.size > 65536)
      throw Error("Choose a playbook JSON file up to 64 KiB.");
    const definition = await automation.validate(await file.text());
    edit({
      ...definition,
      connectionId: profiles.some(
        (profile) => profile.id === definition.connectionId,
      )
        ? definition.connectionId
        : "",
    });
  }

  const openTimeline = (id: string) =>
    void action(async () => {
      setTimeline({ id, steps: await automation.timeline(id) });
    });
  const showTimeline = (id: string) => {
    window.location.hash = `/automation?view=History&run=${id}`;
    openTimeline(id);
  };
  const closeDialog = () => {
    setDialog(undefined);
    setDialogError("");
  };
  const books = dashboard?.books ?? [];
  const runs = dashboard?.runs ?? [];
  const schedules = dashboard?.schedules ?? [];
  const incidents = dashboard?.incidents ?? [];
  const notifications = dashboard?.notifications ?? [];
  const notificationGroups = new Map<string, Notification[]>();
  if (tab === "Notifications") {
    for (const entry of notifications) {
      if (severity && entry.severity !== severity) continue;
      const key = notificationGrouping ? entry.event : "";
      const group = notificationGroups.get(key) ?? [];
      group.push(entry);
      notificationGroups.set(key, group);
    }
  }
  const openedIncident = params.get("incident");
  const openedRun = params.get("run");
  const active = runs.filter((run) => run.status === "running");

  return (
    <section className="grid min-w-0 gap-4">
      <header className="flex flex-wrap items-end justify-between gap-3">
        <div>
          <h1 className="text-3xl font-semibold tracking-tight">Automation</h1>
          <p className="text-workspace-secondary">
            Run approved checks, review detections, and track scheduled
            investigations.
          </p>
        </div>
        <div className="flex gap-2">
          <button
            type="button"
            className={secondaryButton}
            disabled={busy}
            onClick={() => void action(async () => {})}
          >
            <RefreshCw size={14} /> Refresh
          </button>
          <button
            type="button"
            className={secondaryButton}
            disabled={busy || !dashboard}
            onClick={() =>
              void action(async () => {
                await automation.paused(!dashboard?.paused);
              })
            }
          >
            <CirclePause size={14} />
            {dashboard?.paused ? "Resume automation" : "Pause automation"}
          </button>
          <button
            type="button"
            className={primaryButton}
            onClick={() => edit(newDefinition())}
          >
            <Plus size={14} /> New playbook
          </button>
        </div>
      </header>
      <nav aria-label="Automation sections" className="flex flex-wrap gap-2">
        {tabs.map((value) => (
          <a
            key={value}
            className={`${secondaryButton} aria-[current=page]:border-workspace-accent aria-[current=page]:bg-workspace-card`}
            href={`#/automation?view=${value}`}
            aria-current={value === tab ? "page" : undefined}
          >
            {value}
          </a>
        ))}
      </nav>
      {error && <Feedback message={error} error />}
      {notice && <Feedback message={notice} />}
      {dashboard?.paused && (
        <Feedback message="Automation is paused. Active executions can be cancelled from History." />
      )}
      {!dashboard && !error && <p role="status">Loading automation…</p>}
      {tab === "Overview" && dashboard && (
        <>
          <div className="grid gap-2 sm:grid-cols-3">
            {[
              [
                "Enabled playbooks",
                books.filter((book) => book.state === "enabled").length,
              ],
              [
                "Enabled schedules",
                schedules.filter((schedule) => schedule.state === "enabled")
                  .length,
              ],
              ["Running", active.length],
              [
                "Open incidents",
                incidents.filter(
                  (incident) =>
                    !["resolved", "dismissed"].includes(incident.status),
                ).length,
              ],
              [
                "Recent failed runs",
                runs.filter((run) =>
                  ["failed", "partially_completed"].includes(run.status),
                ).length,
              ],
            ].map(([label, count]) => (
              <div className={card} key={label}>
                <span className="text-workspace-secondary">{label}</span>
                <strong className="text-xl">{count}</strong>
              </div>
            ))}
          </div>
          <h2 className="font-semibold">Upcoming executions</h2>
          {schedules
            .filter((schedule) => schedule.state === "enabled")
            .slice(0, 6)
            .map((schedule) => (
              <p key={schedule.id}>
                {bookName(schedule.playbookId)} · {time(schedule.nextAt)} ·{" "}
                {schedule.specification.timezone}
              </p>
            ))}
          {!schedules.some((schedule) => schedule.state === "enabled") && (
            <p className="text-workspace-secondary">No enabled schedules.</p>
          )}
          <p className="text-xs text-workspace-secondary">
            Scheduled checks run while RowBeacon is active.
          </p>
          <button
            type="button"
            className={`w-fit ${secondaryButton}`}
            onClick={() => void action(() => automation.background())}
          >
            Keep running in system tray
          </button>
        </>
      )}
      {tab === "Overview" && (
        <AutomationPolicyForm key={workspace.id} workspaceId={workspace.id} />
      )}
      {tab === "Playbooks" && (
        <>
          <div className="flex flex-wrap items-end gap-2">
            <input
              aria-label="Search playbooks"
              placeholder="Search playbooks…"
              className={fieldControl}
              value={filter}
              onChange={(event) => setFilter(event.target.value)}
            />
            <button
              type="button"
              className={secondaryButton}
              onClick={() => upload.current?.click()}
            >
              Import JSON
            </button>
            <input
              type="file"
              accept="application/json,.json"
              hidden
              ref={upload}
              onChange={(event) => {
                const file = event.target.files?.[0];
                event.target.value = "";
                void action(() => importFile(file));
              }}
            />
            <button
              type="button"
              className={secondaryButton}
              onClick={() => setDialog({ kind: "propose" })}
            >
              Draft with AI
            </button>
            <WorkspaceTemplatePicker
              onChoose={(name) =>
                edit(
                  preset(
                    name,
                    profiles.find((profile) => profile.config.readOnly)?.id ??
                      "",
                    catalog.rules,
                  ),
                )
              }
            />
          </div>
          {editor && (
            <div className={card}>
              <div className="flex justify-between gap-2">
                <h2 className="font-semibold">
                  {editor.book ? "Edit playbook version" : "Playbook builder"}
                </h2>
                <button
                  type="button"
                  className={secondaryButton}
                  onClick={() => setEditor(undefined)}
                >
                  Close builder
                </button>
              </div>
              <PlaybookBuilder
                key={editor.key}
                initial={editor.definition}
                book={editor.book}
                busy={busy}
                rules={catalog.rules}
                suites={catalog.suites}
                snapshots={catalog.snapshots.map((item) => [
                  item.id,
                  `${item.source.name} · ${item.source.schema}.${item.source.table}`,
                ])}
                templates={catalog.templates.map((item) => [
                  item.id,
                  item.name,
                ])}
                onSave={(definition) =>
                  void action(async () => {
                    await automation.save(definition, editor.book);
                    setEditor(undefined);
                  }, "Playbook version saved. Review and approve it before execution.")
                }
              />
            </div>
          )}
          {!books.length && (
            <p className="flex items-center gap-2 text-workspace-secondary">
              <Workflow size={16} /> Create a playbook to run a verification
              check.
            </p>
          )}
          {books
            .filter((book) =>
              `${book.definition.name} ${book.definition.category} ${book.state}`
                .toLocaleLowerCase()
                .includes(filter.toLocaleLowerCase().trim()),
            )
            .map((book) => (
              <article className={card} key={book.id}>
                <h2 className="font-semibold">{book.definition.name}</h2>
                <p className="text-workspace-secondary">
                  Version {book.version} · {book.state} ·{" "}
                  {book.approved ? "Approved" : "Needs approval"} ·{" "}
                  {connectionName(book.definition.connectionId)}
                </p>
                {book.definition.description && (
                  <p>{book.definition.description}</p>
                )}
                <div className="flex flex-wrap gap-2">
                  {book.state !== "archived" && (
                    <>
                      <button
                        type="button"
                        className={secondaryButton}
                        onClick={() => edit(book.definition, book)}
                      >
                        Edit
                      </button>
                      <button
                        type="button"
                        className={secondaryButton}
                        disabled={busy}
                        onClick={() => setDialog({ kind: "approve", book })}
                      >
                        Review approval
                      </button>
                      <button
                        type="button"
                        className={secondaryButton}
                        disabled={busy || !book.approved}
                        onClick={() =>
                          void action(async () => {
                            await automation.state(
                              book.id,
                              book.state === "enabled" ? "disabled" : "enabled",
                            );
                          })
                        }
                      >
                        {book.state === "enabled" ? "Disable" : "Enable"}
                      </button>
                    </>
                  )}
                  {book.state === "enabled" && book.approved && (
                    <>
                      <button
                        type="button"
                        className={primaryButton}
                        disabled={busy || dashboard?.paused}
                        onClick={() => setDialog({ kind: "run", book })}
                      >
                        Run
                      </button>
                      <OptionField
                        label={`Test a step in ${book.definition.name}`}
                        value={
                          testStep.startsWith(`${book.id}/`)
                            ? testStep.split("/")[1]
                            : ""
                        }
                        choices={[
                          ["", "Choose a read-only step"],
                          ...book.definition.steps
                            .filter((step) =>
                              independentActions.includes(step.action.kind),
                            )
                            .map((step): [string, string] => [
                              step.id,
                              statusLabel(step.action.kind),
                            ]),
                        ]}
                        onChange={(step) => {
                          setTestStep(`${book.id}/${step}`);
                          if (step) setDialog({ kind: "run", book, step });
                        }}
                      />
                      <button
                        type="button"
                        className={secondaryButton}
                        disabled={busy}
                        onClick={() => setDialog({ kind: "schedule", book })}
                      >
                        Schedule
                      </button>
                    </>
                  )}
                  <button
                    type="button"
                    className={secondaryButton}
                    onClick={() =>
                      edit({
                        ...book.definition,
                        name: `${book.definition.name.slice(0, 114)} copy`,
                      })
                    }
                  >
                    Duplicate
                  </button>
                  <button
                    type="button"
                    className={secondaryButton}
                    onClick={() => exportDefinition(book.definition)}
                  >
                    Export JSON
                  </button>
                  <button
                    type="button"
                    className={secondaryButton}
                    disabled={busy}
                    onClick={() =>
                      void action(async () => {
                        setVersions(await automation.versions(book.id));
                        setDialog({ kind: "versions", book });
                      })
                    }
                  >
                    Versions
                  </button>
                  {book.state !== "archived" && (
                    <button
                      type="button"
                      className={secondaryButton}
                      disabled={busy}
                      onClick={() =>
                        void action(async () => {
                          await automation.state(book.id, "archived");
                        })
                      }
                    >
                      Archive
                    </button>
                  )}
                  <button
                    type="button"
                    className={secondaryButton}
                    onClick={() => setDialog({ kind: "delete", book })}
                  >
                    Delete
                  </button>
                </div>
              </article>
            ))}
        </>
      )}
      {tab === "Schedules" && (
        <>
          <p className="text-workspace-secondary">
            Scheduled checks run while RowBeacon is active. Review the time zone
            and missed-run policy for each schedule.
          </p>
          {schedules.map((schedule) => {
            const book = books.find((book) => book.id === schedule.playbookId);
            return (
              <article key={schedule.id} className={card}>
                <h2 className="font-semibold">
                  {bookName(schedule.playbookId)} ·{" "}
                  {schedule.specification.cadence}
                </h2>
                <p>
                  {schedule.specification.timezone} ·{" "}
                  {statusLabel(schedule.state)} · v{schedule.version}
                  {book && ` · ${connectionName(book.definition.connectionId)}`}
                </p>
                <p className="text-workspace-secondary">
                  Next {time(schedule.nextAt)} · Previous{" "}
                  {time(schedule.lastAt)}
                </p>
                <div className="flex flex-wrap gap-2">
                  {book?.state === "enabled" && book.approved && (
                    <>
                      <button
                        type="button"
                        className={secondaryButton}
                        onClick={() =>
                          setDialog({
                            kind: "schedule",
                            book,
                            existing: schedule,
                          })
                        }
                      >
                        Edit
                      </button>
                      <button
                        type="button"
                        className={secondaryButton}
                        disabled={
                          busy ||
                          dashboard?.paused ||
                          book.version !== schedule.version
                        }
                        onClick={() =>
                          void action(async () => {
                            await automation.run(book.id, schedule.parameters);
                          }, "Manual execution started.")
                        }
                      >
                        Run now
                      </button>
                    </>
                  )}
                  {(["enabled", "paused"] as const).includes(
                    schedule.state as "enabled" | "paused",
                  ) && (
                    <button
                      type="button"
                      className={secondaryButton}
                      disabled={busy}
                      onClick={() =>
                        void action(async () => {
                          await automation.scheduleState(
                            schedule.id,
                            schedule.state === "enabled" ? "paused" : "enabled",
                          );
                        })
                      }
                    >
                      {schedule.state === "enabled" ? "Pause" : "Resume"}
                    </button>
                  )}
                  {!["completed", "disabled"].includes(schedule.state) && (
                    <button
                      type="button"
                      className={secondaryButton}
                      disabled={busy}
                      onClick={() =>
                        void action(async () => {
                          await automation.scheduleState(
                            schedule.id,
                            "disabled",
                          );
                        })
                      }
                    >
                      Disable
                    </button>
                  )}
                </div>
              </article>
            );
          })}
          {!schedules.length && (
            <p className="text-workspace-secondary">
              Schedule an approved playbook from Playbooks.
            </p>
          )}
        </>
      )}
      {tab === "Monitoring" && (
        <>
          <p className="text-workspace-secondary">
            Checks use the scope configured on each rule and run at the
            scheduled interval.
          </p>
          {schedules.map((schedule) => {
            const latest = runs.find(
              (run) => run.playbookId === schedule.playbookId,
            );
            const incident = incidents.find(
              (item) => item.playbookId === schedule.playbookId,
            );
            return (
              <article key={schedule.id} className={card}>
                <h2 className="font-semibold">
                  {bookName(schedule.playbookId)}
                </h2>
                <p>
                  {schedule.specification.cadence} ·{" "}
                  {statusLabel(schedule.state)} · Last check{" "}
                  {time(latest?.finishedAt ?? schedule.lastAt)}
                </p>
                <div className="flex flex-wrap gap-2">
                  {latest && (
                    <button
                      type="button"
                      className={secondaryButton}
                      onClick={() => showTimeline(latest.id)}
                    >
                      Review latest {statusLabel(latest.status)} run
                    </button>
                  )}
                  {incident && (
                    <a
                      className={secondaryButton}
                      href={`#/automation?view=Incidents&incident=${incident.id}`}
                    >
                      Review detected incident
                    </a>
                  )}
                </div>
              </article>
            );
          })}
          {!schedules.length && (
            <p className="text-workspace-secondary">No scheduled monitors.</p>
          )}
        </>
      )}
      {tab === "Incidents" && (
        <>
          <OptionField
            label="Severity"
            value={severity}
            choices={[
              ["", "All severities"],
              ...severities.map((item): [string, string] => [item, item]),
            ]}
            onChange={setSeverity}
          />
          {incidents
            .filter((incident) => !severity || incident.severity === severity)
            .map((incident) => (
              <article
                key={incident.id}
                className={`${card} ${openedIncident === incident.id ? "border-workspace-accent" : ""}`}
              >
                <h2 className="font-semibold">
                  RB-INC-{incident.id.slice(0, 8).toUpperCase()} ·{" "}
                  {incident.title}
                </h2>
                <p>
                  {statusLabel(incident.status)} · {incident.severity} ·{" "}
                  {incident.occurrences} detections ·{" "}
                  {connectionName(incident.connectionId)}
                </p>
                <p className="text-workspace-secondary">
                  First {time(incident.firstDetected)} · Last{" "}
                  {time(incident.lastDetected)}
                </p>
                {incident.note && (
                  <p className="whitespace-pre-wrap break-words">
                    {incident.note}
                  </p>
                )}
                <div className="flex flex-wrap gap-2">
                  <button
                    type="button"
                    className={secondaryButton}
                    onClick={() => setDialog({ kind: "incident", incident })}
                  >
                    Review incident
                  </button>
                  <button
                    type="button"
                    className={secondaryButton}
                    onClick={() => {
                      setSummary("");
                      setDialog({ kind: "explain", incident });
                    }}
                  >
                    Explain with AI
                  </button>
                  {incident.recurredFrom && (
                    <a
                      className={secondaryButton}
                      href={`#/automation?view=Incidents&incident=${incident.recurredFrom}`}
                    >
                      Prior incident
                    </a>
                  )}
                  <button
                    type="button"
                    className={secondaryButton}
                    onClick={() => showTimeline(incident.latestRun)}
                  >
                    Latest run
                  </button>
                  {incident.investigationId && (
                    <a
                      className={secondaryButton}
                      href={`#/investigations/${incident.investigationId}`}
                    >
                      Open investigation
                    </a>
                  )}
                </div>
              </article>
            ))}
          {!incidents.length && (
            <p className="text-workspace-secondary">No incidents recorded.</p>
          )}
        </>
      )}
      {tab === "History" && (
        <>
          {openedRun && timeline?.id !== openedRun && (
            <button
              type="button"
              className={`w-fit ${secondaryButton}`}
              onClick={() => openTimeline(openedRun)}
            >
              Open linked run
            </button>
          )}
          {runs.map((run) => (
            <article
              key={run.id}
              className={`${card} ${openedRun === run.id ? "border-workspace-accent" : ""}`}
            >
              <h2 className="font-semibold">
                {bookName(run.playbookId)} · version {run.version}
              </h2>
              <p>
                {statusLabel(run.status)} · {run.trigger} ·{" "}
                {time(run.startedAt)}
                {run.finishedAt != null &&
                  ` · ${run.finishedAt - run.startedAt} s`}
              </p>
              {run.errorCode && (
                <p className="text-workspace-warning">{run.errorCode}</p>
              )}
              <div className="flex gap-2">
                <button
                  type="button"
                  className={secondaryButton}
                  onClick={() => openTimeline(run.id)}
                >
                  Timeline
                </button>
                {run.status === "running" && (
                  <button
                    type="button"
                    className={secondaryButton}
                    onClick={() =>
                      void action(async () => {
                        await automation.cancel(run.id);
                      }, "Cancellation requested.")
                    }
                  >
                    Cancel
                  </button>
                )}
              </div>
            </article>
          ))}
          {!runs.length && (
            <p className="text-workspace-secondary">No executions recorded.</p>
          )}
        </>
      )}
      {(tab === "History" || tab === "Incidents") && (
        <div className="flex gap-2">
          <button
            type="button"
            className={secondaryButton}
            disabled={!offset}
            onClick={() => setOffset(Math.max(0, offset - 50))}
          >
            Previous page
          </button>
          <button
            type="button"
            className={secondaryButton}
            disabled={(tab === "History" ? runs : incidents).length < 50}
            onClick={() => setOffset(offset + 50)}
          >
            Next page
          </button>
        </div>
      )}
      {tab === "Notifications" && (
        <>
          <NotificationSettings
            books={books}
            rules={catalog.rules.map((rule) => [rule.id, rule.config.name])}
          />
          <div className="flex flex-wrap items-end gap-2">
            <OptionField
              label="Severity"
              value={severity}
              choices={[
                ["", "All severities"],
                ...severities.map((item): [string, string] => [item, item]),
              ]}
              onChange={setSeverity}
            />
            <OptionField
              label="Group notifications"
              value={notificationGrouping}
              choices={[
                ["", "By time"],
                ["event", "By event"],
              ]}
              onChange={setNotificationGrouping}
            />
            <button
              type="button"
              className={secondaryButton}
              disabled={busy}
              onClick={() => void action(() => automation.markRead())}
            >
              Mark all read
            </button>
          </div>
          {[...notificationGroups].map(([event, entries]) => (
            <section className="grid gap-2" key={event}>
              {event && (
                <h2 className="font-semibold">
                  {statusLabel(event.replace(".", " "))} · {entries.length}
                </h2>
              )}
              {entries.map((entry) => (
                <article key={entry.id} className={card}>
                  <h2 className="font-semibold">
                    {entry.event.replace(".", " ").replace(/_/g, " ")}{" "}
                    {entry.readAt == null && "· Unread"}
                  </h2>
                  <p>
                    {entry.severity} · {time(entry.createdAt)}
                  </p>
                  <div className="flex flex-wrap gap-2">
                    {entry.incidentId && (
                      <a
                        className={secondaryButton}
                        href={`#/automation?view=Incidents&incident=${entry.incidentId}`}
                      >
                        Incident
                      </a>
                    )}
                    {entry.runId && (
                      <button
                        type="button"
                        className={secondaryButton}
                        onClick={() => showTimeline(entry.runId!)}
                      >
                        Execution
                      </button>
                    )}
                    {entry.readAt == null && (
                      <button
                        type="button"
                        className={secondaryButton}
                        onClick={() =>
                          void action(() => automation.markRead(entry.id))
                        }
                      >
                        Mark read
                      </button>
                    )}
                  </div>
                </article>
              ))}
            </section>
          ))}
          {!notificationGroups.size && (
            <p className="text-workspace-secondary">
              No automation notifications.
            </p>
          )}
        </>
      )}
      {timeline && (
        <WorkspaceDialog
          title="Execution timeline"
          close={() => setTimeline(undefined)}
        >
          <div className="grid gap-2 p-4">
            {timeline.steps.map((step) => (
              <article key={step.stepId} className={card}>
                <h3 className="font-semibold">
                  {step.stepId} · {statusLabel(step.status)}
                </h3>
                {step.errorCode && <p>{step.errorCode}</p>}
                {step.attempts > 1 && <p>{step.attempts} attempts</p>}
                {step.result?.aiReview && (
                  <div>
                    <p className="font-semibold">AI draft for review</p>
                    <p className="whitespace-pre-wrap">
                      {step.result.aiReview}
                    </p>
                  </div>
                )}
                {step.status === "failed" &&
                  (() => {
                    const run = runs.find((run) => run.id === timeline.id);
                    const book = books.find(
                      (book) =>
                        book.id === run?.playbookId &&
                        book.version === run.version &&
                        book.approved &&
                        book.state === "enabled",
                    );
                    const actionKind = book?.definition.steps.find(
                      (entry) => entry.id === step.stepId,
                    )?.action.kind;
                    return (
                      book &&
                      actionKind &&
                      independentActions.includes(actionKind) && (
                        <button
                          type="button"
                          className={secondaryButton}
                          onClick={() => {
                            setTimeline(undefined);
                            setDialog({ kind: "run", book, step: step.stepId });
                          }}
                        >
                          Retry this read-only step
                        </button>
                      )
                    );
                  })()}
                {step.result?.rules?.map((rule) => (
                  <p key={rule.verificationId}>
                    Verification {rule.verificationId} · {rule.outcome} ·{" "}
                    {rule.violations} violations in {rule.evaluated} evaluated
                  </p>
                ))}
                {step.result?.incidents?.map((id) => (
                  <a
                    className="text-workspace-emerald"
                    key={id}
                    href={`#/automation?view=Incidents&incident=${id}`}
                    onClick={() => setTimeline(undefined)}
                  >
                    Incident {id.slice(0, 8)}
                  </a>
                ))}
                {step.result?.investigations?.map((id) => (
                  <a
                    className="text-workspace-emerald"
                    key={id}
                    href={`#/investigations/${id}`}
                  >
                    Open linked investigation
                  </a>
                ))}
                {step.result?.evidence?.map((id) => (
                  <a
                    className="text-workspace-emerald"
                    key={id}
                    href={`#/evidence/${id}`}
                  >
                    Open verification evidence
                  </a>
                ))}
                {step.result?.integrity?.map(({ id, status }) => (
                  <a
                    className="text-workspace-emerald"
                    key={id}
                    href={`#/evidence/${id}`}
                  >
                    Evidence integrity · {statusLabel(status)}
                  </a>
                ))}
                {step.result?.reports?.map((id) => (
                  <a
                    className="text-workspace-emerald"
                    key={id}
                    href={`#/reports/${id}`}
                  >
                    Open report draft
                  </a>
                ))}
                {step.result?.recordCount != null && (
                  <p>
                    {step.result.recordCount} records read
                    {step.result.recordsTruncated ? " · limited results" : ""}
                  </p>
                )}
                {step.result?.metadata && (
                  <details>
                    <summary>Approved table metadata</summary>
                    <pre className="overflow-auto text-xs">
                      {JSON.stringify(step.result.metadata, null, 2)}
                    </pre>
                  </details>
                )}
                {!!step.result?.entries?.length && (
                  <p>
                    {step.result.entries.length} investigation entries saved
                  </p>
                )}
                {!!step.result?.snapshots?.length && (
                  <a className="text-workspace-emerald" href="#/verification">
                    View captured snapshots in Verification
                  </a>
                )}
                {step.result?.comparison && (
                  <p>
                    Snapshot comparison · {step.result.comparison.schema}.
                    {step.result.comparison.table} ·{" "}
                    {step.result.comparison.added} added,{" "}
                    {step.result.comparison.removed} removed,{" "}
                    {step.result.comparison.changed} changed
                    {step.result.comparison.changedDistributions?.length
                      ? ` · distributions changed in ${step.result.comparison.changedDistributions.join(", ")}`
                      : ""}
                    {step.result.comparison.changedAggregates?.length
                      ? ` · sums changed in ${step.result.comparison.changedAggregates.join(", ")}`
                      : ""}
                    {step.result.comparison.limitation && (
                      <span className="block text-workspace-secondary">
                        {step.result.comparison.limitation}
                      </span>
                    )}
                  </p>
                )}
              </article>
            ))}
            {!timeline.steps.length && (
              <p className="text-workspace-secondary">
                No completed steps yet.
              </p>
            )}
          </div>
        </WorkspaceDialog>
      )}
      {dialog && (
        <WorkspaceDialog
          title={
            {
              approve: "Review playbook approval",
              run: "Run playbook",
              schedule: "Configure schedule",
              delete: "Delete playbook",
              versions: "Version history",
              incident: "Review incident",
              explain: "Explain verification incident",
              propose: "Draft playbook with AI",
            }[dialog.kind]
          }
          close={closeDialog}
        >
          {dialogError && (
            <div className="px-4 pt-3">
              <Feedback message={dialogError} error />
            </div>
          )}
          {dialog.kind === "approve" && (
            <div className="grid gap-3 p-4">
              <p>
                <strong>{dialog.book.definition.name}</strong> · version{" "}
                {dialog.book.version} ·{" "}
                {connectionName(dialog.book.definition.connectionId)}
              </p>
              <p className="text-workspace-secondary">
                This approval covers the current step configuration, parameter
                types, connection, and saved verification rule versions. Review
                each configured action before approving.
              </p>
              <pre className="max-h-60 overflow-auto rounded-lg bg-workspace-card p-3 text-xs">
                {JSON.stringify(dialog.book.definition, null, 2)}
              </pre>
              <button
                type="button"
                className={primaryButton}
                disabled={busy}
                onClick={() =>
                  void action(async () => {
                    await automation.approve(
                      dialog.book.id,
                      dialog.book.version,
                    );
                    closeDialog();
                  }, "Playbook version approved.")
                }
              >
                Approve version
              </button>
            </div>
          )}
          {dialog.kind === "run" && (
            <RunForm
              book={dialog.book}
              busy={busy}
              step={dialog.step}
              onRun={(parameters) =>
                void action(async () => {
                  if (dialog.step)
                    await automation.testStep(
                      dialog.book.id,
                      dialog.step,
                      parameters,
                    );
                  else await automation.run(dialog.book.id, parameters);
                  closeDialog();
                }, "Execution started. Follow it in History.")
              }
            />
          )}
          {dialog.kind === "schedule" && (
            <ScheduleForm
              book={dialog.book}
              existing={dialog.existing}
              busy={busy}
              onSave={(specification, parameters) =>
                void action(async () => {
                  await automation.saveSchedule({
                    id: dialog.existing?.id,
                    playbookId: dialog.book.id,
                    version: dialog.book.version,
                    specification,
                    parameters,
                  });
                  closeDialog();
                }, "Schedule saved.")
              }
            />
          )}
          {dialog.kind === "delete" && (
            <div className="grid gap-3 p-4">
              <p>
                Delete the playbook and its schedules? Playbooks with run
                history can be archived.
              </p>
              <button
                type="button"
                className={primaryButton}
                disabled={busy}
                onClick={() =>
                  void action(async () => {
                    await automation.state(dialog.book.id, "delete");
                    closeDialog();
                  })
                }
              >
                Delete playbook
              </button>
            </div>
          )}
          {dialog.kind === "versions" && (
            <div className="grid gap-2 p-4">
              {versions.map((version) => (
                <details key={version.version} className={card}>
                  <summary>
                    Version {version.version} ·{" "}
                    {version.approved ? "Approved" : "Needs approval"}
                  </summary>
                  <pre className="max-h-64 overflow-auto text-xs">
                    {JSON.stringify(version.definition, null, 2)}
                  </pre>
                </details>
              ))}
            </div>
          )}
          {dialog.kind === "incident" && (
            <IncidentForm
              incident={dialog.incident}
              busy={busy}
              onSave={(status, severity, note) =>
                void action(async () => {
                  await automation.updateIncident(
                    dialog.incident.id,
                    status,
                    severity,
                    note,
                  );
                  closeDialog();
                })
              }
            />
          )}
          {dialog.kind === "explain" &&
            (summary ? (
              <p className="p-4 whitespace-pre-wrap break-words">{summary}</p>
            ) : (
              <ProposalForm
                incident={dialog.incident}
                busy={busy}
                onProposal={(input) =>
                  void action(async () => {
                    setSummary(
                      await automation.explainIncident({
                        incidentId: dialog.incident.id,
                        providerId: String(input.providerId),
                        consentRevision: String(input.consentRevision),
                        model: String(input.model),
                      }),
                    );
                  })
                }
              />
            ))}
          {dialog.kind === "propose" && (
            <ProposalForm
              busy={busy}
              onProposal={(input) =>
                void action(async () => {
                  const proposal = await automation.propose({
                    connectionId: String(input.connectionId),
                    providerId: String(input.providerId),
                    consentRevision: String(input.consentRevision),
                    model: String(input.model),
                    description: String(input.description),
                  });
                  closeDialog();
                  edit(proposal);
                })
              }
            />
          )}
        </WorkspaceDialog>
      )}
    </section>
  );
}

function WorkspaceTemplatePicker({
  onChoose,
}: {
  onChoose: (name: string) => void;
}) {
  return (
    <OptionField
      label="Start from a template"
      value=""
      choices={[
        ["", "Choose template"],
        ...presetNames.map((name): [string, string] => [name, name]),
      ]}
      onChange={(name) => {
        if (name) onChoose(name);
      }}
    />
  );
}
