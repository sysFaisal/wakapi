CREATE TABLE IF NOT EXISTS users (
    id TEXT PRIMARY KEY,
    api_key TEXT UNIQUE,
    email TEXT,
    password TEXT,
    created_at INTEGER,
    last_logged_in_at INTEGER,
    has_data BOOLEAN DEFAULT 0,
    heartbeats_timeout_sec INTEGER DEFAULT 600
);

CREATE TABLE IF NOT EXISTS api_keys (
    api_key TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    read_only BOOLEAN DEFAULT 0,
    label TEXT
);

CREATE TABLE IF NOT EXISTS heartbeats (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    entity TEXT NOT NULL,
    type TEXT,
    category TEXT,
    project TEXT,
    branch TEXT,
    language TEXT,
    is_write BOOLEAN,
    editor TEXT,
    ai_model TEXT,
    operating_system TEXT,
    machine TEXT,
    user_agent TEXT,
    time INTEGER NOT NULL,
    hash TEXT UNIQUE,
    origin TEXT,
    origin_id TEXT,
    created_at INTEGER NOT NULL,
    lines INTEGER,
    line_no INTEGER,
    cursorpos INTEGER,
    line_deletions INTEGER,
    line_additions INTEGER,
    project_root_count INTEGER,
    ai_line_changes INTEGER,
    ai_session TEXT,
    ai_input_tokens INTEGER,
    ai_output_tokens INTEGER,
    ai_cached_input_tokens INTEGER,
    ai_prompt_length INTEGER,
    human_line_changes INTEGER
);

CREATE INDEX IF NOT EXISTS idx_time_user_project_lang ON heartbeats(user_id, time, project, language);
CREATE INDEX IF NOT EXISTS idx_user_project_time ON heartbeats(user_id, project, time);
CREATE INDEX IF NOT EXISTS idx_time ON heartbeats(time);
CREATE INDEX IF NOT EXISTS idx_api_key_user ON api_keys(user_id);
CREATE INDEX IF NOT EXISTS idx_user_email ON users(email);
