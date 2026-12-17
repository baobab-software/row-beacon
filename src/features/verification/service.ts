import { invoke } from "@tauri-apps/api/core";

export const ruleTypes = {
  missing: "Missing values",
  duplicate: "Duplicate values",
  row_count: "Expected row count",
  allowed: "Allowed values",
  range: "Numeric range",
  ordered: "Column order",
  orphan: "Missing related record",
  balance: "Balance after payments",
};

export type Check =
  | { kind: "row_count"; minimum: number; maximum: number }
  | {
      kind: "balance";
      sourceTotal: string;
      sourceJoin: string;
      relatedSchema: string;
      relatedTable: string;
      relatedJoin: string;
      relatedAmount: string;
      relatedStatus: string;
      includedStatus: string;
      tolerance: string;
    }
  | { kind: "missing" | "duplicate" }
  | { kind: "allowed"; values: string[] }
  | { kind: "range"; minimum: string; maximum: string }
  | { kind: "ordered"; otherColumn: string }
  | {
      kind: "orphan";
      relatedSchema: string;
      relatedTable: string;
      relatedColumn: string;
    };

export interface RuleConfig {
  name: string;
  description: string;
  severity: string;
  connectionId: string;
  database: string;
  schema: string;
  table: string;
  column: string;
  keyColumn: string;
  check: Check;
  permittedViolations: number;
  tags: string[];
}

export interface Rule {
  id: string;
  version: number;
  enabled: boolean;
  archived: boolean;
  config: RuleConfig;
  createdAt: string;
  updatedAt: string;
}
export interface Run {
  id: string;
  ruleId: string;
  version: number;
  investigationId: string | null;
  suiteId: string | null;
  startedAt: string;
  finishedAt: string | null;
  status: string;
  error: string | null;
  config: RuleConfig;
  result: null | {
    evaluated: string;
    violations: string;
    keys: string[];
    truncated: boolean;
    outcome: string;
    elapsedMs: number;
    sql: string;
  };
}
export interface Suite {
  id: string;
  name: string;
  ruleIds: string[];
}
export interface Comparison {
  introduced: string[];
  resolved: string[];
  persistent: string[];
}

export const verification = {
  list: () => invoke<Rule[]>("verification_rules"),
  preview: (config: RuleConfig) =>
    invoke<string>("verification_preview", { config }),
  save: (
    config: RuleConfig,
    enabled: boolean,
    archived: boolean,
    id?: string,
  ) =>
    invoke<Rule>("verification_save_rule", { id, config, enabled, archived }),
  deleteRule: (id: string) =>
    invoke<void>("verification_delete_rule", { id, confirmed: true }),
  suites: () => invoke<Suite[]>("verification_suites"),
  saveSuite: (suite: Suite) =>
    invoke<void>("verification_save_suite", { suite }),
  runs: (
    investigationId?: string,
    cursor?: { startedAt: string; id: string },
  ) =>
    invoke<Run[]>("verification_runs", {
      investigationId,
      beforeStartedAt: cursor?.startedAt,
      beforeId: cursor?.id,
    }),
  run: (
    ruleId: string,
    executionId: string,
    investigationId?: string,
    suiteId?: string,
  ) =>
    invoke<Run>("verification_run", {
      ruleId,
      executionId,
      investigationId,
      suiteId,
    }),
  link: (runId: string, investigationId: string, createFinding: boolean) =>
    invoke<void>("verification_link_run", {
      runId,
      investigationId,
      createFinding,
    }),
  deleteRun: (id: string) =>
    invoke<void>("verification_delete_run", { id, confirmed: true }),
  compare: (baseline: string, followup: string) =>
    invoke<Comparison>("verification_compare", { baseline, followup }),
};

export function outcomeLabel(run: Pick<Run, "status" | "result">) {
  if (run.status === "failed") return "Execution error";
  if (run.status === "running") return "Interrupted or still running";
  if (run.status === "cancelled") return "Cancelled";
  switch (run.result?.outcome) {
    case "failed":
      return "Violations exceed threshold";
    case "passed":
      return "Passed";
    default:
      return "Inconclusive";
  }
}

export interface SnapshotSpec {
  name: string;
  connectionId: string;
  database: string;
  schema: string;
  table: string;
  keyColumn: string;
  columns: string[];
  keyFilter?: string;
}
export interface SnapshotSummary {
  id: string;
  source: SnapshotSpec;
  capturedAt: string;
  bytes: number;
}
export function snapshotLabel(item: SnapshotSummary, profileName?: string) {
  return `${item.source.name} · ${profileName ? `${profileName} · ` : ""}${item.source.database} · ${item.source.schema}.${item.source.table} · ${new Date(item.capturedAt).toLocaleString()} · ${item.id.slice(0, 8)}`;
}

export interface SnapshotData {
  rows: (string | null)[][];
  truncated: boolean;
}
export interface DatasetDifference {
  added: string[];
  missing: string[];
  changed: { key: string; columns: string[] }[];
  unchanged: number;
}
export type ThresholdOperator = "greater_than" | "less_than";
export type OutlierStatistic = "iqr" | "z_score" | "mad";
export type AnomalyMethod =
  | {
      kind: "threshold";
      operator: ThresholdOperator;
      threshold: string;
    }
  | { kind: "row_count"; minimum?: number | null; maximum?: number | null }
  | {
      kind: "numeric_outlier";
      statistic: OutlierStatistic;
      threshold: string;
    }
  | {
      kind: "status_distribution";
      expected: string[];
      minimumSharePercent?: string | null;
    }
  | {
      kind: "snapshot_change";
      baselineSnapshotId: string;
      followupSnapshotId: string;
      column?: string | null;
      maximumChangedRecords: number;
      maximumChangedPercent?: string | null;
    };

