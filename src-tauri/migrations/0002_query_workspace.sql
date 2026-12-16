CREATE TABLE query_history (
    id TEXT NOT NULL,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    connection_id TEXT REFERENCES connections(id) ON DELETE SET NULL,
    database_name TEXT,
    schema_name TEXT,
    sql TEXT NOT NULL,
    executed_at TEXT NOT NULL,
    elapsed_ms INTEGER NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('succeeded', 'failed', 'cancelled', 'timeout')),
    returned_rows INTEGER NOT NULL,
    affected_rows INTEGER NOT NULL,
    error_code TEXT,
    PRIMARY KEY (workspace_id, id)
);
CREATE INDEX query_history_recent ON query_history (workspace_id, executed_at DESC);

CREATE TABLE saved_queries (
    id TEXT NOT NULL,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    connection_id TEXT REFERENCES connections(id) ON DELETE SET NULL,
    payload TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    PRIMARY KEY (workspace_id, id)
);

UPDATE connections SET read_only = 1 WHERE environment = 'production';

CREATE TABLE schema_cache_metadata (
    connection_id TEXT NOT NULL REFERENCES connections(id) ON DELETE CASCADE,
    database_name TEXT NOT NULL,
    kind TEXT NOT NULL,
    refreshed_at TEXT NOT NULL,
    entry_count INTEGER NOT NULL,
    PRIMARY KEY (connection_id, database_name, kind)
);
