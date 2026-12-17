import { invoke } from "@tauri-apps/api/core";
import type { ColumnMeta, DbValue } from "../database/types";

export const evidenceTypes = [
  "database_records",
  "query_result",
  "table_structure",
  "relationship_metadata",
  "timeline_events",
  "dataset_snapshot",
  "comparison_result",
  "verification_result",
  "verification_violation",
  "verification_suite",
  "before_after_verification",
  "anomaly_observation",
  "investigation_note",
  "finding",
  "bookmark",
  "activity_history",
  "user_explanation",
  "attachment",
] as const;
export type EvidenceType = (typeof evidenceTypes)[number];

export const sensitivities = [
  "unclassified",
  "internal",
  "confidential",
  "restricted",
] as const;
export type Sensitivity = (typeof sensitivities)[number];

export const integrityStatuses = [
  "verified",
  "modified",
  "missing",
  "unverified",
  "unsupported_format",
] as const;
export type IntegrityStatus = (typeof integrityStatuses)[number];

export type RedactionStatus = "none" | "redacted" | "not_applicable";
export type TruncationStatus = "complete" | "truncated" | "partial";
export type ProvenanceKind =
  | "observed_database"
  | "captured_by_rowbeacon"
  | "user_provided"
  | "inferred_rule";
export type Relation = "supporting" | "linked" | "derived";

export interface EvidenceItem {
  id: string;
  reference: string;
  investigationId: string | null;
  evidenceType: EvidenceType;
  title: string;
  description: string;
  provenanceKind: ProvenanceKind;
  connectionId: string | null;
  sourceDatabase: string | null;
  sourceSchema: string | null;
  sourceObject: string | null;
  sourceRecords: string | null;
  queryExecutionId: string | null;
  verificationExecutionId: string | null;
  ruleVersion: number | null;
  captureMethod: string;
  capturedAt: string;
  sourceEventAt: string | null;
  recordCount: number;
  contentSize: number;
  contentHash: string;
  hashAlgorithm: string;
  formatVersion: number;
  applicationVersion: string;
  sensitivity: Sensitivity;
  redactionStatus: RedactionStatus;
  redactionMethod: string | null;
  truncationStatus: TruncationStatus;
  derivedFrom: string | null;
  contentMediaType: string;
  lastIntegrityStatus: IntegrityStatus;
  lastCheckedAt: string | null;
  deletedAt: string | null;
  createdAt: string;
  updatedAt: string;
}

export interface IntegrityReport {
  evidenceId: string;
  status: IntegrityStatus;
  expectedHash: string | null;
  actualHash: string | null;
  contentSize: number | null;
  checkedAt: string;
  notes: string | null;
}

export interface Preview {
  mediaType: string;
  text: string | null;
  json: unknown | null;
  byteLength: number;
}

export interface EvidenceReference {
  id: string;
  evidenceId: string;
  investigationId: string;
  findingId: string | null;
  relation: Relation;
  createdAt: string;
  integrityStatus: IntegrityStatus;
  reference: string;
  title: string;
}

export interface EvidenceActivity {
  eventId: string;
  evidenceId: string;
  eventType: string;
  occurredAt: string;
  actor: string;
  metadata: unknown | null;
}

export interface EvidenceDetail {
  item: EvidenceItem;
  integrity: IntegrityReport;
  preview: Preview | null;
  references: EvidenceReference[];
  activity: EvidenceActivity[];
}

export interface EvidencePage {
  rows: EvidenceItem[];
  total: number;
}

export interface EvidenceFilter {
  search?: string;
  investigationId?: string;
  evidenceType?: EvidenceType;
  sensitivity?: Sensitivity;
  integrity?: IntegrityStatus;
  offset?: number;
  limit?: number;
}

export interface RedactionSpec {
  removeColumns: string[];
  maskColumns: string[];
  excludeRows: number[];
  replaceText: { find: string; replace: string }[];
}

export interface RedactionSummary {
  removedColumns: string[];
  maskedColumns: string[];
  excludedRows: number;
  replacedText: number;
  remainingRows: number;
}

export interface RedactionPreview {
  content: unknown;
  summary: RedactionSummary;
}

export interface SensitivitySuggestion {
  field: string;
  category: string;
  reason: string;
}

export interface StorageUsage {
  evidenceBytes: number;
  evidenceLimit: number;
  reportBytes: number;
  bundleBytes: number;
  reviewBytes: number;
  itemCount: number;
  bundleCount: number;
  reportCount: number;
}

