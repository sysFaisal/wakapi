# wakapi-rs (Fase 0–12)

Port Wakapi dari Go ke Rust dengan stack Axum + sqlx (SQLite / Postgres / MySQL) + Tokio.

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

### Fase 4.1 (session cookie auth)

- Cookie `wakapi_auth` memakai format `gorilla/securecookie` Go: HMAC-SHA256 lalu AES-256-CTR, key diturunkan dengan HKDF-SHA256 dari `security.cookie_key`. Cookie yang diterbitkan Go diterima Rust dan sebaliknya (`scripts/parity.py` membangun cookie dengan `src/bin/cookiegen.rs`).
- Middleware `WebUser` (cookie saja) untuk route web; `AuthUser` (cookie, API key Basic/Bearer/`?api_key=`) untuk route API. Binding cookie memakai `sha256(password_hash)` dan dibandingkan constant-time; cookie kedaluwarsa/berubah password/`disabled` ditolak.
- `security.cookie_max_age` (default `172800` detik, fallback 2 jam bila <= 0). Cookie diperbarui hanya saat sisa umur melewati ambang refresh Go.

### Fase 4.2 (setup / signup / login / logout)

- `GET /setup`, `POST /setup`, `GET|POST /login`, `GET|POST /signup`, `POST /logout` (`/logout/` juga).
- Hash password Argon2id format PHC `$argon2id$v=19$m=65536,t=1,p=N$...`: salt 16 byte, key 32 byte, pepper = `strings.TrimSpace(plain) + security.password_salt` (kompatibel `utils.HashArgon2Id` Go). Verifikasi juga menerima hash bcrypt lama.
- Rate limit in-memory fixed window per IP: signup (`security.signup_max_rate`, default `5/1h`), login (`security.login_max_rate`, default `10/1m`). Melebihi batas → `429` body `Too Many Requests\n`. IP diambil dari `X-Real-IP`, lalu `X-Forwarded-For`, fallback `local` (ponytail: tanpa Redis/distributed counter seperti Go).
- Error form (`decode` gorilla/schema) → `400 missing parameters`; field tak dikenal juga ditolak. `security.disable_local_auth` mematikan login lokal.
- Redirect sukses/gagal memakai target yang sama persis dengan Go (termasuk target 404, mis. `/settings`), dan target kosong dinormalisasi ke `/`.
- Known-gap: `POST /setup` adalah ekstensi Rust (guard user pertama) karena Go hanya punya `GET /setup`; signup user pertama via `POST /signup` (`numUsers == 0` → `is_admin`). Tidak dipakai parity.

### Fase 4.3 (captcha)

- `GET /captcha/{id}.png` — PNG captcha 6 digit (`utils/captcha.rs`, renderer sendiri: truecolor, font 5x7, noise titik + garis sinus; bukan byte-identik dengan Go).
- Memory store dengan expiry, id 20 karakter alfanumerik, `VerifyString` menghapus id setelah dipakai, cleanup setelah >100 insert dan umur >10 menit (meniru Go).
- `signup_captcha=true` mewajibkan `captcha_id` + `captcha` valid pada signup; salah/kosong → `400`.
- `/captcha/{id}.png` tak dikenal → `200` body kosong dengan header cache (Go mengabaikan error `WriteImage`); hanya akhiran `.png` yang di-route.

### Fase 4.4 (settings backend)

