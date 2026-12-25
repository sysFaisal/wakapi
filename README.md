# wakapi-rs

Port **Rust** dari [Wakapi](https://github.com/muety/wakapi) (fork yang ditulis ulang dari Go ke Rust) menggunakan stack **Axum + SQLx + Tokio**, dilengkapi antarmuka SPA **Vue 3**, kompatibilitas API WakaTime, dukungan multi-database, serta deteksi otomatis editor/bahasa untuk AI coding agent.

> Repositori ini adalah **fork** dan hasil porting dari upstream **Wakapi** (Go). Source asli upstream Go tetap dipertahankan di branch `master`, sedangkan versi Rust ini berada di branch `porting`.

## Fitur Utama

- **Kompatibel WakaTime API:** ingestion heartbeat (`single`/`bulk`), summary, stats, statusbar, all-time, projects, user agents, leaderboard, badges SVG, shields.io JSON, activity chart SVG, dan Prometheus metrics.
- **Deteksi editor & bahasa otomatis:** mendukung editor standar maupun AI coding agent (`opencode`, `opencode-cli`, `antigravity-cli`, `claude-code`, `codex-cli`, `cursor`, dll.) beserta inferensi bahasa otomatis dari 70+ ekstensi & nama file standar (tetap memprioritaskan `language_mappings` dan `custom_languages` pengguna).
- **Persistensi & performa tinggi:** tabel `durations`, `summaries`, dan `summary_items` persisten, pembaruan `durations` inkremental, hash SHA-256 deterministik, PRAGMA SQLite per-koneksi (WAL, `synchronous=NORMAL`, cache & mmap), serta TTL cache untuk user, alias, language mapping, badge, activity chart, dan leaderboard.
- **Autentikasi lengkap:** API key (full/readonly), session cookie kompatibel `gorilla/securecookie`, Argon2id + fallback bcrypt, captcha, rate limiting berbasis trusted reverse proxy, trusted header auth, **OIDC SSO**, dan **WebAuthn / Passkeys (ES256)**.
- **Multi-database:** SQLite (default), PostgreSQL, dan MySQL melalui SQLx `AnyPool`.
- **Integrasi & otomatisasi:** relay & import WakaTime (data dump resmi dan importer legacy), scheduler cron internal (agregasi harian, leaderboard, retensi data, vacuum, laporan email mingguan), dan pengiriman email SMTP async (plain, STARTTLS, implicit TLS 465, reset password, notifikasi import, unsubscribe).
- **Frontend SPA Vue 3:** diserve langsung dari folder `frontend/dist` sehingga antarmuka bisa di-rebuild tanpa mengompilasi ulang binary Rust.
- **Fleksibilitas deployment:** dukungan bind dual-stack IPv4/IPv6, Unix socket, dan TLS langsung via `rustls`.

## Menjalankan

### 1. Build Backend (Rust)

```bash
cp config.example.yml config.yml
cargo build --release
./target/release/wakapi-rs --config config.yml
```

Untuk pengembangan:

```bash
cargo run -- --config config.yml
cargo run -- --version
```

Default server berjalan di `http://127.0.0.1:3000`.

### 2. Build Frontend (Opsional)

Frontend disajikan dari `server.frontend_dir` (default `frontend/dist`):

```bash
cd frontend
npm install
npm run build
```

## Contoh Konfigurasi (`config.yml`)

```yaml
quick_start: false

server:
  listen_ipv4: 127.0.0.1   # isi "-" untuk menonaktifkan
  listen_ipv6: '-'         # contoh: "::1"
  listen_socket: ''        # contoh: "/tmp/wakapi.sock"
  listen_socket_mode: 0666
  tls_cert_path: ''        # isi cert & key PEM untuk mengaktifkan HTTPS
  tls_key_path: ''
  port: 3000
  base_path: /
  public_url: http://localhost:3000
  frontend_dir: frontend/dist

db:
  dialect: sqlite3         # sqlite3 | postgres | mysql
  name: wakapi_db.db       # path file untuk sqlite3, atau DSN penuh untuk postgres/mysql
  max_conn: 10

app:
  heartbeat_max_age: '168h'
  leaderboard_enabled: true
  leaderboard_scope: 7_days
  leaderboard_require_auth: false
  aggregation_time: '0 15 2 * * *'
  leaderboard_generation_time: '0 0 6 * * *,0 0 18 * * *'
  report_time_weekly: '0 0 18 * * 5'
  data_cleanup_time: '0 0 6 * * 0'
  optimize_database_time: '0 0 8 1 * *'
  data_retention_months: -1
  data_cleanup_dry_run: false
  max_inactive_months: -1
  import_enabled: true
  import_backoff_min: 5
  import_max_rate: 24
  import_batch_size: 50
  import_hosts_whitelist: []
  wakatime_client_id: ''
  wakatime_client_secret: ''

security:
  allow_signup: true
  signup_captcha: false
  invite_codes: true
  password_salt: ''
  cookie_key: ''           # base64, direkomendasikan >= 32 byte
  insecure_cookies: true   # set false saat berjalan di balik HTTPS
  cookie_max_age: 172800
  disable_local_auth: false
  disable_webauthn: true
  expose_metrics: false
  signup_max_rate: '5/1h'
  login_max_rate: '10/1m'
  password_reset_max_rate: '5/1h'
  trusted_header_auth: false
  trusted_header_auth_key: Remote-User
  trusted_header_auth_allow_signup: false
  trust_reverse_proxy_ips: ''
  oidc_allow_signup: true
  oidc_insecure: false
  oidc: []

mail:
  enabled: false
  sender: Wakapi <wakapi@example.org>
  smtp:
    host: ''
    port: 587
    username: ''
    password: ''
    tls: true
```

Contoh koneksi multi-database:

```yaml
# PostgreSQL
db:
  dialect: postgres
  name: postgres://wakapi:wakapi@127.0.0.1:5432/wakapi

# MySQL
db:
  dialect: mysql
  name: mysql://wakapi:wakapi@127.0.0.1:3306/wakapi
```

## Ringkasan Endpoint API

### Inti & WakaTime Compat
- `GET /api/health` — status aplikasi & database (JSON atau plain text).
- `POST /api/heartbeat`, `/api/heartbeats`, `/api/users/{user}/heartbeats(.bulk)`, `/api/v1/users/{user}/heartbeats(.bulk)`, `/api/compat/wakatime/v1/users/{user}/heartbeats(.bulk)` — kirim heartbeat (single object atau array).
- `GET /api/summary` — ringkasan aktivitas (`interval`, `from`, `to`, filter `project`, `language`, `editor`, `operating_system`, `machine`, `label`, `recompute`).
- `GET /api/compat/wakatime/v1/users/{user}` — info pengguna.
- `GET /api/compat/wakatime/v1/users/{user}/summaries` — summaries kompatibel WakaTime.
- `GET /api/compat/wakatime/v1/users/{user}/stats/{range}` — statistik per rentang.
- `GET /api/compat/wakatime/v1/users/{user}/statusbar/{range}` — data status bar editor.
- `GET /api/compat/wakatime/v1/users/{user}/all_time_since_today` — total waktu keseluruhan.
- `GET /api/compat/wakatime/v1/users/{user}/projects[/{id}]` — daftar & detail project.
- `GET /api/compat/wakatime/v1/users/{user}/heartbeats?date=YYYY-MM-DD` — daftar heartbeat harian.
- `GET /api/compat/wakatime/v1/users/{user}/user_agents` — daftar user agent.
- `GET /api/compat/wakatime/v1/leaders` — leaderboard publik.

### Visualisasi & Monitoring
- `GET /api/badge/{user}/{*rest}` — badge SVG durasi (cache 1 jam).
- `GET /api/compat/shields/v1/{user}/{*rest}` — JSON untuk shields.io.
- `GET /api/activity/chart/{user}.svg` — grafik kontribusi 12 bulan (cache 6 jam).
- `GET /api/avatar/{*rest}` — avatar identicon SVG.
- `GET /api/metrics` — metrik Prometheus (aktif jika `security.expose_metrics: true`).
- `POST /api/plugins/errors` — log diagnostik plugin.

### Auth, Settings, OIDC & WebAuthn
- `POST /api/auth/login`, `/api/auth/signup`, `/api/auth/logout`, `GET /api/auth/me`, `GET /api/auth/captcha`
- `POST /api/auth/reset-password`, `POST /api/auth/set-password`, `GET /unsubscribe?token=...`
- `GET /api/settings`, `POST /api/settings/action` — baca & ubah profil, password, API keys, aliases, labels, language mappings, sharing, leaderboard, timeout, WakaTime relay/import, invite code, regenerasi/hapus data, ganti username, hapus akun.
- `GET /api/auth/oidc/providers`, `GET /oidc/{provider}/login`, `GET /oidc/{provider}/callback`
- `GET/DELETE /api/webauthn/credentials[/{name}]`, `POST /api/webauthn/register/{begin,finish}`, `POST /api/webauthn/login/{begin,finish}`
- Route form HTML kompatibel Wakapi: `/login`, `/signup`, `/logout`, `/setup`, `/settings`, `/settings/oauth/wakatime/callback`, `/captcha/{id}.png`.

## Contoh Integrasi AI Coding Agent (OpenCode / Antigravity)

Kirim heartbeat dengan header `User-Agent` berformat WakaTime atau langsung nama tool (`opencode/1.2.3 (linux-x86_64)` atau `antigravity-cli/0.5.0 (linux-x86_64)`). Jika field `language` kosong, bahasa otomatis dideteksi dari ekstensi file di `entity`:

```bash
curl -X POST http://127.0.0.1:3000/api/heartbeat \
  -H "Authorization: Basic $(printf 'YOUR_API_KEY' | base64 -w0)" \
  -H "Content-Type: application/json" \
  -H "User-Agent: opencode/1.2.3 (linux-x86_64)" \
  -d "{\"entity\":\"/path/to/main.rs\",\"type\":\"file\",\"project\":\"my-app\",\"category\":\"coding\",\"time\":$(date +%s)}"
```

## Pengujian

```bash
# Unit tests
cargo test

# Smoke test end-to-end (SQLite sementara + curl)
./scripts/smoke.sh

# Parity test Rust vs Go upstream (mengekstrak branch master; butuh Go toolchain)
python3 scripts/parity.py
```

Override sumber Go untuk parity test jika diperlukan:

```bash
WAKAPI_GO_BRANCH=master python3 scripts/parity.py
# atau
WAKAPI_GO_DIR=/path/to/wakapi-go python3 scripts/parity.py
```

## Atribusi & Lisensi

Project ini merupakan **fork dan hasil porting** dari [Wakapi](https://github.com/muety/wakapi) karya Ferdinand Mütsch dan kontributornya.

Dirilis di bawah lisensi **MIT** — lihat file [LICENSE](LICENSE).
