#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PORT="${PORT:-3001}"
TMP="$(mktemp -d)"
DB="$TMP/wakapi.db"
CFG="$TMP/config.yml"
LOG="$TMP/server.log"
BIN="$ROOT/target/debug/wakapi-rs"

if [[ ! -x "$BIN" ]]; then
  (cd "$ROOT" && cargo build)
fi

cat > "$CFG" <<EOF
server:
  listen_ipv4: 127.0.0.1
  port: $PORT
  base_path: /
db:
  name: $DB
  dialect: sqlite3
  max_conn: 5
app:
  heartbeat_max_age: '168h'
EOF

"$BIN" --config "$CFG" > "$LOG" 2>&1 &
PID=$!
trap 'kill $PID 2>/dev/null || true; wait $PID 2>/dev/null || true; rm -rf "$TMP"' EXIT

for _ in $(seq 1 50); do
  if curl -fsS "http://127.0.0.1:$PORT/api/health" >/dev/null 2>&1; then break; fi
  sleep 0.1
done

# Seed user + api_key directly via python3 sqlite3.
python3 - "$DB" <<'PY'
import sqlite3, sys, time
db = sqlite3.connect(sys.argv[1])
now_ms = int(time.time() * 1000)
db.execute(
    "INSERT INTO users (id, api_key, email, password, created_at, last_logged_in_at, has_data, heartbeats_timeout_sec) "
    "VALUES (?, ?, ?, ?, ?, ?, 0, 600)",
    ("user1", "apikey1", "user1@example.com", "", now_ms, now_ms),
)
db.execute(
    "INSERT INTO api_keys (api_key, user_id, read_only, label) VALUES (?, ?, 0, ?)",
    ("apikey2", "user1", "secondary"),
)
db.commit()
db.close()
PY

BASE="http://127.0.0.1:$PORT"
KEY_B64="$(printf 'apikey1' | base64 -w0)"
NOW="$(python3 -c 'import time; print(time.time())')"
BEFORE="$(python3 -c 'import time; print(time.time() - 60)')"

req() {
  local name="$1"; shift
  local out code
  out="$(curl -sS -w $'\n%{http_code}' "$@")"
  code="${out##*$'\n'}"
  body="${out%$'\n'*}"
  echo "[$name] status=$code body=$body"
}

req "health-json" -H 'Content-Type: application/json' "$BASE/api/health"
req "health-plain" "$BASE/api/health"
req "heartbeat-no-auth" -X POST -H 'Content-Type: application/json' \
  -d "{\"entity\":\"/tmp/a.go\",\"type\":\"file\",\"time\":$NOW}" \
  "$BASE/api/heartbeat"
req "heartbeat-single" -X POST -H "Authorization: Basic $KEY_B64" \
  -H 'Content-Type: application/json' \
  -d "{\"entity\":\"/tmp/a.go\",\"type\":\"file\",\"project\":\"proj\",\"language\":\"Go\",\"editor\":\"vscode\",\"operating_system\":\"Linux\",\"machine\":\"box\",\"category\":\"coding\",\"time\":$NOW}" \
  "$BASE/api/heartbeat"
req "heartbeat-bulk" -X POST -H "Authorization: Basic $KEY_B64" \
  -H 'Content-Type: application/json' \
  -d "[{\"entity\":\"/tmp/a.go\",\"type\":\"file\",\"project\":\"proj\",\"language\":\"Go\",\"editor\":\"vscode\",\"operating_system\":\"Linux\",\"machine\":\"box\",\"category\":\"coding\",\"time\":$BEFORE},{\"entity\":\"/tmp/b.rs\",\"type\":\"file\",\"project\":\"proj2\",\"language\":\"Rust\",\"editor\":\"vscode\",\"operating_system\":\"Linux\",\"machine\":\"box\",\"category\":\"coding\",\"time\":$NOW}]" \
  "$BASE/api/heartbeats"
