-- Why the user passed on a position (status not_interested), in their words. /match reads it with the other
-- decisions the user made, so positions like the ones they turned down score lower.

ALTER TABLE position ADD COLUMN pass_reason TEXT NOT NULL DEFAULT '';

DROP VIEW live_position;
CREATE VIEW live_position AS
SELECT id, company_id, title, url, location, description, salary, external_id, source, status, applied_at,
    interviewed_at, rejected_at, next_action, contact, notes, is_open, first_seen_at, last_seen_at, closed_at,
    match_score, match_rationale, match_profile_version, matched_at, skills_extracted_at, posted_at, prepared_at,
    prep_note, prep_answers, created_at, updated_at, pass_reason
FROM position
WHERE deleted_at IS NULL AND company_id IN (SELECT id FROM company WHERE deleted_at IS NULL);
