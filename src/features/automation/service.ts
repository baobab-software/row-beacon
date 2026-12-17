import { invoke } from "@tauri-apps/api/core";

export type Severity = "low" | "medium" | "high" | "critical";
export type IncidentStatus =
  "new" | "acknowledged" | "investigating" | "resolved" | "dismissed";
export type ParameterKind =
  | "string"
  | "integer"
  | "decimal"
  | "boolean"
  | "date"
  | "timestamp"
  | "uuid"
  | "enumeration";
export type ParameterValue = string | number | boolean;
export type Parameters = Record<string, ParameterValue>;

export interface RecordQuery {
  database: string;
  schema: string;
  table: string;
  keyColumn: string;
  columns: string[];
  keyParameter?: string | null;
  maxRecords: number;
}

export type Action =
  | { kind: "use_investigation"; investigationId: string }
  | { kind: "create_investigation"; title: string }
  | {
      kind: "ai_review";
      source: string;
      providerId: string;
      consentRevision: string;
      model: string;
      mode: "explain" | "suggest_actions" | "draft_summary";
      shareAggregate: boolean;
    }
  | { kind: "select_records"; query: RecordQuery }
  | { kind: "inspect_table"; database: string; schema: string; table: string }
  | { kind: "compare_records"; before: string; after: string }
  | { kind: "compare_verifications"; source: string; baselineRunId: string }
  | { kind: "record_note"; source: string; text: string }
  | {
      kind: "record_observation";
      source: string;
      title: string;
      text: string;
      severity: Severity;
    }
  | { kind: "bookmark_records"; source: string; records: string }
  | {
      kind: "capture_records";
      source: string;
      records: string;
      columns: string[];
      maskColumns: string[];
      maxRecords: number;
    }
  | { kind: "save_snapshot"; source: string; name: string }
  | { kind: "verify_rule"; ruleId: string }
  | { kind: "verify_suite"; suiteId: string }
  | { kind: "compare_snapshot"; baselineId: string }
  | {
      kind: "incident";
      source: string;
      severity: Severity;
      cooldownSeconds: number;
      recurrence?: "reopen" | "linked_incident";
    }
  | {
      kind:
        "notify" | "open_investigation" | "capture_summary" | "check_evidence";
      source: string;
    }
  | { kind: "report_draft"; source: string; templateId: string };

export type Condition =
  | {
      kind: "numeric_above" | "numeric_below";
      step: string;
      column: string;
      parameter: string;
    }
  | {
      kind:
        | "passed"
        | "failed"
        | "dataset_changed"
        | "records_found"
        | "no_records"
        | "step_succeeded"
        | "step_failed";
      step: string;
    }
  | {
      kind: "violations_exceed" | "count_above" | "count_below";
      step: string;
      parameter: string;
    };

export interface Step {
  id: string;
  action: Action;
  dependsOn: string[];
  when?: Condition | null;
}

export interface Definition {
  format: 1;
  name: string;
  description: string;
  category: string;
  author?: string;
  connectionId: string;
  parameters: { name: string; kind: ParameterKind; choices: string[] }[];
  steps: Step[];
}

export interface Playbook {
  id: string;
  version: number;
  state: "enabled" | "disabled" | "archived";
  approved: boolean;
  definition: Definition;
}

export interface Run {
  id: string;
  version: number;
  playbookId: string;
  connectionId: string;
  status: string;
  trigger: string;
  startedAt: number;
  finishedAt: number | null;
  errorCode: string | null;
}

export interface Incident {
  id: string;
  title: string;
  playbookId: string;
  connectionId: string;
  ruleId: string;
  latestRun: string;
  verificationRun: string;
  investigationId?: string;
  recurredFrom?: string;
  severity: Severity;
  status: IncidentStatus;
  firstDetected: number;
  lastDetected: number;
  occurrences: number;
  note: string;
}

export interface Notification {
  id: string;
  runId?: string;
  incidentId?: string;
  event: string;
  severity: Severity;
  createdAt: number;
  readAt?: number;
}

export type Cadence =
  "once" | "hourly" | "daily" | "weekly" | "monthly" | "interval";
export interface ScheduleSpec {
  cadence: Cadence;
  timezone: string;
  startsLocal: string;
  intervalMinutes?: number;
  missed: "skip" | "latest" | "manual";
}

export interface Schedule {
  id: string;
  playbookId: string;
  version: number;
  specification: ScheduleSpec;
  parameters: Parameters;
  nextAt?: number;
  lastAt?: number;
  state: string;
}