- `GET /settings` (body minimal; template UI menyusul di Fase 5).
- `POST /settings` dengan `action`: `update_user`, `change_password`, `reset_apikey`, `add_api_key`, `delete_api_key`, `add_alias`, `delete_alias`, `add_label`, `delete_label`, `add_mapping`, `delete_mapping`. Action tak dikenal → `400 unknown action requests`.
- Autentikasi cookie saja (`WebUser`); tanpa auth → `302` ke `/` dengan flash `unauthorized` (bukan 401). Response settings tidak membawa `Set-Cookie` karena Go memanggil `WriteHeader` sebelum render template.
- Status penting: `update_user` invalid → `400`, ganti timezone → `202` (pesan regenerasi); `change_password` non-local → `400`, password lama salah → `401`; `delete_api_key` key utama → `400`, tidak ada → `404`; `add_label`/`delete_label` invalid → `400`/`404`; `add_mapping` duplikat → `409`, `delete_mapping` id bukan angka → `500`, mapping user lain → `403`.
- Known-gap: perubahan timezone tidak benar-benar meregenerasi summary (202 sama, recompute lazy); `add_mapping` dengan extension kosong → `500` body kosong (Go `panic` karena `extension[0]`, chi Recoverer merespons 500 kosong); action di luar daftar (sharing, leaderboard, invite, clear data, delete account, WakaTime) belum di-port.

### Fase 6 (cron scheduler, generator leaderboard, housekeeping)

- Scheduler cron internal (`utils/cron.rs`, parser 6 field detik: `*`, range, step, list) menjalankan job pada ekspresi dari config: `app.aggregation_time` (default `0 15 2 * * *`, kompatibel format lama `HH:MM`), `app.leaderboard_generation_time` (default `0 0 6 * * *,0 0 18 * * *`, comma-separated), `app.data_cleanup_time` (default `0 0 6 * * 0`), `app.optimize_database_time` (default `0 0 8 1 * *`).
- Semua job cron berjalan pada satu antrian serial (meniru worker tunggal artifex Go) supaya tidak berebut write lock SQLite.
- Generator leaderboard (`services/leaderboard.rs::generate`): untuk semua user `public_leaderboard=1`, hapus item interval lama lalu regenerasi item umum (total − waktu bahasa unknown) dan item agregat per bahasa (meng exclude key unknown) pada scope `app.leaderboard_scope`. ponytail: total dihitung live dari durations, bukan dari tabel summaries persisten seperti Go (`Retrieve`); `leaderboard_items.total` tetap nanodetik seperti kontrak GORM `time.Duration`.
- Housekeeping (`services/housekeeping.rs`): `data_retention_months > 0` menghapus heartbeats/durations/summaries user sebelum cutoff (dukungan `data_cleanup_dry_run`); `max_inactive_months > 0` menghapus user tanpa data yang tidak login sejak cutoff; `VACUUM` berkala pada `optimize_database_time`.
- Koneksi SQLite kini WAL + `busy_timeout` 15 detik.
- Pasca-startup non-quick_start: satu agregasi awal setelah 60 detik + jadwal cron harian.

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

## Parity

`scripts/parity.py` menjalankan server Go dan Rust dengan DB copy identik lalu membandingkan 166 kasus: status, header penting, body JSON/teks, cookie auth (keberadaan/nilai), redirect, plus tabel `durations`/`summaries`/`summary_items` dan mutasi settings (`users`, `aliases`, `project_labels`, `language_mappings`, `api_keys`). Normalisasi hanya untuk drift `from`/`to`, teks decode error JSON, dan nilai acak (cookie/salt/UUID/password hash — dibandingkan keberadaannya saja).

```bash
python3 scripts/parity.py   # butuh Go toolchain untuk membangun server pembanding
./scripts/smoke.sh
```

## Yang di-skip (Fase 0–4)

UI SSR/template (Fase 5, digantikan SPA Vue), WebAuthn, OIDC, Stripe, mail (verifikasi email, reset password via email, notifikasi import), swagger, sentry. Generator machines di-skip karena di `main.go` Go tidak terdaftar di `RegisterRoutes`.

## Dukungan multi-database (Fase 7)

Backend mendukung tiga dialect lewat sqlx `AnyPool` (`src/db.rs`):

