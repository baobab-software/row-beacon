import { invoke } from "@tauri-apps/api/core";
import type { IntegrityStatus } from "../evidence/service";

export interface BundleManifestEntry {
  path: string;
  kind: string;
  sha256: string;
  byteSize: number;
  evidenceId?: string;
  evidenceReference?: string;
  mediaType?: string;
  reportId?: string;
  reportReference?: string;
  revision?: number;
}

export interface BundleManifest {
  format: string;
  formatVersion: number;
  bundleId: string;
  applicationVersion: string;
  createdAt: string;
  investigation?: {
    id: string;
    reference: string;
    title: string;
    status: string;
  };
  entries: BundleManifestEntry[];
}

export interface BundleRecord {
  id: string;
  reference: string;
  investigationId: string | null;
  fileName: string;
  byteLength: number;
  bundleHash: string;
  manifest: BundleManifest;
  createdAt: string;
}

export interface ImportedReview {
  id: string;
  bundleId: string;
  formatVersion: string;
  manifest: BundleManifest;
  summary: {
    bundleId?: string;
    formatVersion?: number;
    applicationVersion?: string;
    createdAt?: string;
    investigationReference?: string | null;
    investigationTitle?: string | null;
    evidenceCount?: number;
    reportCount?: number;
    findingCount?: number;
    verificationRunCount?: number;
    entryCount?: number;
    totalBytes?: number;
  };
  integrityStatus: IntegrityStatus;
  sourceFileName: string | null;
  importedAt: string;
  lastCheckedAt: string | null;
}

export interface ReviewVerification {
  reviewId: string;
  status: IntegrityStatus;
  checkedAt: string;
  filesChecked: number;
  issues: string[];
}

export interface ExportBundleInput {
  investigationId?: string | null;
  findingIds?: string[];
  evidenceIds?: string[];
  reportIds?: string[];
}

export const bundles = {
  list: (offset = 0) => invoke<BundleRecord[]>("bundle_list", { offset }),
  exportBundle: (input: ExportBundleInput) =>
    invoke<BundleRecord | null>("bundle_export", { input }),
  remove: (id: string) =>
    invoke<void>("bundle_delete", { id, confirmed: true }),
  importBundle: () => invoke<ImportedReview | null>("bundle_import"),
  reviews: (offset = 0) =>
    invoke<ImportedReview[]>("bundle_reviews", { offset }),
  review: (id: string) => invoke<ImportedReview>("bundle_review", { id }),
  verifyReview: (id: string) =>
    invoke<ReviewVerification>("bundle_verify_review", { id }),
  removeReview: (id: string) =>
    invoke<void>("bundle_delete_review", { id, confirmed: true }),
};