export interface TimelineItem {
  stepId: string;
  status: string;
  startedAt: number;
  finishedAt: number;
  errorCode?: string;
  attempts: number;
  result?: {
    rules?: {
      ruleId: string;
      verificationId: string;
      outcome: string;
      violations: number;
      evaluated: number;
    }[];
    incidents?: string[];
    investigations?: string[];
    evidence?: string[];
    aiReview?: string | null;
    recordCount?: number | null;
    recordsTruncated?: boolean;
    metadata?: Record<string, unknown> | null;
    entries?: string[];
    snapshots?: string[];
    integrity?: { id: string; status: string }[];
    reports?: string[];
    comparison?: {
      baselineId: string;
      schema: string;
      table: string;
      key: string;
      added: number;
      removed: number;
      changed: number;
      unchanged: number;
      limitation?: string;
      changedDistributions?: string[];
      changedAggregates?: string[];
    };
  };
}

export interface AutomationPolicy {
  concurrentRuns: number;
  historyDays: number;
  evidenceLimitMib: number;
  evidenceDays: number | null;
}

export const independentActions: Action["kind"][] = [
  "select_records",
  "inspect_table",
  "verify_rule",
  "verify_suite",
  "compare_snapshot",
];

export const automation = {
  policy: (policy?: AutomationPolicy) =>
    invoke<AutomationPolicy>("automation_policy", { policy }),
  testStep: (id: string, stepId: string, parameters: Parameters) =>
    invoke<string>("automation_test_step", { id, stepId, parameters }),
  preferences: (preferences?: NotificationPreferences) =>
    invoke<NotificationPreferences>("automation_notification_preferences", {
      preferences,
    }),
  webhook: (
    input?: Omit<Webhook, "hasSecret"> & {
      bearerToken?: string;
      clearToken: boolean;
    },
  ) => invoke<Webhook | null>("automation_webhook", { input }),
  deliveryHistory: () => invoke<Delivery[]>("automation_webhook_history"),
  testWebhook: () => invoke<void>("automation_test_webhook"),
  background: () => invoke<void>("automation_background"),
  validate: (raw: string) => invoke<Definition>("automation_validate", { raw }),
  playbooks: () => invoke<Playbook[]>("automation_playbooks"),
  versions: (id: string) => invoke<Playbook[]>("automation_versions", { id }),
  save: (definition: Definition, playbook?: Playbook) =>
    invoke<Playbook>("automation_save", {
      definition,
      id: playbook?.id,
      version: playbook?.version,
    }),
  state: (id: string, action: string) =>
    invoke<void>("automation_state", { id, action }),
  approve: (id: string, version: number) =>
    invoke<void>("automation_approve", { id, version }),
  run: (id: string, parameters: Parameters) =>
    invoke<string>("automation_run", { id, parameters }),
  cancel: (id: string) => invoke<boolean>("automation_cancel", { id }),
  runs: (offset = 0) => invoke<Run[]>("automation_runs", { offset }),
  timeline: (id: string) =>
    invoke<TimelineItem[]>("automation_timeline", { id }),
  incidents: (offset = 0) =>
    invoke<Incident[]>("automation_incidents", { offset }),
  updateIncident: (
    id: string,
    status: IncidentStatus,
    severity: Severity,
    note: string,
  ) =>
    invoke<void>("automation_update_incident", { id, status, severity, note }),
  notifications: () => invoke<Notification[]>("automation_notifications"),
  markRead: (id?: string) => invoke<void>("automation_mark_read", { id }),
  paused: (paused?: boolean) =>
    invoke<boolean>("automation_paused", { paused }),
  schedules: () => invoke<Schedule[]>("automation_schedules"),
  saveSchedule: (
    input: Omit<Schedule, "id" | "lastAt" | "nextAt" | "state"> & {
      id?: string;
    },
  ) => invoke<string>("automation_save_schedule", { input }),
  scheduleState: (id: string, action: string) =>
    invoke<void>("automation_schedule_state", { id, action }),
  explainIncident: (input: {
    incidentId: string;
    providerId: string;
    consentRevision: string;
    model: string;
  }) => invoke<string>("automation_explain_incident", { input }),
  propose: (input: {
    connectionId: string;
    providerId: string;
    consentRevision: string;
    model: string;
    description: string;
  }) => invoke<Definition>("automation_propose", { input }),
};

export function time(value?: number | null) {
  return value == null ? "—" : new Date(value * 1000).toLocaleString();
}

export const events = [
  "incident.detected",
  "incident.created",
  "incident.updated",
  "database.unavailable",
  "evidence.limit_reached",
  "ai.failed",
  "automation.failed",
  "schedule.missed",
  "schedule.needs_review",
  "automation.paused",
];
export interface NotificationPreferences {
  desktopEnabled: boolean;
  events: string[];
  severities: string[];
  playbookId?: string;
  connectionId?: string;
  ruleId?: string;
}
export interface Webhook {
  endpoint: string;
  enabled: boolean;
  events: string[];
  hasSecret: boolean;
  authMode: "bearer" | "hmac_sha256";
}
export interface Delivery {
  id: string;
  attempts: number;
  status: string;
  httpStatus?: number;
}
