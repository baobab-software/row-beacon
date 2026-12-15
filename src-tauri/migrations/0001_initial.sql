-- Initial RowBeacon local application schema.
-- This database is independent of every database the user connects to.

CREATE TABLE workspaces (
    id          TEXT PRIMARY KEY,
    name        TEXT NOT NULL,
    description TEXT,
    is_default  INTEGER NOT NULL DEFAULT 0 CHECK (is_default IN (0, 1)),
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);

-- At most one default workspace can exist.
CREATE UNIQUE INDEX workspaces_one_default
    ON workspaces (is_default)
    WHERE is_default = 1;

INSERT OR IGNORE INTO workspaces (id, name, description, is_default, created_at, updated_at)
VALUES (
    '00000000-0000-0000-0000-000000000001',
    'Default Workspace',
    'Your local RowBeacon workspace.',
    1,
    strftime('%Y-%m-%dT%H:%M:%fZ', 'now'),
    strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
);

CREATE TABLE connections (
    id                    TEXT PRIMARY KEY,
    workspace_id          TEXT NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    name                  TEXT NOT NULL,
    engine                TEXT NOT NULL CHECK (engine IN ('postgresql', 'mysql', 'mariadb', 'sqlite', 'sqlserver')),
    host                  TEXT NOT NULL DEFAULT '',
    port                  INTEGER CHECK (port IS NULL OR (port > 0 AND port <= 65535)),
    database_name         TEXT NOT NULL DEFAULT '',
    username              TEXT NOT NULL DEFAULT '',
    credential_ref        TEXT,
    environment           TEXT NOT NULL DEFAULT 'development'
                              CHECK (environment IN ('development', 'testing', 'staging', 'production', 'other')),
    color                 TEXT,
    description           TEXT,
    ssl_mode              TEXT NOT NULL DEFAULT 'verify-full'
                              CHECK (ssl_mode IN ('disable', 'prefer', 'require', 'verify-ca', 'verify-full')),
    read_only             INTEGER NOT NULL DEFAULT 0 CHECK (read_only IN (0, 1)),
    connection_timeout_ms INTEGER NOT NULL DEFAULT 10000,
    query_timeout_ms      INTEGER NOT NULL DEFAULT 30000,
    configuration_json    TEXT NOT NULL DEFAULT '{}',
    last_connected_at     TEXT,
    created_at            TEXT NOT NULL,
    updated_at            TEXT NOT NULL
);

CREATE INDEX connections_workspace ON connections (workspace_id, name);

CREATE TABLE connection_history (
    id              TEXT PRIMARY KEY,
    workspace_id    TEXT NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    connection_id   TEXT NOT NULL REFERENCES connections (id) ON DELETE CASCADE,
    connected_at    TEXT NOT NULL,
    disconnected_at TEXT,
    status          TEXT NOT NULL CHECK (status IN ('connected', 'disconnected', 'error')),
    duration_ms     INTEGER,
    error_code      TEXT
);

CREATE INDEX connection_history_recent
    ON connection_history (workspace_id, connected_at DESC);

CREATE INDEX connection_history_connection
    ON connection_history (connection_id, connected_at DESC);

CREATE TABLE settings (
    id         TEXT PRIMARY KEY,
    scope      TEXT NOT NULL CHECK (scope IN ('application', 'workspace')),
    scope_id   TEXT NOT NULL DEFAULT '',
    key        TEXT NOT NULL,
    value_json TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE (scope, scope_id, key)
);