- `sqlite3` (default): file path di `db.name`, migrasi `0001..0005` lewat tabel `_wakapi_migrations`; kolom bool `INTEGER`.
- `postgres`: `db.name` DSN penuh (`postgres://user:pass@host:port/dbname`), DDL idempoten `migrations/any/postgres_schema.sql` dijalankan tiap startup, bool native `BOOLEAN`.
- `mysql`: `db.name` DSN penuh (`mysql://user:pass@host:port/dbname`), DDL idempoten `migrations/any/mysql_schema.sql`, bool disimpan `SMALLINT` (Any driver tidak memetakan `TINYINT`/BOOLEAN MySQL).

Contoh config:

```yaml
db:
  dialect: mysql            # sqlite3 | postgres | mysql
  name: mysql://wakapi:wakapi@127.0.0.1:33306/wakapi
```

Perbedaan dialek ditangani `crate::db::q()`: rewrite placeholder `?`→`$n` (Postgres), `INSERT OR IGNORE`→`ON CONFLICT DO NOTHING`/`INSERT IGNORE`, upsert `key_value`, backtick identifier MySQL, dan identifier reserved (`key`, `interval`, `by`, `lines`, `rank`) di-quote `"..."` di source SQL. Decode bool lintas dialect lewat `row_bool`/`row_opt_bool`.

```bash
# uji cepat via podman
podman run -d --name wakapg -e POSTGRES_PASSWORD=wakapi -e POSTGRES_USER=wakapi -e POSTGRES_DB=wakapi -p 55432:5432 docker.io/library/postgres:16-alpine
podman run -d --name wakamy -e MYSQL_ROOT_PASSWORD=wakapi -e MYSQL_DATABASE=wakapi -e MYSQL_USER=wakapi -e MYSQL_PASSWORD=wakapi -p 33306:3306 docker.io/library/mysql:8.4
```

## Fase 8: trusted header, relay, import WakaTime

- `security.trusted_header_auth` + `trusted_header_auth_key` (default `Remote-User`) + `trusted_header_auth_allow_signup` + `trust_reverse_proxy_ips` (CIDR/IP, wajib agar aktif). Header hanya dipercaya bila IP peer masuk daftar; user baru dibuat otomatis bila signup diizinkan. Berlaku untuk cookie/API-key/web auth; `/api/auth/me` juga mendukungnya.
- Relay WakaTime (`src/services/relay.rs`): heartbeat POST diteruskan ke `wakatime_api_url` user (default `https://api.wakatime.com/api/v1`) dengan filter cache 10 menit, batas 5 percobaan backoff 1/10/100/1000 detik, `X-Origin-Instance` mencegah ping-pong, URL wajib HTTPS dan bukan host privat/loopback/raw IP.
- Import WakaTime (`src/services/imports.rs`): data-dump resmi (poll 10 detik, unduh, user agents + machine names) atau importer legacy per hari (5 worker, throttle 550 ms); aksi `import_wakatime` di `/settings` dengan backoff `import_backoff_min` dan `import_max_rate`, batch `import_batch_size`, whitelist `import_hosts_whitelist`, notifikasi email (bila `mail.enabled=true`), lalu regenerasi summary/duration.

## Fase 9: settings lengkap, JSON settings API, frontend live

- Seluruh action `POST /settings` Go kini tersedia (`change_userid`, `update_sharing`, `update_leaderboard`, `update_unknown_projects`, `update_heartbeats_timeout`, `update_readme_stats_base_url`, `toggle_wakatime`, `connect_wakatime`, `disconnect_wakatime`, `check_wakatime`, `regenerate_summaries`, `clear_data`, `delete_account`, `generate_invite`, `webauthn_delete`), plus `GET /settings/oauth/wakatime/callback`.
- Perubahan timezone (`update_user`) kini menjalankan `regenerate_user` secara asynchronous dengan per-user lock.
- JSON API baru untuk SPA: `GET /api/settings` dan `POST /api/settings/action` (`src/routes/api/settings_api.rs`).
- `SettingsView.vue` terhubung live (menghapus stub demo, memperbaiki bug `password_old.value` di template, toggle show/hide API key, URL badge riil). `ApiDocsView.vue` & `ResetPasswordView.vue` diperbarui.

