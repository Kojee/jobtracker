-- Scans and description fetches run in the background as "runs": `start_scan` / `start_fetch_details` return at
-- once, `get_run` reports progress. A run is a scan_run row (kept under its old name: snapshots point to it) with
-- a kind, a status and progress counters; each finished item (a company, a position) adds a run_result.
--
-- status: running, finished, cancelled, failed, interrupted (the app stopped while it ran: its heartbeat went
-- stale). Runs from before this migration are finished, or interrupted when they never finished.

ALTER TABLE scan_run ADD COLUMN kind TEXT NOT NULL DEFAULT 'scan';
ALTER TABLE scan_run ADD COLUMN status TEXT NOT NULL DEFAULT 'finished';
ALTER TABLE scan_run ADD COLUMN params TEXT NOT NULL DEFAULT '{}';
ALTER TABLE scan_run ADD COLUMN total INTEGER NOT NULL DEFAULT 0;
ALTER TABLE scan_run ADD COLUMN done INTEGER NOT NULL DEFAULT 0;
ALTER TABLE scan_run ADD COLUMN failed INTEGER NOT NULL DEFAULT 0;
ALTER TABLE scan_run ADD COLUMN error TEXT NOT NULL DEFAULT '';
ALTER TABLE scan_run ADD COLUMN heartbeat_at TEXT;
ALTER TABLE scan_run ADD COLUMN cancel_requested INTEGER NOT NULL DEFAULT 0;

UPDATE scan_run SET status = 'interrupted', error = 'never finished' WHERE finished_at IS NULL;
UPDATE scan_run SET total = (SELECT count(*) FROM snapshot WHERE snapshot.run_id = scan_run.id),
    done = (SELECT count(*) FROM snapshot WHERE snapshot.run_id = scan_run.id);
CREATE INDEX scan_run_status ON scan_run(status);

CREATE TABLE run_result (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    run_id INTEGER NOT NULL REFERENCES scan_run(id) ON DELETE CASCADE,
    failed INTEGER NOT NULL DEFAULT 0,
    -- JSON: a scan's per-company result, a description fetch's per-position result.
    data TEXT NOT NULL,
    created_at TEXT NOT NULL
);
CREATE INDEX run_result_run ON run_result(run_id, id);
