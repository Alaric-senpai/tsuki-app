-- User-selectable replacement links for episodes whose resolved media is dead
-- (e.g. a Streamplay embed). Options are stored, never applied automatically:
-- the user must explicitly pick one before an episode URL is changed.

CREATE TABLE IF NOT EXISTS replacement_options (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    source_url TEXT NOT NULL,
    url TEXT NOT NULL,
    title TEXT NOT NULL,
    source TEXT NOT NULL,
    duration INTEGER NOT NULL DEFAULT 0,
    score INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_replacement_options_source_url
    ON replacement_options (source_url);
CREATE UNIQUE INDEX IF NOT EXISTS idx_replacement_options_unique
    ON replacement_options (source_url, url);
