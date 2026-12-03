-- Guiones del teleprompter (se guardan por defecto; D-003). Cada guardado incrementa `revision`.
CREATE TABLE scripts (
    id             TEXT PRIMARY KEY NOT NULL,
    title          TEXT NOT NULL,
    language       TEXT NOT NULL,
    target_minutes REAL,
    revision       INTEGER NOT NULL DEFAULT 1,
    updated_at     TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE TABLE script_sections (
    id          TEXT PRIMARY KEY NOT NULL,
    script_id   TEXT NOT NULL REFERENCES scripts(id) ON DELETE CASCADE,
    order_index INTEGER NOT NULL,
    title       TEXT NOT NULL,
    content     TEXT NOT NULL
);

CREATE INDEX idx_script_sections_script ON script_sections (script_id, order_index);
