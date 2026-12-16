CREATE TABLE investigations (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    connection_id TEXT REFERENCES connections(id) ON DELETE SET NULL,
    title TEXT NOT NULL,
    description TEXT NOT NULL,
    objective TEXT NOT NULL,
    status TEXT NOT NULL CHECK(status IN ('open','in_progress','on_hold','resolved','archived')),
    priority TEXT NOT NULL CHECK(priority IN ('low','medium','high','critical')),
    category TEXT NOT NULL,
    tags TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    resolved_at TEXT,
    archived_at TEXT
);
CREATE INDEX investigations_workspace_updated ON investigations(workspace_id, updated_at DESC);
CREATE TABLE investigation_entries (
    id TEXT PRIMARY KEY,
    investigation_id TEXT NOT NULL REFERENCES investigations(id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK(kind IN ('activity','query','bookmark','note','finding')),
    body TEXT NOT NULL CHECK(length(body) <= 32768),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX investigation_entries_recent ON investigation_entries(investigation_id, kind, created_at DESC);
CREATE TABLE investigation_finding_references (
    finding_id TEXT NOT NULL REFERENCES investigation_entries(id) ON DELETE CASCADE,
    reference_id TEXT NOT NULL REFERENCES investigation_entries(id) ON DELETE RESTRICT,
    PRIMARY KEY(finding_id, reference_id)
);
