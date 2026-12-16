-- RowBeacon v0.5.0 anomaly detection and dataset comparison persistence.
-- Definitions remain separate from verification rules so statistical
-- observations are never presented as verified rule violations.

CREATE TABLE verification_anomalies (
    id           TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    spec         TEXT NOT NULL CHECK(length(spec) <= 8192),
    created_at   TEXT NOT NULL,
    updated_at   TEXT NOT NULL
);
CREATE INDEX verification_anomalies_workspace
    ON verification_anomalies(workspace_id, updated_at DESC);

CREATE TABLE verification_anomaly_runs (
    id              TEXT PRIMARY KEY,
    workspace_id    TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    anomaly_id      TEXT REFERENCES verification_anomalies(id) ON DELETE SET NULL,
    investigation_id TEXT REFERENCES investigations(id) ON DELETE SET NULL,
    spec            TEXT NOT NULL CHECK(length(spec) <= 8192),
    started_at      TEXT NOT NULL,
    finished_at     TEXT,
    status          TEXT NOT NULL CHECK(status IN ('running','completed','failed','cancelled')),
    result          TEXT CHECK(length(result) <= 65536),
    error           TEXT
);
CREATE INDEX verification_anomaly_runs_workspace
    ON verification_anomaly_runs(workspace_id, started_at DESC);
CREATE INDEX verification_anomaly_runs_investigation
    ON verification_anomaly_runs(investigation_id, started_at DESC);

CREATE TABLE verification_comparisons (
    id           TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    baseline     TEXT NOT NULL,
    followup     TEXT NOT NULL,
    options      TEXT NOT NULL,
    started_at   TEXT NOT NULL,
    finished_at  TEXT,
    status       TEXT NOT NULL CHECK(status IN ('running','completed','failed','cancelled')),
    result       TEXT CHECK(length(result) <= 65536),
    error        TEXT
);
CREATE INDEX verification_comparisons_workspace
    ON verification_comparisons(workspace_id, started_at DESC);
