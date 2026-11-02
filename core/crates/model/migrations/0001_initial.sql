-- Schema ported from the Django app (tracker_* tables), without Django's auth/admin/session tables.
-- Dates are stored as RFC 3339 text in UTC; booleans as 0/1; JSON columns as JSON text.

CREATE TABLE company (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL UNIQUE,
    careers_url TEXT NOT NULL DEFAULT '',
    website TEXT NOT NULL DEFAULT '',
    scrape_status TEXT NOT NULL DEFAULT 'untested',
    scrape_note TEXT NOT NULL DEFAULT '',
    adapter TEXT NOT NULL DEFAULT '',
    last_scanned_at TEXT,
    last_checked_manually_at TEXT,
    notes TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL
);

CREATE TABLE position (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    company_id INTEGER NOT NULL REFERENCES company(id) ON DELETE CASCADE,
    title TEXT NOT NULL,
    url TEXT NOT NULL DEFAULT '',
    location TEXT NOT NULL DEFAULT '',
    description TEXT NOT NULL DEFAULT '',
    salary TEXT NOT NULL DEFAULT '',
    external_id TEXT NOT NULL DEFAULT '',
    source TEXT NOT NULL DEFAULT 'manual',
    status TEXT NOT NULL DEFAULT 'new',
    applied_at TEXT,
    interviewed_at TEXT,
    rejected_at TEXT,
    next_action TEXT NOT NULL DEFAULT '',
    contact TEXT NOT NULL DEFAULT '',
    notes TEXT NOT NULL DEFAULT '',
    is_open INTEGER NOT NULL DEFAULT 1,
    first_seen_at TEXT NOT NULL,
    last_seen_at TEXT NOT NULL,
    closed_at TEXT,
    match_score INTEGER,
    match_rationale TEXT NOT NULL DEFAULT '',
    match_profile_version INTEGER,
    matched_at TEXT,
    skills_extracted_at TEXT,
    posted_at TEXT,
    prepared_at TEXT,
    prep_note TEXT NOT NULL DEFAULT '',
    prep_answers TEXT NOT NULL DEFAULT '[]',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX position_company_id ON position(company_id);
CREATE INDEX position_is_open_status ON position(is_open, status);

CREATE TABLE comment (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    position_id INTEGER NOT NULL REFERENCES position(id) ON DELETE CASCADE,
    text TEXT NOT NULL,
    created_at TEXT NOT NULL
);
CREATE INDEX comment_position_id ON comment(position_id);

CREATE TABLE profile (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    cv_file TEXT NOT NULL DEFAULT '',
    cv_text TEXT NOT NULL DEFAULT '',
    cv_uploaded_at TEXT,
    data TEXT NOT NULL DEFAULT '{}',
    preferences TEXT NOT NULL DEFAULT '',
    projects TEXT NOT NULL DEFAULT '',
    filter_locations TEXT NOT NULL DEFAULT '[]',
    filter_keywords TEXT NOT NULL DEFAULT '[]',
    filter_exclude_keywords TEXT NOT NULL DEFAULT '[]',
    filter_exclude_locations TEXT NOT NULL DEFAULT '[]',
    application_fields TEXT NOT NULL DEFAULT '{}',
    version INTEGER NOT NULL DEFAULT 0,
    profile_extracted_at TEXT,
    updated_at TEXT NOT NULL
);

CREATE TABLE answer (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    question TEXT NOT NULL,
    answer TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE scan_run (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    started_at TEXT NOT NULL,
    finished_at TEXT,
    summary TEXT NOT NULL DEFAULT '{}'
);

CREATE TABLE snapshot (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    run_id INTEGER NOT NULL REFERENCES scan_run(id) ON DELETE CASCADE,
    company_id INTEGER NOT NULL REFERENCES company(id) ON DELETE CASCADE,
    adapter TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL,
    html_path TEXT NOT NULL DEFAULT '',
    text_path TEXT NOT NULL DEFAULT '',
    error TEXT NOT NULL DEFAULT '',
    jobs_found INTEGER NOT NULL DEFAULT 0,
    jobs_kept INTEGER NOT NULL DEFAULT 0,
    jobs_new INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL
);
CREATE INDEX snapshot_company_id ON snapshot(company_id);
CREATE INDEX snapshot_run_id ON snapshot(run_id);
CREATE INDEX snapshot_status ON snapshot(status);

CREATE TABLE capture (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    url TEXT NOT NULL,
    title TEXT NOT NULL DEFAULT '',
    html_path TEXT NOT NULL DEFAULT '',
    text_path TEXT NOT NULL DEFAULT '',
    company_id INTEGER REFERENCES company(id) ON DELETE SET NULL,
    status TEXT NOT NULL DEFAULT 'pending',
    note TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL
);
CREATE INDEX capture_company_id ON capture(company_id);

CREATE TABLE document (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    kind TEXT NOT NULL,
    position_id INTEGER REFERENCES position(id) ON DELETE CASCADE,
    is_base INTEGER NOT NULL DEFAULT 0,
    based_on_id INTEGER REFERENCES document(id) ON DELETE SET NULL,
    source TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT 'never',
    compile_log TEXT NOT NULL DEFAULT '',
    errors TEXT NOT NULL DEFAULT '[]',
    page_count INTEGER,
    compiled_at TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE UNIQUE INDEX one_document_per_kind_per_position ON document(position_id, kind) WHERE position_id IS NOT NULL;
CREATE INDEX document_based_on_id ON document(based_on_id);

CREATE TABLE document_revision (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    document_id INTEGER NOT NULL REFERENCES document(id) ON DELETE CASCADE,
    source TEXT NOT NULL,
    note TEXT NOT NULL DEFAULT '',
    sent INTEGER NOT NULL DEFAULT 0,
    pdf_path TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL
);
CREATE INDEX document_revision_document_id ON document_revision(document_id);

CREATE TABLE skill (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL UNIQUE,
    category TEXT NOT NULL DEFAULT '',
    aliases TEXT NOT NULL DEFAULT '[]',
    level TEXT NOT NULL DEFAULT 'unknown',
    level_set_by_user INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL
);

CREATE TABLE position_skill (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    position_id INTEGER NOT NULL REFERENCES position(id) ON DELETE CASCADE,
    skill_id INTEGER NOT NULL REFERENCES skill(id) ON DELETE CASCADE,
    required INTEGER NOT NULL DEFAULT 1,
    UNIQUE (position_id, skill_id)
);
CREATE INDEX position_skill_skill_id ON position_skill(skill_id);

-- App-level settings (server port, bearer token, data folder layout version). Key/value.
CREATE TABLE setting (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
