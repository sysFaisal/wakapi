# wakapi-rs (Fase 3)

Port awal Wakapi dari Go ke Rust dengan stack Axum + sqlx (SQLite) + Tokio.

## Menjalankan

```bash
cargo build
cp config.example.yml config.yml
./target/debug/wakapi-rs --config config.yml
# atau: cargo run -- --config config.yml
./target/debug/wakapi-rs --version
```

Default listen `127.0.0.1:3000`. Config minimal:

```yaml
server:
  listen_ipv4: 127.0.0.1
  port: 3000
  base_path: /
db:
  name: wakapi_db.db
  dialect: sqlite3
  max_conn: 10
app:
  heartbeat_max_age: '168h'
```

Dialect selain `sqlite3` ditolak saat load config.

## Endpoint

### Fase 0–2 (inti)

- `GET /api/health` — JSON `{"app":1,"db":1}` bila `Content-Type` mengandung `application/json`, selain itu teks `app=1\ndb=1`.
- `POST /api/heartbeat`, `/api/heartbeats`, `/api/users/{user}/heartbeats(.bulk)`, `/api/v1/users/{user}/heartbeats(.bulk)`, `/api/compat/wakatime/v1/users/{user}/heartbeats(.bulk)` — body single object atau array; auth API key full access (`Authorization: Basic/Bearer <base64>` atau `?api_key=`); response 201 `{"responses":[[data,status],...]}`.
- `GET /api/summary` — auth API key (readonly boleh); query `interval`, `from`, `to`, `project`, `language`, `editor`, `operating_system`, `machine`, `label`; memakai tabel `summaries`/`summary_items` persisten (Fase 2) dan recompute bila `recompute=true`.

### Fase 3.1 (fondasi API kecil)

- `GET /api/` — teks root sesuai User-Agent (deteksi sederhana ponytail).
- `POST /api/plugins/errors` — simpan diagnostics plugin (tabel `diagnostics`).
- `GET /api/avatar/{*rest}` — avatar SVG identicon deterministik dari hash username (TODO library codeberg/avatars).

### Fase 3.2 (badges + shields)

- `GET /api/badge/{user}/{*rest}` — badge SVG durasi (`utils/badge.rs`, renderer minimal sendiri; TODO pixel-perfect vs narqo/go-badge). Tanpa cache 1 jam (ponytail TODO).
- `GET /api/compat/shields/v1/{user}/{*rest}` — JSON shields.io.

### Fase 3.3 (WakaTime compat: users/summaries/stats/statusbar/all-time)

Pola path di bawah tersedia juga tanpa prefix `/compat/wakatime/v1` bila dicatat; auth memakai `CheckEffectiveUser` (tanpa principal 401 `401 unauthorized`, `current` = user terotorisasi, user lain hanya admin, user tak dikenal juga 401).

- `GET /api/compat/wakatime/v1/users/{user}` dan `/api/v1/users/{user}`.
- `GET /api/compat/wakatime/v1/users/{user}/summaries?range=...` atau `?start=&end=`.
- `GET /api/compat/wakatime/v1/users/{user}/stats/{range}` (+ `/api/v1/users/{user}/stats/{range}` dan tanpa `{range}`).
- `GET /api/compat/wakatime/v1/users/{user}/statusbar/{range}` (+ `/api/users/{user}/statusbar/{range}`, `/api/v1/users/{user}/statusbar/{range}`).
- `GET /api/compat/wakatime/v1/users/{user}/all_time_since_today`.

### Fase 3.4 (WakaTime compat: projects/heartbeats GET/user_agents/leaders)

- `GET /api/compat/wakatime/v1/users/{user}/projects[?q=]` dan `/projects/{id}` — statistik per project (alias merge, sort `Last` desc).
- `GET /api/compat/wakatime/v1/users/{user}/heartbeats?date=YYYY-MM-DD` — heartbeats satu hari (augment label dari language mapping).
- `GET /api/compat/wakatime/v1/users/{user}/user_agents` — meniru bug Go di SQLite: 500 `something went wrong` bila ada baris UA, 200 data kosong bila tidak ada (ponytail TODO di kode; hapus bila upstream memperbaiki scan `min(time)`/`max(time)` int64 ke `*time.Time`).
- `GET /api/compat/wakatime/v1/leaders[?language=&page=&page_size=]` — leaderboard dari tabel `leaderboard_items` apa adanya (seed di parity); generator leaderboard belum ada (TODO Fase 6). Config: `app.leaderboard_enabled` (default `true`; `false` membuat handler Go panic 500 kosong karena service nil tapi route tetap terdaftar), `app.leaderboard_scope` (default `7_days`), `app.leaderboard_require_auth`.

