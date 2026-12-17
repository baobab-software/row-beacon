-- Accommodate bounded configurations even when their literals expand in JSON.
CREATE TABLE verification_rule_versions_new (
    rule_id TEXT NOT NULL REFERENCES verification_rules(id) ON DELETE CASCADE,
    version INTEGER NOT NULL,
    config TEXT NOT NULL CHECK(length(config) <= 131072),
    PRIMARY KEY(rule_id, version)
);
CREATE TABLE verification_runs_new (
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
    FOREIGN KEY(rule_id, version) REFERENCES verification_rule_versions_new(rule_id, version) ON DELETE RESTRICT
);

INSERT INTO verification_rule_versions_new SELECT * FROM verification_rule_versions;
INSERT INTO verification_runs_new SELECT * FROM verification_runs;
DROP TABLE verification_runs;
DROP TABLE verification_rule_versions;
ALTER TABLE verification_rule_versions_new RENAME TO verification_rule_versions;
ALTER TABLE verification_runs_new RENAME TO verification_runs;
CREATE INDEX verification_runs_workspace ON verification_runs(workspace_id, started_at DESC);

CREATE TABLE verification_anomalies_new (
    id           TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    spec         TEXT NOT NULL CHECK(length(spec) <= 131072),
    created_at   TEXT NOT NULL,
    updated_at   TEXT NOT NULL
);

CREATE TABLE verification_anomaly_runs_new (
    id              TEXT PRIMARY KEY,
    workspace_id    TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    anomaly_id      TEXT REFERENCES verification_anomalies_new(id) ON DELETE SET NULL,
    investigation_id TEXT REFERENCES investigations(id) ON DELETE SET NULL,
    spec            TEXT NOT NULL CHECK(length(spec) <= 131072),
    started_at      TEXT NOT NULL,
    finished_at     TEXT,
    status          TEXT NOT NULL CHECK(status IN ('running','completed','failed','cancelled')),
    result          TEXT CHECK(length(result) <= 65536),
    error           TEXT,
    observation_investigation_id TEXT REFERENCES investigations(id) ON DELETE SET NULL
);

INSERT INTO verification_anomalies_new SELECT * FROM verification_anomalies;
INSERT INTO verification_anomaly_runs_new
SELECT r.*, CASE WHEN EXISTS (
    SELECT 1 FROM investigation_entries e
    WHERE e.investigation_id=r.investigation_id AND e.kind='finding'
      AND json_extract(e.body, '$.status')='observation'
      AND instr(json_extract(e.body, '$.description'), 'Anomaly run ' || r.id || ' · ') = 1
) THEN r.investigation_id END
FROM verification_anomaly_runs r;
DROP TABLE verification_anomaly_runs;
DROP TABLE verification_anomalies;
ALTER TABLE verification_anomalies_new RENAME TO verification_anomalies;
ALTER TABLE verification_anomaly_runs_new RENAME TO verification_anomaly_runs;
CREATE INDEX verification_anomalies_workspace ON verification_anomalies(workspace_id, updated_at DESC);
CREATE INDEX verification_anomaly_runs_workspace ON verification_anomaly_runs(workspace_id, started_at DESC);
CREATE INDEX verification_anomaly_runs_investigation ON verification_anomaly_runs(investigation_id, started_at DESC);
