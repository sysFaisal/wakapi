# wakapi-rs (Fase 0)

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

## Endpoint Fase 0

- `GET /api/health` — JSON `{"app":1,"db":1}` bila `Content-Type` mengandung `application/json`, selain itu teks `app=1\ndb=1`.
- `POST /api/heartbeat`, `/api/heartbeats`, `/api/users/{user}/heartbeats(.bulk)`, `/api/v1/users/{user}/heartbeats(.bulk)`, `/api/compat/wakatime/v1/users/{user}/heartbeats(.bulk)` — body single object atau array; auth API key full access (`Authorization: Basic/Bearer <base64>` atau `?api_key=`); response 201 `{"responses":[[data,status],...]}`.
- `GET /api/summary` — auth API key (readonly boleh); query `interval`, `from`, `to`, `project`, `language`, `editor`, `operating_system`, `machine`; dihitung langsung dari tabel `heartbeats`.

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

## Yang di-skip di Fase 0

UI/template, WebAuthn, OIDC, cookie session, trusted header, Stripe, mail, captcha, swagger, sentry, cron, tabel `summaries`/`durations`, Postgres/MySQL, TLS/IPv6/unix socket, placeholder resolution (`<<LAST_*>>` dikosongkan), parsing user-agent, relay WakaTime.

## Catatan ponytail

- SQLite-only, tanpa AnyPool; koneksi pakai `SqlitePool`.
- Tabel memakai subset kolom sesuai scope Fase 0 (mis. `api_keys.readonly`, `heartbeats.lineno`); tidak ada kolom user lain seperti `location`/`start_of_week`, jadi summary memakai timezone lokal server dan awal minggu Senin.
- Summary menghitung durasi langsung dari heartbeats berurutan: kontribusi `min(gap, heartbeats_timeout_sec * 1000 ms)` dalam nanosecond, tanpa batas ganti hari seperti Go `getLive`.
- Hash heartbeat memakai `DefaultHasher` (deterministik dalam satu build) untuk dedupe `INSERT OR IGNORE`.
- `from`/`to` summary memakai rentang yang diminta, bukan first/last heartbeat seperti Go `Summarize`.
- Parsing durasi Go hanya mendukung unit sederhana `ns/us/ms/s/m/h`.
