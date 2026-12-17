-- RowBeacon v0.6.0 evidence management and reporting persistence.
-- Evidence metadata lives in SQLite; canonical evidence content lives in the
-- managed application data directory and is referenced by relative path.
-- Only migrate forward; never edit an applied migration.

CREATE TABLE document_counters (
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    kind TEXT NOT NULL,
    next_value INTEGER NOT NULL,
    PRIMARY KEY(workspace_id, kind)
);

CREATE TABLE evidence_items (
    id TEXT PRIMARY KEY,
    reference TEXT NOT NULL,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    investigation_id TEXT REFERENCES investigations(id) ON DELETE SET NULL,
    evidence_type TEXT NOT NULL CHECK(evidence_type IN (
        'database_records','query_result','table_structure','relationship_metadata',
        'timeline_events','dataset_snapshot','comparison_result','verification_result',
        'verification_violation','verification_suite','before_after_verification',
        'anomaly_observation','investigation_note','finding','bookmark','activity_history',
        'user_explanation','attachment'
    )),
    title TEXT NOT NULL CHECK(length(title) <= 200),
    description TEXT NOT NULL CHECK(length(description) <= 4000),
    provenance_kind TEXT NOT NULL CHECK(provenance_kind IN (
        'observed_database','captured_by_rowbeacon','user_provided','inferred_rule'
    )),
    connection_id TEXT REFERENCES connections(id) ON DELETE SET NULL,
    source_database TEXT,
    source_schema TEXT,
    source_object TEXT,
    source_records TEXT,
    query_execution_id TEXT,
    verification_execution_id TEXT,
    rule_version INTEGER,
    capture_method TEXT NOT NULL,
    captured_at TEXT NOT NULL,
    source_event_at TEXT,
    record_count INTEGER NOT NULL CHECK(record_count >= 0),
    content_size INTEGER NOT NULL CHECK(content_size >= 0),
    content_hash TEXT NOT NULL,
    hash_algorithm TEXT NOT NULL DEFAULT 'sha256',
    format_version INTEGER NOT NULL,
    application_version TEXT NOT NULL,
    sensitivity TEXT NOT NULL CHECK(sensitivity IN (
        'unclassified','internal','confidential','restricted'
    )),
    redaction_status TEXT NOT NULL CHECK(redaction_status IN (
        'none','redacted','not_applicable'
    )),
    redaction_method TEXT,
    truncation_status TEXT NOT NULL CHECK(truncation_status IN (
        'complete','truncated','partial'
    )),
    derived_from TEXT REFERENCES evidence_items(id) ON DELETE SET NULL,
    content_media_type TEXT NOT NULL,
    last_integrity_status TEXT NOT NULL DEFAULT 'unverified' CHECK(last_integrity_status IN (
        'verified','modified','missing','unverified','unsupported_format'
    )),
    last_checked_at TEXT,
    deleted_at TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE(workspace_id, reference)
);
CREATE INDEX evidence_items_workspace ON evidence_items(workspace_id, captured_at DESC, id);
CREATE INDEX evidence_items_investigation ON evidence_items(investigation_id, captured_at DESC);
CREATE INDEX evidence_items_type ON evidence_items(workspace_id, evidence_type);