## Fase 10: mail SMTP, reset password, laporan mingguan

- `src/services/mail.rs`: pengiriman SMTP async menggunakan `tokio::net::TcpStream` + `tokio-rustls` + `webpki-roots` (plain, STARTTLS, implicit TLS port 465, `AUTH PLAIN`, dot-stuffing, RFC 5322). No-op saat `mail.enabled=false`.
- `POST /api/auth/reset-password` (rate-limited, anti-enumeration) & `POST /api/auth/set-password`, serta `GET /unsubscribe?token=...`.
- `src/services/report.rs`: laporan mingguan via cron `app.report_time_weekly`.

## Fase 11: OIDC & WebAuthn (passkeys)

- OIDC (`src/routes/api/oidc.rs`): `GET /api/auth/oidc/providers`, `GET /oidc/{provider}/login`, `GET /oidc/{provider}/callback` (discovery cache, validasi state/nonce/exp/aud, auto-signup sesuai `security.oidc_allow_signup`).
- WebAuthn ES256 (`src/routes/api/webauthn.rs`, tabel `webauthn_credentials` migrasi `0006`): `GET/DELETE /api/webauthn/credentials`, `POST /api/webauthn/register/{begin,finish}`, `POST /api/webauthn/login/{begin,finish}` dengan verifikasi `ring::signature::ECDSA_P256_SHA256_ASN1` dan counter check.

## Fase 12: production hardening

- Rate-limiter `client_ip()` di `auth_api.rs` hanya mempercayai `X-Real-IP`/`X-Forwarded-For` bila peer TCP masuk `security.trust_reverse_proxy_ips`.
- Hash dedupe `heartbeats` (`SHA-256` 64 hex) dan `durations.group_hash` (`SHA-256` 16 hex) kini deterministik lintas versi Rust & arsitektur.
- Cache TTL in-memory (`src/utils/cache.rs`): badge SVG 1 jam, activity chart SVG 6 jam.
- Server mendukung bind IPv6 (`server.listen_ipv6`), Unix socket (`server.listen_socket` + `listen_socket_mode`), dan TLS (`server.tls_cert_path` + `server.tls_key_path`).

## Catatan ponytail

- SQLite tetap jalur utama; Postgres/MySQL untuk uji coba. DDL non-sqlite tidak menjalankan migrasi inkremental — seluruh skema idempoten dibuat ulang tiap startup.
- Hash heartbeat/duration memakai `DefaultHasher` (deterministik dalam satu build) untuk dedupe `INSERT OR IGNORE` / `group_hash`; bukan xxhash+hashstructure seperti Go.
- Root UA deteksi sederhana; avatar SVG identicon deterministik (TODO library codeberg/avatars); badge renderer SVG minimal sendiri (TODO pixel-perfect).
- Cache badge 1 jam dan cache activity 6 jam di-skip; leaderboard/metrics baca DB langsung tanpa cache.
- Runtime metrics Go bernilai 0 dan queue metrics statis 0; leaderboard dibaca dari DB tanpa cache (Go ttlcache 6 jam).
- Parsing durasi Go hanya mendukung unit sederhana `ns/us/ms/s/m/h`.
- Rate limit auth in-memory per proses (fixed window) — tidak lintas instance seperti Redis Go; IP dari header proxy tanpa validasi trusted proxy.
- Relay hash cache in-memory per proses dan memakai serialisasi JSON mentah (bukan hash heartbeat Go); import tidak mengirim e-mail notifikasi (mail belum diport).
- Captcha disimpan di memori per proses dan PNG bukan byte-identik Go (kontrak HTTP + jawaban yang sama).
- Session cookie (`wakapi_session`) memakai JSON, bukan gob Go: flash tidak dipertukarkan antar implementasi (parity hanya membandingkan keberadaan/atribut cookie).
- Settings: regenerasi summary saat timezone berubah bersifat lazy; action ekstensi/non-scope belum ada (lihat known-gap Fase 4.4).
