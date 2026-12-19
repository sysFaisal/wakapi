-- Fase 1: lengkapi schema sesuai GORM Go (models/user.go + domain inti).
-- Jangan ubah 0001_init.sql (sudah dirilis).

ALTER TABLE users ADD COLUMN location TEXT;
ALTER TABLE users ADD COLUMN start_of_week INTEGER DEFAULT 1;
ALTER TABLE users ADD COLUMN share_data_max_days INTEGER;
ALTER TABLE users ADD COLUMN share_editors BOOLEAN DEFAULT 0;
ALTER TABLE users ADD COLUMN share_languages BOOLEAN DEFAULT 0;
ALTER TABLE users ADD COLUMN share_projects BOOLEAN DEFAULT 0;
ALTER TABLE users ADD COLUMN share_oss BOOLEAN DEFAULT 0;
ALTER TABLE users ADD COLUMN share_machines BOOLEAN DEFAULT 0;
ALTER TABLE users ADD COLUMN share_labels BOOLEAN DEFAULT 0;
ALTER TABLE users ADD COLUMN share_activity_chart BOOLEAN DEFAULT 0;
ALTER TABLE users ADD COLUMN is_admin BOOLEAN DEFAULT 0;
ALTER TABLE users ADD COLUMN wakatime_api_key TEXT;
ALTER TABLE users ADD COLUMN wakatime_api_url TEXT;
ALTER TABLE users ADD COLUMN wakatime_access_token TEXT;
ALTER TABLE users ADD COLUMN wakatime_refresh_token TEXT;
ALTER TABLE users ADD COLUMN reset_token TEXT;
ALTER TABLE users ADD COLUMN unsubscribe_token TEXT;
ALTER TABLE users ADD COLUMN reports_weekly BOOLEAN DEFAULT 0;
ALTER TABLE users ADD COLUMN public_leaderboard BOOLEAN DEFAULT 0;
ALTER TABLE users ADD COLUMN subscribed_until INTEGER;
ALTER TABLE users ADD COLUMN subscription_renewal INTEGER;
ALTER TABLE users ADD COLUMN stripe_customer_id TEXT;
ALTER TABLE users ADD COLUMN invited_by TEXT;
ALTER TABLE users ADD COLUMN exclude_unknown_projects BOOLEAN DEFAULT 0;
ALTER TABLE users ADD COLUMN readme_stats_base_url TEXT DEFAULT '';
ALTER TABLE users ADD COLUMN auth_type TEXT DEFAULT 'local';
ALTER TABLE users ADD COLUMN sub TEXT;
ALTER TABLE users ADD COLUMN webauthn_id TEXT;

CREATE UNIQUE INDEX IF NOT EXISTS idx_oidc ON users(auth_type, sub);

CREATE TABLE IF NOT EXISTS aliases (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    type INTEGER NOT NULL,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE ON UPDATE CASCADE,
    key TEXT NOT NULL,
    value TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_alias_user ON aliases(user_id);
CREATE INDEX IF NOT EXISTS idx_alias_type_key ON aliases(type, key);

CREATE TABLE IF NOT EXISTS language_mappings (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE ON UPDATE CASCADE,
    extension VARCHAR(16),
    language VARCHAR(64)
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_language_mapping_composite ON language_mappings(user_id, extension);
CREATE INDEX IF NOT EXISTS idx_language_mapping_user ON language_mappings(user_id);

CREATE TABLE IF NOT EXISTS project_labels (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE ON UPDATE CASCADE,
    project_key TEXT,
    label VARCHAR(64)
);
CREATE INDEX IF NOT EXISTS idx_project_label_user ON project_labels(user_id);

CREATE TABLE IF NOT EXISTS key_string_values (
    key TEXT PRIMARY KEY,
    value TEXT
);