CREATE TABLE evidence_contents (
    evidence_id TEXT PRIMARY KEY REFERENCES evidence_items(id) ON DELETE CASCADE,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    relative_path TEXT NOT NULL,
    byte_length INTEGER NOT NULL CHECK(byte_length >= 0),
    content_hash TEXT NOT NULL,
    media_type TEXT NOT NULL,
    encoding TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE evidence_references (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    evidence_id TEXT NOT NULL REFERENCES evidence_items(id) ON DELETE RESTRICT,
    investigation_id TEXT NOT NULL REFERENCES investigations(id) ON DELETE CASCADE,
    finding_id TEXT REFERENCES investigation_entries(id) ON DELETE SET NULL,
    relation TEXT NOT NULL CHECK(relation IN ('supporting','linked','derived')),
    created_at TEXT NOT NULL
);
CREATE INDEX evidence_references_evidence ON evidence_references(evidence_id);
CREATE INDEX evidence_references_finding ON evidence_references(finding_id);
CREATE INDEX evidence_references_investigation ON evidence_references(investigation_id);

CREATE TABLE evidence_derivations (
    derived_id TEXT PRIMARY KEY REFERENCES evidence_items(id) ON DELETE CASCADE,
    source_id TEXT REFERENCES evidence_items(id) ON DELETE SET NULL,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    method TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE evidence_activity (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    event_id TEXT NOT NULL UNIQUE,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    evidence_id TEXT NOT NULL REFERENCES evidence_items(id) ON DELETE CASCADE,
    event_type TEXT NOT NULL CHECK(event_type IN (
        'captured','opened','linked_finding','unlinked_finding','annotated',
        'redacted_copy_created','integrity_checked','packaged','exported','imported','deleted'
    )),
    occurred_at TEXT NOT NULL,
    actor TEXT NOT NULL,
    metadata TEXT
);
CREATE INDEX evidence_activity_evidence ON evidence_activity(evidence_id, occurred_at, seq);

CREATE TABLE evidence_integrity_checks (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    evidence_id TEXT NOT NULL REFERENCES evidence_items(id) ON DELETE CASCADE,
    checked_at TEXT NOT NULL,
    status TEXT NOT NULL CHECK(status IN (
        'verified','modified','missing','unverified','unsupported_format'
    )),
    expected_hash TEXT,
    actual_hash TEXT,
    content_size INTEGER,
    notes TEXT
);
CREATE INDEX evidence_integrity_checks_evidence ON evidence_integrity_checks(evidence_id, checked_at DESC);

CREATE TABLE report_templates (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    description TEXT NOT NULL,
    version INTEGER NOT NULL,
    sections TEXT NOT NULL,
    built_in INTEGER NOT NULL DEFAULT 1,
    updated_at TEXT NOT NULL
);

CREATE TABLE reports (
    id TEXT PRIMARY KEY,
    reference TEXT NOT NULL,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    investigation_id TEXT REFERENCES investigations(id) ON DELETE SET NULL,
    title TEXT NOT NULL CHECK(length(title) <= 200),
    template_id TEXT NOT NULL REFERENCES report_templates(id),
    template_version INTEGER NOT NULL,
    status TEXT NOT NULL CHECK(status IN ('draft','finalized','superseded','archived')),
    current_revision INTEGER NOT NULL DEFAULT 0,
    draft_content TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    finalized_at TEXT,
    UNIQUE(workspace_id, reference)
);
CREATE INDEX reports_workspace ON reports(workspace_id, updated_at DESC, id);

CREATE TABLE report_revisions (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    report_id TEXT NOT NULL REFERENCES reports(id) ON DELETE CASCADE,
    revision INTEGER NOT NULL CHECK(revision >= 1),
    status TEXT NOT NULL CHECK(status IN ('draft','finalized','superseded','archived')),
    investigation_reference TEXT,
    template_id TEXT NOT NULL,
    template_version INTEGER NOT NULL,
    content TEXT NOT NULL,
    content_hash TEXT NOT NULL,
    included_findings TEXT NOT NULL,
    included_evidence TEXT NOT NULL,
    created_at TEXT NOT NULL,
    finalized_at TEXT,
    application_version TEXT NOT NULL,
    UNIQUE(report_id, revision)
);
CREATE INDEX report_revisions_report ON report_revisions(report_id, revision DESC);

CREATE TABLE report_evidence_links (
    report_id TEXT NOT NULL REFERENCES reports(id) ON DELETE CASCADE,
    revision INTEGER NOT NULL,
    evidence_id TEXT NOT NULL REFERENCES evidence_items(id) ON DELETE RESTRICT,
    PRIMARY KEY(report_id, revision, evidence_id)
);

CREATE TABLE evidence_bundles (
    id TEXT PRIMARY KEY,
    reference TEXT NOT NULL,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    investigation_id TEXT REFERENCES investigations(id) ON DELETE SET NULL,
    file_name TEXT NOT NULL,
    relative_path TEXT NOT NULL,
    byte_length INTEGER NOT NULL,
    bundle_hash TEXT NOT NULL,
    manifest TEXT NOT NULL,
    created_at TEXT NOT NULL
);
CREATE INDEX evidence_bundles_workspace ON evidence_bundles(workspace_id, created_at DESC);

CREATE TABLE imported_bundle_reviews (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    bundle_id TEXT NOT NULL,
    format_version TEXT NOT NULL,
    manifest TEXT NOT NULL,
    summary TEXT NOT NULL,
    relative_path TEXT NOT NULL,
    integrity_status TEXT NOT NULL CHECK(integrity_status IN (
        'verified','modified','missing','unverified','unsupported_format'
    )),
    source_file_name TEXT,
    imported_at TEXT NOT NULL,
    last_checked_at TEXT
);
CREATE INDEX imported_bundle_reviews_workspace ON imported_bundle_reviews(workspace_id, imported_at DESC);

INSERT INTO report_templates (id, name, description, version, sections, built_in, updated_at) VALUES
('incident_investigation', 'Incident Investigation Report', 'General incident investigation with objective, timeline, findings, supporting evidence and resolution status.', 1,
 '[{"key":"executive_summary","title":"Executive summary"},{"key":"investigation_reference","title":"Investigation reference"},{"key":"objective","title":"Investigation objective"},{"key":"scope","title":"Investigation scope"},{"key":"environments","title":"Database environments examined"},{"key":"methodology","title":"Investigation methodology"},{"key":"timeline","title":"Timeline"},{"key":"observations","title":"Observations"},{"key":"verified_findings","title":"Verified findings"},{"key":"verification_results","title":"Verification results"},{"key":"supporting_evidence","title":"Supporting evidence"},{"key":"before_after","title":"Before-and-after comparisons"},{"key":"recommendations","title":"Recommendations"},{"key":"resolution_status","title":"Resolution status"},{"key":"limitations","title":"Limitations"},{"key":"evidence_references","title":"Evidence references"},{"key":"appendix","title":"Appendix"}]',
 1, '2026-12-17T00:00:00.000Z'),
('data_verification', 'Data Verification Report', 'Deterministic rule verification outcomes, violations and expected versus actual values.', 1,
 '[{"key":"executive_summary","title":"Executive summary"},{"key":"scope","title":"Verification scope"},{"key":"rule_definitions","title":"Rule definitions"},{"key":"execution_outcomes","title":"Execution outcomes"},{"key":"violations","title":"Violations"},{"key":"expected_vs_actual","title":"Expected versus actual values"},{"key":"supporting_evidence","title":"Supporting evidence"},{"key":"limitations","title":"Limitations"},{"key":"evidence_references","title":"Evidence references"}]',
 1, '2026-12-17T00:00:00.000Z'),
('payment_reconciliation', 'Payment Reconciliation Report', 'Configured reconciliation scope, expected and observed totals, discrepancies and relevant transactions. Does not treat records as settled funds unless the configured rules establish that.', 1,
 '[{"key":"executive_summary","title":"Executive summary"},{"key":"reconciliation_scope","title":"Configured reconciliation scope"},{"key":"expected_totals","title":"Expected totals"},{"key":"observed_totals","title":"Observed totals"},{"key":"discrepancies","title":"Detected discrepancies"},{"key":"relevant_transactions","title":"Relevant transactions"},{"key":"supporting_evidence","title":"Supporting evidence"},{"key":"limitations","title":"Limitations"},{"key":"evidence_references","title":"Evidence references"}]',
 1, '2026-12-17T00:00:00.000Z'),
('deployment_verification', 'Deployment Verification Report', 'Baseline and follow-up verification comparison with resolved, persistent and newly identified violations.', 1,
 '[{"key":"executive_summary","title":"Executive summary"},{"key":"baseline","title":"Baseline verification"},{"key":"followup","title":"Follow-up verification"},{"key":"resolved_violations","title":"Resolved violations"},{"key":"persistent_violations","title":"Persistent violations"},{"key":"new_violations","title":"Newly identified violations"},{"key":"comparison_limitations","title":"Comparison limitations"},{"key":"supporting_evidence","title":"Supporting evidence"},{"key":"evidence_references","title":"Evidence references"}]',
 1, '2026-12-17T00:00:00.000Z'),
('data_comparison', 'Data Comparison Report', 'Compared sources, capture timestamps, key matching and added, removed, changed or unmatched records.', 1,
 '[{"key":"executive_summary","title":"Executive summary"},{"key":"compared_sources","title":"Compared sources"},{"key":"capture_timestamps","title":"Capture timestamps"},{"key":"matching_keys","title":"Matching keys"},{"key":"added_records","title":"Added records"},{"key":"removed_records","title":"Removed records"},{"key":"changed_values","title":"Changed values"},{"key":"unmatched_records","title":"Unmatched records"},{"key":"comparison_limitations","title":"Comparison limitations"},{"key":"supporting_evidence","title":"Supporting evidence"},{"key":"evidence_references","title":"Evidence references"}]',
 1, '2026-12-17T00:00:00.000Z');