### Fase 3.5 (activity chart + metrics)

- `GET /api/activity/chart/{user}.svg[?dark=&noattr=]` — chart kontribusi gaya GitHub 12 bulan (grid 7 baris, fade `#DCE3E1`/`#242B3A` → `#047857`), `Content-Type: image/svg+xml`, `Cache-Control: max-age=21600`. Tanpa akhiran `.svg` → 404 `404 not found`; user tak dikenal → 404 kosong; bukan pemilik dan `share_activity_chart=false` → 403 kosong. `dark`/`noattr` selain `"false"` mengaktifkan mode gelap/tanpa atribusi. Tanpa cache TTL 6 jam di service (ponytail TODO).
- `GET /api/metrics` (+ `/api/metrics/`) — hanya bila `security.expose_metrics=true` (default `false` di Go); tanpa itu path tidak terdaftar → 404 Go (`404 page not found\n`). Tanpa principal → 401 `401 unauthorized`. Metric user (cumulative/seconds/heartbeats, per-dimensi `*_seconds_total{name=}`, `rank`, `db_total_bytes`); metric admin bila `is_admin` (`admin_*`, per-user heartbeats/time untuk user aktif). Runtime Go (goroutine/mem/GC) dinilai 0 dan 7 queue job statis 0 (ponytail TODO).

Konfigurasi Fase 3.5: `security.expose_metrics` (default `false`), `app.inactive_days` (default `7`, dipakai `GetActive` metrics admin).

Known-gap Fase 3.5: cabang 403 activity (`share_activity_chart=false`) tidak terjangkau di parity Go vs Rust karena migrasi Go `20241220-share_activity_chart_flag` menyetel flag semua user seed menjadi 1 saat startup (Rust tanpa migrasi itu). Parity seed menyetel flag `user1=1` eksplisit agar happy-path (200) terbandingkan.

Seed user/api_key (contoh):

```bash
python3 - <<'PY'
import sqlite3, time
db = sqlite3.connect("wakapi_db.db")
now = int(time.time() * 1000)
db.execute("INSERT INTO users (id, api_key, email, created_at, last_logged_in_at, has_data, heartbeats_timeout_sec) VALUES (?,?,?,?,?,0,600)", ("user1", "apikey1", "u@example.com", now, now))
db.commit()
PY
```

Smoke test otomatis (build, server port 3001, DB temp, seed, curl):

```bash
./scripts/smoke.sh
```

## Yang di-skip (Fase 0–3)

UI SSR/template, session/signup/login, WebAuthn, OIDC, cookie session, trusted header, Stripe, mail, captcha (`routes/api/captcha.go`), swagger, sentry, cron penuh, Postgres/MySQL, generator leaderboard (Fase 6), import WakaTime, relay WakaTime. Generator machines di-skip karena di `main.go` Go tidak terdaftar di `RegisterRoutes`.

## Catatan ponytail

- SQLite-only, tanpa AnyPool; koneksi pakai `SqlitePool`.
- Hash heartbeat/duration memakai `DefaultHasher` (deterministik dalam satu build) untuk dedupe `INSERT OR IGNORE` / `group_hash`; bukan xxhash+hashstructure seperti Go.
- Root UA deteksi sederhana; avatar SVG identicon deterministik (TODO library codeberg/avatars); badge renderer SVG minimal sendiri (TODO pixel-perfect).
- Cache badge 1 jam dan cache activity 6 jam di-skip; leaderboard/metrics baca DB langsung tanpa cache.
- Runtime metrics Go bernilai 0 dan queue metrics statis 0; generator leaderboard belum ada (TODO Fase 6).
- Parsing durasi Go hanya mendukung unit sederhana `ns/us/ms/s/m/h`.
