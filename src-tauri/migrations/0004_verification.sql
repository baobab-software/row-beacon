CREATE TABLE verification_rules (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    enabled INTEGER NOT NULL CHECK(enabled IN (0,1)),
    archived INTEGER NOT NULL CHECK(archived IN (0,1)),
    current_version INTEGER NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX verification_rules_workspace ON verification_rules(workspace_id, updated_at DESC);
CREATE TABLE verification_rule_versions (
    rule_id TEXT NOT NULL REFERENCES verification_rules(id) ON DELETE CASCADE,
    version INTEGER NOT NULL,
    config TEXT NOT NULL CHECK(length(config) <= 16384),
    PRIMARY KEY(rule_id, version)
);
CREATE TABLE verification_runs (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    rule_id TEXT NOT NULL,
    version INTEGER NOT NULL,
    suite_id TEXT REFERENCES verification_suites(id) ON DELETE SET NULL,
    investigation_id TEXT REFERENCES investigations(id) ON DELETE SET NULL,
    started_at TEXT NOT NULL,
    finished_at TEXT,
    status TEXT NOT NULL CHECK(status IN ('running','completed','failed','cancelled')),
    result TEXT CHECK(length(result) <= 65536),
    error TEXT,
    FOREIGN KEY(rule_id, version) REFERENCES verification_rule_versions(rule_id, version) ON DELETE RESTRICT
);
CREATE INDEX verification_runs_workspace ON verification_runs(workspace_id, started_at DESC);
CREATE TABLE verification_suites (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    rule_ids TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE TABLE verification_snapshots (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    investigation_id TEXT REFERENCES investigations(id) ON DELETE SET NULL,
    source TEXT NOT NULL,
    captured_at TEXT NOT NULL,
    payload TEXT NOT NULL CHECK(length(payload) <= 1048576)
);
CREATE INDEX verification_snapshots_workspace ON verification_snapshots(workspace_id, captured_at DESC);
