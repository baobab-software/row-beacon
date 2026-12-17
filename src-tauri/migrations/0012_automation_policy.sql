CREATE TABLE automation_policy (
    workspace_id TEXT PRIMARY KEY REFERENCES workspaces(id) ON DELETE CASCADE,
    concurrent_runs INTEGER NOT NULL CHECK (concurrent_runs BETWEEN 1 AND 4),
    history_days INTEGER NOT NULL CHECK (history_days BETWEEN 7 AND 3650),
    evidence_limit_mib INTEGER NOT NULL CHECK (evidence_limit_mib BETWEEN 1 AND 1024),
    evidence_days INTEGER CHECK (evidence_days BETWEEN 7 AND 3650)
);

ALTER TABLE automation_webhooks ADD COLUMN auth_mode TEXT NOT NULL DEFAULT 'bearer' CHECK (auth_mode IN ('bearer','hmac_sha256'));
ALTER TABLE automation_notification_settings ADD COLUMN rule_id TEXT;
ALTER TABLE automation_step_runs ADD COLUMN attempts INTEGER NOT NULL DEFAULT 1;
CREATE INDEX automation_runs_retention ON automation_runs(workspace_id,finished_at) WHERE status<>'running';
CREATE INDEX automation_incidents_latest_run ON automation_incidents(latest_run);
CREATE INDEX automation_occurrences_run ON automation_occurrences(run_id);
CREATE INDEX automation_evidence_retention ON evidence_items(workspace_id,captured_at) WHERE capture_method IN ('automation_verification_summary','automation_database_records') AND deleted_at IS NULL;

ALTER TABLE automation_incidents ADD COLUMN group_fingerprint TEXT;
ALTER TABLE automation_incidents ADD COLUMN recurred_from TEXT REFERENCES automation_incidents(id) ON DELETE SET NULL;
CREATE INDEX automation_incidents_recurrence ON automation_incidents(workspace_id,coalesce(group_fingerprint,fingerprint),first_detected DESC);
