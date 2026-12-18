-- Deleting a company or position hides it instead of removing the row, so scans recognise a deleted posting and do
-- not add it again. A position is live when neither it nor its company is deleted.
--
-- Reads go through the live_* views. SQL that must see deleted rows reads the table and says so with the
-- comment /* incl. deleted */ (checked by a test in `model`).

ALTER TABLE company ADD COLUMN deleted_at TEXT;
ALTER TABLE position ADD COLUMN deleted_at TEXT;

CREATE VIEW live_company AS
SELECT id, name, careers_url, website, scrape_status, scrape_note, adapter, last_scanned_at,
    last_checked_manually_at, notes, created_at
FROM company WHERE deleted_at IS NULL;

CREATE VIEW live_position AS
SELECT id, company_id, title, url, location, description, salary, external_id, source, status, applied_at,
    interviewed_at, rejected_at, next_action, contact, notes, is_open, first_seen_at, last_seen_at, closed_at,
    match_score, match_rationale, match_profile_version, matched_at, skills_extracted_at, posted_at, prepared_at,
    prep_note, prep_answers, created_at, updated_at
FROM position
WHERE deleted_at IS NULL AND company_id IN (SELECT id FROM company WHERE deleted_at IS NULL);
