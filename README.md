# wakapi-rs

A **Rust** port of [Wakapi](https://github.com/muety/wakapi) (fork rewritten from Go to Rust) built with **Axum + SQLx + Tokio**, paired with a **Vue 3** SPA frontend, WakaTime API compatibility, multi-database support, and automatic editor/language detection for AI coding agents.

> This repository is a **fork** and Rust port of upstream **Wakapi** (Go). The Rust port lives on the `master` branch, while the original upstream Go source is preserved on the `upstream` branch.

## Key Features

- **WakaTime-compatible API:** heartbeat ingestion (`single`/`bulk`), summaries, stats, status bar, all-time totals, projects, user agents, leaderboards, SVG badges, shields.io JSON, activity chart SVG, and Prometheus metrics.
- **Automatic editor & language detection:** recognizes standard editors and AI coding agents (`opencode`, `opencode-cli`, `antigravity-cli`, `claude-code`, `codex-cli`, `cursor`, etc.) with automatic language inference from 70+ standard file extensions and special filenames (user `language_mappings` and `custom_languages` always take precedence).
- **Persistence & performance:** persistent `durations`, `summaries`, and `summary_items` tables, incremental `durations` updates, deterministic SHA-256 hashing, per-connection SQLite PRAGMAs (WAL, `synchronous=NORMAL`, cache & mmap), and TTL caches for users, aliases, language mappings, badges, activity charts, and leaderboards.
- **Full authentication stack:** API keys (full/readonly), session cookies compatible with `gorilla/securecookie`, Argon2id with bcrypt fallback, captcha, trusted-proxy-aware rate limiting, trusted header auth, **OIDC SSO**, and **WebAuthn / Passkeys (ES256)**.
- **Multi-database support:** SQLite (default), PostgreSQL, and MySQL via SQLx `AnyPool`.
- **Integrations & automation:** WakaTime relay and import (official data dumps and legacy importer), built-in cron scheduler (daily aggregation, leaderboard generation, data retention cleanup, vacuum, weekly email reports), and async SMTP mail delivery (plain, STARTTLS, implicit TLS on port 465, password reset, import notifications, unsubscribe).
- **Vue 3 SPA frontend:** served directly from `frontend/dist` so the UI can be rebuilt without recompiling the Rust binary.
- **Flexible deployment:** dual-stack IPv4/IPv6 binding, Unix domain sockets, and built-in TLS via `rustls`.

## Running

### 1. Build the Backend (Rust)

```bash
cp config.example.yml config.yml
cargo build --release
./target/release/wakapi-rs --config config.yml
```

For local development:

```bash
cargo run -- --config config.yml
cargo run -- --version
```

By default, the server listens on `http://127.0.0.1:3000`.

### 2. Build the Frontend (Optional)

The frontend is served from `server.frontend_dir` (default: `frontend/dist`):

```bash
cd frontend
npm install
npm run build
```

## Configuration Example (`config.yml`)

```yaml
quick_start: false

server:
  listen_ipv4: 127.0.0.1   # set to "-" to disable
  listen_ipv6: '-'         # example: "::1"
  listen_socket: ''        # example: "/tmp/wakapi.sock"
  listen_socket_mode: 0666
  tls_cert_path: ''        # set PEM cert & key paths to enable HTTPS
  tls_key_path: ''
  port: 3000
  base_path: /
  public_url: http://localhost:3000
  frontend_dir: frontend/dist

db:
  dialect: sqlite3         # sqlite3 | postgres | mysql
  name: wakapi_db.db       # file path for sqlite3, or full DSN for postgres/mysql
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
  cookie_key: ''           # base64, recommended >= 32 bytes
  insecure_cookies: true   # set to false when running over HTTPS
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

Multi-database DSN examples:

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

## API Overview

### Core & WakaTime Compatibility
- `GET /api/health` — application and database status (JSON or plain text).
- `POST /api/heartbeat`, `/api/heartbeats`, `/api/users/{user}/heartbeats(.bulk)`, `/api/v1/users/{user}/heartbeats(.bulk)`, `/api/compat/wakatime/v1/users/{user}/heartbeats(.bulk)` — ingest heartbeats (single object or array).
- `GET /api/summary` — activity summary (`interval`, `from`, `to`, filters: `project`, `language`, `editor`, `operating_system`, `machine`, `label`, `recompute`).
- `GET /api/compat/wakatime/v1/users/{user}` — user profile.
- `GET /api/compat/wakatime/v1/users/{user}/summaries` — WakaTime-compatible summaries.
- `GET /api/compat/wakatime/v1/users/{user}/stats/{range}` — statistics for a range.
- `GET /api/compat/wakatime/v1/users/{user}/statusbar/{range}` — editor status bar data.
- `GET /api/compat/wakatime/v1/users/{user}/all_time_since_today` — all-time coding total.
- `GET /api/compat/wakatime/v1/users/{user}/projects[/{id}]` — project list and details.
- `GET /api/compat/wakatime/v1/users/{user}/heartbeats?date=YYYY-MM-DD` — daily heartbeats.
- `GET /api/compat/wakatime/v1/users/{user}/user_agents` — user agent list.
- `GET /api/compat/wakatime/v1/leaders` — public leaderboard.

### Badges, Charts & Monitoring
- `GET /api/badge/{user}/{*rest}` — SVG duration badge (1h cache).
- `GET /api/compat/shields/v1/{user}/{*rest}` — shields.io JSON endpoint.
- `GET /api/activity/chart/{user}.svg` — 12-month contribution heatmap SVG (6h cache).
- `GET /api/avatar/{*rest}` — identicon SVG avatar.
- `GET /api/metrics` — Prometheus metrics (requires `security.expose_metrics: true`).
- `POST /api/plugins/errors` — plugin diagnostics ingestion.

### Auth, Settings, OIDC & WebAuthn
- `POST /api/auth/login`, `/api/auth/signup`, `/api/auth/logout`, `GET /api/auth/me`, `GET /api/auth/captcha`
- `POST /api/auth/reset-password`, `POST /api/auth/set-password`, `GET /unsubscribe?token=...`
- `GET /api/settings`, `POST /api/settings/action` — read and update profile, password, API keys, aliases, labels, language mappings, sharing, leaderboard, heartbeat timeout, WakaTime relay/import, invite codes, summary regeneration, data clearing, username change, and account deletion.
- `GET /api/auth/oidc/providers`, `GET /oidc/{provider}/login`, `GET /oidc/{provider}/callback`
- `GET/DELETE /api/webauthn/credentials[/{name}]`, `POST /api/webauthn/register/{begin,finish}`, `POST /api/webauthn/login/{begin,finish}`
- Wakapi-compatible HTML form routes: `/login`, `/signup`, `/logout`, `/setup`, `/settings`, `/settings/oauth/wakatime/callback`, `/captcha/{id}.png`.

## AI Coding Agent Integration (OpenCode / Antigravity)

Send heartbeats with either a WakaTime-formatted `User-Agent` or a direct AI harness identifier (such as `opencode/1.2.3 (linux-x86_64)` or `antigravity-cli/0.5.0 (linux-x86_64)`). If `language` is omitted, it is automatically inferred from the file extension in `entity`:

```bash
curl -X POST http://127.0.0.1:3000/api/heartbeat \
  -H "Authorization: Basic $(printf 'YOUR_API_KEY' | base64 -w0)" \
  -H "Content-Type: application/json" \
  -H "User-Agent: opencode/1.2.3 (linux-x86_64)" \
  -d "{\"entity\":\"/path/to/main.rs\",\"type\":\"file\",\"project\":\"my-app\",\"category\":\"coding\",\"time\":$(date +%s)}"
```

## Testing

```bash
# Unit tests
cargo test

# End-to-end smoke test (temporary SQLite DB + curl)
./scripts/smoke.sh

# Parity test against upstream Go Wakapi (extracts the upstream branch; requires Go toolchain)
python3 scripts/parity.py
```

Override the Go source used for parity tests if needed:

```bash
WAKAPI_GO_BRANCH=upstream python3 scripts/parity.py
# or
WAKAPI_GO_DIR=/path/to/wakapi-go python3 scripts/parity.py
```

## Attribution & License

This project is a **fork and Rust port** of [Wakapi](https://github.com/muety/wakapi) by Ferdinand Mütsch and contributors.

Released under the **MIT** License — see [LICENSE](LICENSE).