req "summary-auth" -H "Authorization: Basic $KEY_B64" "$BASE/api/summary?interval=today"
req "summary-no-auth" "$BASE/api/summary?interval=today"

# Fase 4.2: per-IP rate limits (defaults: signup 5/1h, login 10/1m).
rate() {
  local path="$1" n="$2"
  for i in $(seq 1 "$n"); do
    code="$(curl -sS -o /dev/null -w '%{http_code}' -X POST \
      -H 'Content-Type: application/x-www-form-urlencoded' \
      --data 'username=&password=' "$BASE$path")"
    if [[ "$i" -eq "$n" ]]; then
      echo "[rate-limit $path attempt $i] status=$code"
      [[ "$code" == "429" ]]
    fi
  done
}
rate /signup 6
rate /login 11

# Fase 4.3: captcha enabled -> signup requires it, PNG served from the store.
CAP_PORT="$((PORT + 1))"
CAP_TMP="$(mktemp -d)"
cat > "$CAP_TMP/config.yml" <<EOF2
server:
  listen_ipv4: 127.0.0.1
  port: $CAP_PORT
  base_path: /
db:
  name: $CAP_TMP/wakapi.db
  dialect: sqlite3
app:
  heartbeat_max_age: '168h'
security:
  signup_captcha: true
EOF2
"$BIN" --config "$CAP_TMP/config.yml" > "$CAP_TMP/server.log" 2>&1 &
CAP_PID=$!
cleanup_cap() { kill $CAP_PID 2>/dev/null || true; rm -rf "$CAP_TMP"; }
trap 'cleanup_cap; kill $PID 2>/dev/null || true; wait $PID 2>/dev/null || true; rm -rf "$TMP"' EXIT

CAP_BASE="http://127.0.0.1:$CAP_PORT"
for _ in $(seq 1 50); do
  if curl -fsS "$CAP_BASE/api/health" >/dev/null 2>&1; then break; fi
  sleep 0.1
done

CAP_PAGE="$(curl -sS "$CAP_BASE/signup")"
CAP_ID="$(printf '%s' "$CAP_PAGE" | sed -n 's/.*captcha_id=//p' | tr -d '\r\n')"
echo "[captcha-signup-page] captcha_id_len=${#CAP_ID}"
[[ "${#CAP_ID}" -eq 20 ]]

CAP_IMG="$CAP_TMP/captcha.png"
CAP_HDR="$(curl -sS -D - -o "$CAP_IMG" "$CAP_BASE/api/captcha/$CAP_ID.png")"
echo "[captcha-png] $(printf '%s' "$CAP_HDR" | tr -d '\r' | grep -iE '^(HTTP/|content-type|content-length)' | tr '\n' ' ')"
printf '%s' "$CAP_HDR" | tr -d '\r' | grep -qi '^content-type: image/png'
python3 - "$CAP_IMG" <<'PY'
import sys
data = open(sys.argv[1], "rb").read()
assert data[:8] == b"\x89PNG\r\n\x1a\n", data[:8]
assert len(data) > 1000, len(data)
print(f"[captcha-png-bytes] ok ({len(data)} bytes)")
PY

CAP_CODE="$(curl -sS -o /dev/null -w '%{http_code}' -X POST \
  -H 'Content-Type: application/x-www-form-urlencoded' \
  --data 'username=capuser&email=cap@example.com&password=secret123&password_repeat=secret123&location=' \
  "$CAP_BASE/signup")"
echo "[captcha-signup-missing] status=$CAP_CODE"
[[ "$CAP_CODE" == "400" ]]

CAP_CODE="$(curl -sS -o /dev/null -w '%{http_code}' -X POST \
  -H 'Content-Type: application/x-www-form-urlencoded' \
  --data 'username=capuser&email=cap@example.com&password=secret123&password_repeat=secret123&location=&captcha_id=wrong&captcha=000000' \
  "$CAP_BASE/signup")"
echo "[captcha-signup-wrong] status=$CAP_CODE"
[[ "$CAP_CODE" == "400" ]]
