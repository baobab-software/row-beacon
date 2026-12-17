CREATE TABLE ai_providers (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    revision TEXT NOT NULL,
    preferences TEXT NOT NULL,
    credential_ref TEXT,
    is_default INTEGER NOT NULL DEFAULT 0
);
CREATE UNIQUE INDEX ai_default_provider ON ai_providers(workspace_id) WHERE is_default = 1;

CREATE TABLE ai_usage (
    id INTEGER PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    provider_id TEXT NOT NULL,
    provider_label TEXT NOT NULL,
    model TEXT NOT NULL,
    input_tokens INTEGER,
    output_tokens INTEGER,
    duration_ms INTEGER NOT NULL,
    estimated_cost_usd REAL,
    error_code TEXT,
    requested_at TEXT NOT NULL
);
CREATE INDEX ai_usage_workspace ON ai_usage(workspace_id, id DESC);
