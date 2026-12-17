import { invoke } from "@tauri-apps/api/core";

export interface TemplateSection {
  key: string;
  title: string;
}

export interface Template {
  id: string;
  name: string;
  description: string;
  version: number;
  sections: TemplateSection[];
  builtIn: boolean;
  updatedAt: string;
}

export interface ReportSection {
  key: string;
  title: string;
  body: string;
}

export interface ReportFinding {
  id: string;
  title: string;
  description: string;
  severity: string;
  status: string;
  createdAt: string;
  updatedAt: string;
}

export interface ReportEvidence {
  id: string;
  reference: string;
  title: string;
  evidenceType: string;
  capturedAt: string;
  contentHash: string;
  integrityStatus: string;
  sensitivity: string;
  redactionStatus: string;
}

export interface ReportVerificationRun {
  id: string;
  ruleName: string;
  ruleVersion: number;
  status: string;
  outcome: string | null;
  evaluated: string | null;
  violations: string | null;
  startedAt: string;
  finishedAt: string | null;
  ruleConfig: unknown;
}

export interface ReportContent {
  title: string;
  templateId: string;
  templateVersion: number;
  investigationId: string | null;
  investigationReference: string | null;
  generatedAt: string;
  applicationVersion: string;
  sections: ReportSection[];
  findings: ReportFinding[];
  evidence: ReportEvidence[];
  verificationRuns: ReportVerificationRun[];
}

export interface Report {
  id: string;
  reference: string;
  investigationId: string | null;
  title: string;
  templateId: string;
  templateVersion: number;
  status: "draft" | "finalized" | "superseded" | "archived";
  currentRevision: number;
  draft: ReportContent;
  createdAt: string;
  updatedAt: string;
  finalizedAt: string | null;
}

export interface ReportSummary {
  id: string;
  reference: string;
  investigationId: string | null;
  title: string;
  templateId: string;
  templateVersion: number;
  status: Report["status"];
  currentRevision: number;
  createdAt: string;
  updatedAt: string;
  finalizedAt: string | null;
}

export interface ReportRevision {
  id: string;
  reportId: string;
  revision: number;
  status: string;
  investigationReference: string | null;
  templateId: string;
  templateVersion: number;
  content: ReportContent;
  contentHash: string;
  includedFindings: string[];
  includedEvidence: string[];
  createdAt: string;
  finalizedAt: string | null;
  applicationVersion: string;
}

export interface GenerateInput {
  investigationId?: string | null;
  templateId: string;
  title?: string | null;
  findingIds?: string[];
  evidenceIds?: string[];
}

export type ReportExportFormat = "pdf" | "html" | "json";

export const reports = {
  templates: () => invoke<Template[]>("report_templates"),
  generate: (input: GenerateInput) =>
    invoke<Report>("report_generate", { input }),
  list: (offset = 0) => invoke<ReportSummary[]>("report_list", { offset }),
  get: (id: string) => invoke<Report>("report_get", { id }),
  saveDraft: (input: {
    id: string;
    title: string;
    sections: ReportSection[];
  }) => invoke<Report>("report_save_draft", { input }),
  finalize: (id: string) => invoke<Report>("report_finalize", { id }),
  revise: (id: string) => invoke<Report>("report_revise", { id }),
  revisions: (id: string) =>
    invoke<ReportRevision[]>("report_revisions", { id }),
  remove: (id: string) =>
    invoke<void>("report_delete", { id, confirmed: true }),
  export: (id: string, format: ReportExportFormat) =>
    invoke<string | null>("report_export", { id, format }),
};

export function reportStatusLabel(status: Report["status"]) {
  switch (status) {
    case "draft":
      return "Draft";
    case "finalized":
      return "Finalized";
    case "superseded":
      return "Superseded";
    case "archived":
      return "Archived";
  }
}