export interface CaptureQueryInput {
  investigationId: string;
  connectionId: string;
  database?: string | null;
  schema?: string | null;
  queryExecutionId?: string | null;
  title: string;
  description: string;
  sensitivity: Sensitivity;
  columns: ColumnMeta[];
  rows: DbValue[][];
  truncated: boolean;
}

export interface CaptureRecordsInput {
  investigationId: string;
  connectionId: string;
  database: string;
  schema: string;
  table: string;
  title: string;
  description: string;
  sensitivity: Sensitivity;
  columns: ColumnMeta[];
  rows: DbValue[][];
  truncated: boolean;
}

export interface VerificationEvidenceInput {
  investigationId: string;
  runId: string;
  title: string;
  description: string;
  sensitivity: Sensitivity;
}

export interface AttachmentRequest {
  investigationId: string;
  title: string;
  description: string;
  sensitivity: Sensitivity;
  path: string;
}

export const evidence = {
  list: (filter: EvidenceFilter = {}) =>
    invoke<EvidencePage>("evidence_list", { filter }),
  detail: (id: string) => invoke<EvidenceDetail>("evidence_detail", { id }),
  preview: (id: string) => invoke<Preview>("evidence_preview", { id }),
  verify: (id: string) => invoke<IntegrityReport>("evidence_verify", { id }),
  remove: (id: string) =>
    invoke<void>("evidence_delete", { id, confirmed: true }),
  captureQuery: (input: CaptureQueryInput) =>
    invoke<EvidenceItem>("evidence_capture_query", { input }),
  captureRecords: (input: CaptureRecordsInput) =>
    invoke<EvidenceItem>("evidence_capture_records", { input }),
  captureVerification: (input: VerificationEvidenceInput) =>
    invoke<EvidenceItem>("evidence_capture_verification", { input }),
  captureAttachment: (request: AttachmentRequest) =>
    invoke<EvidenceItem>("evidence_capture_attachment", { request }),
  redactionPreview: (id: string, spec: RedactionSpec) =>
    invoke<RedactionPreview>("evidence_redaction_preview", { id, spec }),
  redact: (request: {
    id: string;
    spec: RedactionSpec;
    title: string;
    description: string;
    sensitivity: Sensitivity;
  }) => invoke<EvidenceItem>("evidence_redact", { request }),
  references: (id: string) =>
    invoke<EvidenceReference[]>("evidence_references", { id }),
  findingReferences: (investigationId: string, findingId: string) =>
    invoke<EvidenceReference[]>("evidence_finding_references", {
      investigationId,
      findingId,
    }),
  linkFinding: (
    evidenceId: string,
    investigationId: string,
    findingId: string,
  ) =>
    invoke<void>("evidence_link_finding", {
      evidenceId,
      investigationId,
      findingId,
    }),
  unlinkFinding: (
    evidenceId: string,
    investigationId: string,
    findingId: string,
  ) =>
    invoke<void>("evidence_unlink_finding", {
      evidenceId,
      investigationId,
      findingId,
    }),
  sensitivitySuggestions: (fields: string[]) =>
    invoke<SensitivitySuggestion[]>("evidence_sensitivity_suggestions", {
      fields,
    }),
  storageUsage: () => invoke<StorageUsage>("evidence_storage_usage"),
};

export function formatBytes(bytes: number) {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "KiB", "MiB", "GiB"];
  const index = Math.min(
    units.length - 1,
    Math.floor(Math.log(bytes) / Math.log(1024)),
  );
  const value = bytes / 1024 ** index;
  return `${value.toFixed(index === 0 ? 0 : value >= 10 ? 1 : 2)} ${units[index]}`;
}

export function evidenceLabel(value: string) {
  return value.replace(/_/g, " ");
}

export function sensitivityLabel(value: Sensitivity) {
  return value.charAt(0).toUpperCase() + value.slice(1);
}

export async function sensitivityHint(fields: string[]): Promise<{
  sensitivity: Sensitivity | null;
  suggestions: SensitivitySuggestion[];
}> {
  if (fields.length === 0) return { sensitivity: null, suggestions: [] };
  const suggestions = await evidence
    .sensitivitySuggestions(fields)
    .catch(() => []);
  const sensitivity: Sensitivity | null = suggestions.some(
    (item) => item.category === "credential",
  )
    ? "restricted"
    : suggestions.length > 0
      ? "confidential"
      : null;
  return { sensitivity, suggestions };
}