export interface AnomalySpec {
  name: string;
  description: string;
  connectionId: string;
  database: string;
  schema: string;
  table: string;
  keyColumn?: string | null;
  column?: string | null;
  method: AnomalyMethod;
  minimumSample: number;
}
export interface AnomalyDefinition {
  id: string;
  spec: AnomalySpec;
  createdAt: string;
  updatedAt: string;
}
export interface AnomalyObservation {
  method: string;
  reason: string;
  observed: string;
  expected: string;
  recordReference: string | null;
  column: string | null;
}
export interface AnomalyOutcome {
  outcome: string;
  evaluated: number;
  totalAnomalies: number;
  observations: AnomalyObservation[];
  truncated: boolean;
  note: string | null;
  elapsedMs: number;
  limits: string;
}
export interface AnomalyRun {
  id: string;
  anomalyId: string | null;
  investigationId: string | null;
  spec: AnomalySpec;
  startedAt: string;
  finishedAt: string | null;
  status: string;
  result: AnomalyOutcome | null;
  error: string | null;
}
export const anomalies = {
  definitions: () => invoke<AnomalyDefinition[]>("anomaly_definitions"),
  save: (spec: AnomalySpec, id?: string) =>
    invoke<AnomalyDefinition>("anomaly_save", { id, spec }),
  remove: (id: string) =>
    invoke<void>("anomaly_delete", { id, confirmed: true }),
  runs: (
    investigationId?: string,
    cursor?: { startedAt: string; id: string },
  ) =>
    invoke<AnomalyRun[]>("anomaly_runs", {
      investigationId,
      beforeStartedAt: cursor?.startedAt,
      beforeId: cursor?.id,
    }),
  run: (anomalyId: string, executionId: string, investigationId?: string) =>
    invoke<AnomalyRun>("anomaly_run", {
      anomalyId,
      executionId,
      investigationId,
    }),
  link: (runId: string, investigationId: string, createObservation: boolean) =>
    invoke<void>("anomaly_link_run", {
      runId,
      investigationId,
      createObservation,
    }),
  removeRun: (id: string) =>
    invoke<void>("anomaly_delete_run", { id, confirmed: true }),
};

export function anomalyOutcomeLabel(
  run: Pick<AnomalyRun, "status" | "result">,
) {
  if (run.status === "failed") return "Execution error";
  if (run.status === "running") return "Interrupted or still running";
  if (run.status === "cancelled") return "Cancelled";
  switch (run.result?.outcome) {
    case "observations":
      return "Anomaly observations";
    case "no_observations":
      return "No observations";
    case "inconclusive":
      return "Inconclusive";
    default:
      return "Incomplete";
  }
}

export type DatasetSource =
  | {
      kind: "table";
      connectionId: string;
      database: string;
      schema: string;
      table: string;
      keyColumn: string;
      columns: string[];
      keyFilter?: string | null;
    }
  | { kind: "snapshot"; snapshotId: string };
export interface ComparisonOptions {
  ignoreColumns: string[];
  normalization: "exact" | "trimmed" | "case_insensitive";
}
export interface DatasetCaptureSummary {
  source: DatasetSource;
  capturedAt: string;
  rowCount: number;
  keyColumn: string;
  columns: string[];
}
export interface DatasetChange {
  key: string;
  columns: string[];
}
export interface DatasetComparison {
  baseline: DatasetCaptureSummary;
  followup: DatasetCaptureSummary;
  added: string[];
  addedCount: number;
  missing: string[];
  missingCount: number;
  changed: DatasetChange[];
  changedCount: number;
  unchanged: number;
  truncated: boolean;
  normalization: string;
  ignoredColumns: string[];
  note: string;
}
export interface ComparisonResult {
  id: string;
  result: DatasetComparison;
}
export interface ComparisonSummary {
  id: string;
  baseline: DatasetSource;
  followup: DatasetSource;
  options: ComparisonOptions;
  startedAt: string;
  finishedAt: string | null;
  status: string;
  result: DatasetComparison | null;
  error: string | null;
}
export const datasetComparison = {
  compare: (
    baseline: DatasetSource,
    followup: DatasetSource,
    options: ComparisonOptions,
  ) =>
    invoke<ComparisonResult>("verification_compare_datasets", {
      baseline,
      followup,
      options,
    }),
  history: () => invoke<ComparisonSummary[]>("verification_comparisons"),
  remove: (id: string) =>
    invoke<void>("verification_delete_comparison", { id, confirmed: true }),
};

export const snapshots = {
  list: (investigationId?: string) =>
    invoke<SnapshotSummary[]>("verification_snapshots", { investigationId }),
  capture: (spec: SnapshotSpec, investigationId?: string) =>
    invoke<string>("verification_capture", {
      spec,
      investigationId,
      confirmed: true,
    }),
  data: (id: string) =>
    invoke<SnapshotData>("verification_snapshot_data", { id }),
  remove: (id: string) =>
    invoke<void>("verification_delete_snapshot", { id, confirmed: true }),
  compare: (baseline: string, followup: string) =>
    invoke<DatasetDifference>("verification_compare_snapshots", {
      baseline,
      followup,
    }),
};
