-- Fase 3.4: leaderboard_items sesuai models.LeaderboardItem (GORM Go).
-- Kolom "interval" dan "by" ter-quote di Go karena nama reserved SQL.

CREATE TABLE IF NOT EXISTS leaderboard_items (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE ON UPDATE CASCADE,
    "interval" TEXT NOT NULL,
    "by" INTEGER,
    total INTEGER NOT NULL,
    key TEXT,
    created_at INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS idx_leaderboard_user ON leaderboard_items(user_id);
CREATE INDEX IF NOT EXISTS idx_leaderboard_combined ON leaderboard_items("interval", "by");
