-- Full wakapi-rs schema for PostgreSQL (idempotent; run at every startup).
-- Mirrors migrations/0001..0005 (sqlite) with dialect-appropriate types.

CREATE TABLE IF NOT EXISTS users (
    id TEXT PRIMARY KEY,
    api_key TEXT UNIQUE,
    email TEXT,
    password TEXT,
    created_at BIGINT,
    last_logged_in_at BIGINT,
    has_data BOOLEAN DEFAULT FALSE,
    heartbeats_timeout_sec INTEGER DEFAULT 600,
    location TEXT,
    start_of_week INTEGER DEFAULT 1,
    share_data_max_days INTEGER,
    share_editors BOOLEAN DEFAULT FALSE,
    share_languages BOOLEAN DEFAULT FALSE,
    share_projects BOOLEAN DEFAULT FALSE,
    share_oss BOOLEAN DEFAULT FALSE,
    share_machines BOOLEAN DEFAULT FALSE,
    share_labels BOOLEAN DEFAULT FALSE,
    share_activity_chart BOOLEAN DEFAULT FALSE,
    is_admin BOOLEAN DEFAULT FALSE,
    wakatime_api_key TEXT,
    wakatime_api_url TEXT,
    wakatime_access_token TEXT,
    wakatime_refresh_token TEXT,
    reset_token TEXT,
    unsubscribe_token TEXT,
    reports_weekly BOOLEAN DEFAULT FALSE,
    public_leaderboard BOOLEAN DEFAULT FALSE,
    subscribed_until BIGINT,
    subscription_renewal BIGINT,
    stripe_customer_id TEXT,
    invited_by TEXT,
    exclude_unknown_projects BOOLEAN DEFAULT FALSE,
    readme_stats_base_url TEXT DEFAULT '',
    auth_type TEXT DEFAULT 'local',
    sub TEXT,
    webauthn_id TEXT
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_oidc ON users(auth_type, sub);
CREATE INDEX IF NOT EXISTS idx_user_email ON users(email);

CREATE TABLE IF NOT EXISTS api_keys (
    api_key TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    read_only BOOLEAN DEFAULT FALSE,
    label TEXT
);
CREATE INDEX IF NOT EXISTS idx_api_key_user ON api_keys(user_id);

CREATE TABLE IF NOT EXISTS aliases (
    id BIGSERIAL PRIMARY KEY,
    type INTEGER NOT NULL,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE ON UPDATE CASCADE,
    key TEXT NOT NULL,
    value TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_alias_user ON aliases(user_id);
CREATE INDEX IF NOT EXISTS idx_alias_type_key ON aliases(type, key);

CREATE TABLE IF NOT EXISTS language_mappings (
    id BIGSERIAL PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE ON UPDATE CASCADE,
    extension VARCHAR(16),
    language VARCHAR(64)
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_language_mapping_composite ON language_mappings(user_id, extension);
CREATE INDEX IF NOT EXISTS idx_language_mapping_user ON language_mappings(user_id);

CREATE TABLE IF NOT EXISTS project_labels (
    id BIGSERIAL PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE ON UPDATE CASCADE,
    project_key TEXT,
    label VARCHAR(64)
);
CREATE INDEX IF NOT EXISTS idx_project_label_user ON project_labels(user_id);

CREATE TABLE IF NOT EXISTS key_string_values (
    key TEXT PRIMARY KEY,
    value TEXT
);

CREATE TABLE IF NOT EXISTS heartbeats (
    id BIGSERIAL PRIMARY KEY,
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
    time BIGINT NOT NULL,
    hash TEXT UNIQUE,
    origin TEXT,
    origin_id TEXT,
    created_at BIGINT NOT NULL,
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

CREATE TABLE IF NOT EXISTS durations (
    id BIGSERIAL PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    time BIGINT NOT NULL,
    duration BIGINT NOT NULL,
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
    group_hash VARCHAR(17),
    timeout BIGINT NOT NULL DEFAULT 600000000000
);
CREATE INDEX IF NOT EXISTS idx_time_duration_user ON durations(user_id, time);
CREATE INDEX IF NOT EXISTS idx_durations_time ON durations(time);
CREATE INDEX IF NOT EXISTS idx_durations_user_project ON durations(user_id, entity, time);

CREATE TABLE IF NOT EXISTS summaries (
    id BIGSERIAL PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    from_time BIGINT,
    to_time BIGINT,
    num_heartbeats INTEGER
);
CREATE INDEX IF NOT EXISTS idx_summaries_user_time ON summaries(user_id, from_time, to_time);

CREATE TABLE IF NOT EXISTS summary_items (
    id BIGSERIAL PRIMARY KEY,
    summary_id INTEGER NOT NULL REFERENCES summaries(id) ON DELETE CASCADE,
    type INTEGER NOT NULL,
    key TEXT,
    total BIGINT
);
CREATE INDEX IF NOT EXISTS idx_summary_items_summary ON summary_items(summary_id);

CREATE TABLE IF NOT EXISTS diagnostics (
    id BIGSERIAL PRIMARY KEY,
    uuid TEXT,
    time BIGINT,
    plugin_error TEXT
);
CREATE INDEX IF NOT EXISTS idx_diagnostics_uuid ON diagnostics(uuid);

CREATE TABLE IF NOT EXISTS leaderboard_items (
    id BIGSERIAL PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE ON UPDATE CASCADE,
    "interval" TEXT NOT NULL,
    "by" INTEGER,
    total BIGINT NOT NULL,
    key TEXT,
    created_at BIGINT NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS idx_leaderboard_user ON leaderboard_items(user_id);
CREATE INDEX IF NOT EXISTS idx_leaderboard_combined ON leaderboard_items("interval", "by");

CREATE TABLE IF NOT EXISTS webauthn_credentials (
    id BIGSERIAL PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE ON UPDATE CASCADE,
    name TEXT NOT NULL,
    credential_id TEXT NOT NULL UNIQUE,
    public_key TEXT NOT NULL,
    sign_count BIGINT NOT NULL DEFAULT 0,
    aaguid TEXT DEFAULT '',
    created_at BIGINT NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS idx_webauthn_user ON webauthn_credentials(user_id);
