-- Fase 3.1: diagnostics table (GORM-compatible with models/diagnostics.go).

CREATE TABLE IF NOT EXISTS diagnostics (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    platform varchar(256),
    architecture varchar(256),
    plugin varchar(256),
    cli_version varchar(256),
    logs text,
    stacktrace text
);
