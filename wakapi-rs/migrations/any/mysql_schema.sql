-- Full wakapi-rs schema for MySQL (idempotent; run at every startup).
-- Mirrors migrations/0001..0006 (sqlite) with dialect-appropriate types.

CREATE TABLE IF NOT EXISTS users (
    id VARCHAR(191) PRIMARY KEY,
    api_key VARCHAR(191) UNIQUE,
    email TEXT,
    password TEXT,
    created_at BIGINT,
    last_logged_in_at BIGINT,
    has_data SMALLINT DEFAULT FALSE,
    heartbeats_timeout_sec INTEGER DEFAULT 600,
    location TEXT,
    start_of_week INTEGER DEFAULT 1,
    share_data_max_days INTEGER,
    share_editors SMALLINT DEFAULT FALSE,
    share_languages SMALLINT DEFAULT FALSE,
    share_projects SMALLINT DEFAULT FALSE,
    share_oss SMALLINT DEFAULT FALSE,
    share_machines SMALLINT DEFAULT FALSE,
    share_labels SMALLINT DEFAULT FALSE,
    share_activity_chart SMALLINT DEFAULT FALSE,
    is_admin SMALLINT DEFAULT FALSE,
    wakatime_api_key TEXT,
    wakatime_api_url TEXT,
    wakatime_access_token TEXT,
    wakatime_refresh_token TEXT,
    reset_token TEXT,
    unsubscribe_token TEXT,
    reports_weekly SMALLINT DEFAULT FALSE,
    public_leaderboard SMALLINT DEFAULT FALSE,
    subscribed_until BIGINT,
    subscription_renewal BIGINT,
    stripe_customer_id TEXT,
    invited_by TEXT,
    exclude_unknown_projects SMALLINT DEFAULT FALSE,
    readme_stats_base_url TEXT,
    auth_type VARCHAR(32) DEFAULT 'local',
    sub TEXT,
    webauthn_id TEXT,
    INDEX idx_user_email (email(191)),
    INDEX idx_oidc (auth_type, sub(191))
);

CREATE TABLE IF NOT EXISTS api_keys (
    api_key VARCHAR(191) PRIMARY KEY,
    user_id VARCHAR(191) NOT NULL,
    read_only SMALLINT DEFAULT FALSE,
    label TEXT,
    INDEX idx_api_key_user (user_id(191)),
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS aliases (
    id BIGINT AUTO_INCREMENT PRIMARY KEY,
    type INTEGER NOT NULL,
    user_id VARCHAR(191) NOT NULL,
    `key` VARCHAR(191) NOT NULL,
    value TEXT NOT NULL,
    INDEX idx_alias_user (user_id(191)),
    INDEX idx_alias_type_key (type, `key`(191)),
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE ON UPDATE CASCADE
);

CREATE TABLE IF NOT EXISTS language_mappings (
    id BIGINT AUTO_INCREMENT PRIMARY KEY,
    user_id VARCHAR(191) NOT NULL,
    extension VARCHAR(16),
    language VARCHAR(64),
    UNIQUE KEY idx_language_mapping_composite (user_id(191), extension),
    INDEX idx_language_mapping_user (user_id(191)),
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE ON UPDATE CASCADE
);

CREATE TABLE IF NOT EXISTS project_labels (
    id BIGINT AUTO_INCREMENT PRIMARY KEY,
    user_id VARCHAR(191) NOT NULL,
    project_key TEXT,
    label VARCHAR(64),
    INDEX idx_project_label_user (user_id(191)),
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE ON UPDATE CASCADE
);

CREATE TABLE IF NOT EXISTS key_string_values (
    `key` VARCHAR(191) PRIMARY KEY,
    value TEXT
);

CREATE TABLE IF NOT EXISTS heartbeats (
    id BIGINT AUTO_INCREMENT PRIMARY KEY,
    user_id VARCHAR(191) NOT NULL,
    entity TEXT NOT NULL,
    type TEXT,
    category TEXT,
    project TEXT,
    branch TEXT,
    language TEXT,
    is_write SMALLINT,
    editor TEXT,
    ai_model TEXT,
    operating_system TEXT,
    machine TEXT,
    user_agent TEXT,
    time BIGINT NOT NULL,
    hash CHAR(64) UNIQUE,
    origin TEXT,
    origin_id TEXT,
    created_at BIGINT NOT NULL,
    `lines` INTEGER,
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
    human_line_changes INTEGER,
    INDEX idx_time_user_project_lang (user_id(191), time, project(64), language(64)),
    INDEX idx_user_project_time (user_id(191), project(64), time),
    INDEX idx_time (time),
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS durations (
    id BIGINT AUTO_INCREMENT PRIMARY KEY,
    user_id VARCHAR(191) NOT NULL,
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
    timeout BIGINT NOT NULL DEFAULT 600000000000,
    INDEX idx_time_duration_user (user_id(191), time),
    INDEX idx_durations_time (time),
    INDEX idx_durations_user_project (user_id(191), entity(64), time),
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE ON UPDATE CASCADE
);

CREATE TABLE IF NOT EXISTS summaries (
    id BIGINT AUTO_INCREMENT PRIMARY KEY,
    user_id VARCHAR(191) NOT NULL,
    from_time BIGINT,
    to_time BIGINT,
    num_heartbeats INTEGER,
    INDEX idx_summaries_user_time (user_id(191), from_time, to_time),
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS summary_items (
    id BIGINT AUTO_INCREMENT PRIMARY KEY,
    summary_id BIGINT NOT NULL,
    type INTEGER NOT NULL,
    `key` TEXT,
    total BIGINT,
    INDEX idx_summary_items_summary (summary_id),
    FOREIGN KEY (summary_id) REFERENCES summaries(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS diagnostics (
    id BIGINT AUTO_INCREMENT PRIMARY KEY,
    uuid VARCHAR(64),
    time BIGINT,
    plugin_error TEXT,
    INDEX idx_diagnostics_uuid (uuid)
);

CREATE TABLE IF NOT EXISTS leaderboard_items (
    id BIGINT AUTO_INCREMENT PRIMARY KEY,
    user_id VARCHAR(191) NOT NULL,
    `interval` VARCHAR(32) NOT NULL,
    `by` INTEGER,
    total BIGINT NOT NULL,
    `key` TEXT,
    created_at BIGINT NOT NULL DEFAULT 0,
    INDEX idx_leaderboard_user (user_id(191)),
    INDEX idx_leaderboard_combined (`interval`(32), `by`),
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE ON UPDATE CASCADE
);

CREATE TABLE IF NOT EXISTS webauthn_credentials (
    id BIGINT AUTO_INCREMENT PRIMARY KEY,
    user_id VARCHAR(191) NOT NULL,
    name VARCHAR(191) NOT NULL,
    credential_id VARCHAR(255) NOT NULL UNIQUE,
    public_key TEXT NOT NULL,
    sign_count BIGINT NOT NULL DEFAULT 0,
    aaguid VARCHAR(64) DEFAULT '',
    created_at BIGINT NOT NULL DEFAULT 0,
    INDEX idx_webauthn_user (user_id(191)),
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE ON UPDATE CASCADE
);
