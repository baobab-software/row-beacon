-- Repair claims for generated findings whose review status has changed.
UPDATE verification_anomaly_runs AS run
SET observation_investigation_id = run.investigation_id
WHERE run.observation_investigation_id IS NULL
  AND run.investigation_id IS NOT NULL
  AND EXISTS (
    SELECT 1 FROM investigation_entries entry
    WHERE entry.investigation_id = run.investigation_id
      AND (
        (entry.kind = 'finding' AND instr(json_extract(entry.body, '$.description'), 'Anomaly run ' || run.id || ' · ') = 1)
        OR
        (entry.kind = 'note' AND instr(json_extract(entry.body, '$.text'), 'Anomaly run ' || run.id || ' · ') = 1
         AND EXISTS (SELECT 1 FROM investigation_finding_references ref WHERE ref.reference_id = entry.id))
      )
  );
