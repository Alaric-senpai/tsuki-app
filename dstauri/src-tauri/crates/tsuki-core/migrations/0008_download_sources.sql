-- Per-item download source, resolved lazily and shown on detail pages.
ALTER TABLE series ADD COLUMN download_source TEXT;
ALTER TABLE episodes ADD COLUMN download_source TEXT;
ALTER TABLE episodes ADD COLUMN source_resolved INTEGER NOT NULL DEFAULT 0;

ALTER TABLE series ADD COLUMN source_resolved INTEGER NOT NULL DEFAULT 0;
CREATE INDEX IF NOT EXISTS idx_episodes_source_resolved ON episodes (series_id, source_resolved);
