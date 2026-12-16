-- What a tool call changed, so it can be undone: one change_set per call, one change_entry per row written, with the
-- row before and after. The triggers that fill change_entry are created by `changes::install_triggers` from the
-- tables' current columns. They write only while change_active holds a set, which is only inside `changes::record`.

CREATE TABLE change_set (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    at TEXT NOT NULL,
    actor TEXT NOT NULL,
    tool TEXT NOT NULL,
    summary TEXT NOT NULL DEFAULT '',
    -- Set on the change that undid another.
    undoes INTEGER REFERENCES change_set(id) ON DELETE SET NULL,
    undone_at TEXT
);
CREATE INDEX change_set_undoes ON change_set(undoes);

CREATE TABLE change_entry (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    change_set_id INTEGER NOT NULL REFERENCES change_set(id) ON DELETE CASCADE,
    kind TEXT NOT NULL,
    entity_id INTEGER NOT NULL,
    op TEXT NOT NULL,
    -- JSON objects: the whole row for create and delete, the changed columns for update.
    before TEXT,
    after TEXT
);
CREATE INDEX change_entry_set ON change_entry(change_set_id);

CREATE TABLE change_active (set_id INTEGER NOT NULL);
