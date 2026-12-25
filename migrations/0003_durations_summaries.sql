-- Fase 2: persistent durations, summaries and summary items (GORM-compatible column names).

CREATE TABLE IF NOT EXISTS durations (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id TEXT NOT NULL,
    time INTEGER NOT NULL,
    duration INTEGER NOT NULL,
    project TEXT,
    language TEXT,
    editor TEXT,
    operating_system TEXT,
    machine TEXT,
    category TEXT,
    ai_model TEXT,
    branch TEXT,
    entity TEXT,
    extension TEXT,
    num_heartbeats INTEGER,
    group_hash varchar(17),
    timeout INTEGER NOT NULL DEFAULT 600000000000,
    CONSTRAINT fk_durations_user FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE ON UPDATE CASCADE
);
CREATE INDEX IF NOT EXISTS idx_time_duration_user ON durations(user_id, time);

CREATE TABLE IF NOT EXISTS summaries (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id TEXT NOT NULL,
    from_time INTEGER NOT NULL,
    to_time INTEGER NOT NULL,
    num_heartbeats INTEGER,
    CONSTRAINT fk_summaries_user FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE ON UPDATE CASCADE
);
CREATE INDEX IF NOT EXISTS idx_time_summary_user ON summaries(user_id, from_time, to_time);

CREATE TABLE IF NOT EXISTS summary_items (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    summary_id integer,
    type integer,
    key TEXT,
    total integer,
    CONSTRAINT fk_summaries_projects FOREIGN KEY (summary_id) REFERENCES summaries(id) ON DELETE CASCADE ON UPDATE CASCADE
);
CREATE INDEX IF NOT EXISTS idx_summary_item_summary ON summary_items(summary_id);
CREATE INDEX IF NOT EXISTS idx_type ON summary_items(type);
