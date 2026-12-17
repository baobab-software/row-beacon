CREATE TABLE automation_playbooks (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    current_version INTEGER NOT NULL CHECK (current_version > 0),
    state TEXT NOT NULL CHECK (state IN ('enabled','disabled','archived')),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE INDEX automation_playbooks_workspace ON automation_playbooks(workspace_id, updated_at DESC);

CREATE TABLE automation_versions (
    playbook_id TEXT NOT NULL REFERENCES automation_playbooks(id) ON DELETE CASCADE,
    version INTEGER NOT NULL,
    definition TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (playbook_id, version)
);

CREATE TABLE automation_approvals (
    playbook_id TEXT NOT NULL,
    version INTEGER NOT NULL,
    scope_hash TEXT NOT NULL,
    approved_at INTEGER NOT NULL,
    PRIMARY KEY (playbook_id, version),
    FOREIGN KEY (playbook_id, version) REFERENCES automation_versions(playbook_id, version) ON DELETE CASCADE
);

CREATE TABLE automation_runs (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    playbook_id TEXT NOT NULL,
    version INTEGER NOT NULL,
    connection_id TEXT NOT NULL,
    trigger TEXT NOT NULL,
    schedule_id TEXT,
    due_at INTEGER,
    started_at INTEGER NOT NULL,
    finished_at INTEGER,
    status TEXT NOT NULL,
    error_code TEXT,
    FOREIGN KEY (playbook_id, version) REFERENCES automation_versions(playbook_id, version) ON DELETE RESTRICT,
    UNIQUE(schedule_id, due_at)
);
CREATE INDEX automation_runs_workspace ON automation_runs(workspace_id, started_at DESC);
CREATE UNIQUE INDEX automation_connection_busy ON automation_runs(connection_id) WHERE status='running';

CREATE TABLE automation_step_runs (
    run_id TEXT NOT NULL REFERENCES automation_runs(id) ON DELETE CASCADE,
    step_id TEXT NOT NULL,
    position INTEGER NOT NULL,
    status TEXT NOT NULL,
    result TEXT,
    error_code TEXT,
    started_at INTEGER NOT NULL,
    finished_at INTEGER NOT NULL,
    PRIMARY KEY (run_id, step_id)
);

CREATE TABLE automation_incidents (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    fingerprint TEXT NOT NULL,
    playbook_id TEXT NOT NULL,
    connection_id TEXT NOT NULL,
    rule_id TEXT NOT NULL,
    latest_run TEXT NOT NULL REFERENCES automation_runs(id),
    verification_run TEXT NOT NULL,
    investigation_id TEXT REFERENCES investigations(id) ON DELETE SET NULL,
    severity TEXT NOT NULL,
    status TEXT NOT NULL,
    title TEXT NOT NULL,
    first_detected INTEGER NOT NULL,
    last_detected INTEGER NOT NULL,
    occurrences INTEGER NOT NULL DEFAULT 1,
    note TEXT NOT NULL DEFAULT '',
    resolved_at INTEGER,
    UNIQUE(workspace_id, fingerprint)
);
CREATE INDEX automation_incidents_workspace ON automation_incidents(workspace_id, last_detected DESC);

CREATE TABLE automation_occurrences (
    incident_id TEXT NOT NULL REFERENCES automation_incidents(id) ON DELETE CASCADE,
    run_id TEXT NOT NULL REFERENCES automation_runs(id) ON DELETE CASCADE,
    step_id TEXT NOT NULL,
    verification_run TEXT NOT NULL,
    PRIMARY KEY (incident_id, run_id, step_id)
);

CREATE TABLE automation_notifications (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    run_id TEXT REFERENCES automation_runs(id) ON DELETE CASCADE,
    incident_id TEXT REFERENCES automation_incidents(id) ON DELETE CASCADE,
    event TEXT NOT NULL,
    severity TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    read_at INTEGER,
    UNIQUE(run_id, incident_id, event)
);
CREATE INDEX automation_notifications_workspace ON automation_notifications(workspace_id, created_at DESC);

CREATE TABLE automation_schedules (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    playbook_id TEXT NOT NULL,
    version INTEGER NOT NULL,
    specification TEXT NOT NULL,
    parameters TEXT NOT NULL,
    next_at INTEGER,
    last_at INTEGER,
    state TEXT NOT NULL,
    revision TEXT NOT NULL,
    FOREIGN KEY (playbook_id, version) REFERENCES automation_versions(playbook_id, version) ON DELETE CASCADE
);
CREATE INDEX automation_due ON automation_schedules(next_at) WHERE state='enabled';

CREATE TABLE automation_controls (
    workspace_id TEXT PRIMARY KEY REFERENCES workspaces(id) ON DELETE CASCADE,
    paused INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE automation_notification_settings (
    workspace_id TEXT PRIMARY KEY REFERENCES workspaces(id) ON DELETE CASCADE,
    desktop_enabled INTEGER NOT NULL,
    desktop_since INTEGER NOT NULL,
    events TEXT NOT NULL,
    severities TEXT NOT NULL,
    playbook_id TEXT,
    connection_id TEXT
);

CREATE TABLE automation_desktop_delivered (
    notification_id TEXT PRIMARY KEY REFERENCES automation_notifications(id) ON DELETE CASCADE
);

CREATE TABLE automation_webhooks (
    workspace_id TEXT PRIMARY KEY REFERENCES workspaces(id) ON DELETE CASCADE,
    revision TEXT NOT NULL,
    endpoint TEXT NOT NULL,
    enabled INTEGER NOT NULL,
    enabled_since INTEGER NOT NULL,
    events TEXT NOT NULL,
    credential_ref TEXT
);

CREATE TABLE automation_webhook_deliveries (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    notification_id TEXT REFERENCES automation_notifications(id) ON DELETE CASCADE,
    revision TEXT NOT NULL,
    attempts INTEGER NOT NULL,
    next_at INTEGER NOT NULL,
    status TEXT NOT NULL,
    http_status INTEGER,
    UNIQUE(notification_id, revision)
);
CREATE INDEX automation_deliveries_due ON automation_webhook_deliveries(status,next_at);

ALTER TABLE verification_runs ADD COLUMN automation_run_id TEXT REFERENCES automation_runs(id) ON DELETE SET NULL;
CREATE INDEX verification_runs_automation ON verification_runs(automation_run_id) WHERE automation_run_id IS NOT NULL;
