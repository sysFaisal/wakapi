#!/usr/bin/env python3
"""Fase 0.5 parity harness: Go wakapi vs Rust wakapi-rs (health/heartbeat/summary).

Runs both servers alternately against identical seeded SQLite copies and compares
status codes and bodies for a fixed request sequence.
"""
import base64
import json
import os
import re
import shutil
import signal
import socket
import sqlite3
import subprocess
import sys
import time
import urllib.error
import urllib.request
from datetime import datetime, timedelta, timezone
from pathlib import Path
from urllib.parse import urlencode

RS = Path(__file__).resolve().parents[1]  # Rust repo root
WORK = Path("/tmp/opencode/wakapi-parity")
# Go upstream source: override with WAKAPI_GO_DIR or extract from git branch `upstream`.
GO_BRANCH = os.environ.get("WAKAPI_GO_BRANCH", "upstream")
ROOT = Path(os.environ.get("WAKAPI_GO_DIR", str(WORK / "wakapi-go-src")))
PORT = int(os.environ.get("PORT", "3002"))
BASE = f"http://127.0.0.1:{PORT}"
TZ = "UTC"

# Fase 4.1: shared cookie_key so the parity harness can build wakapi_auth
# cookies with either implementation and send the *same* value to both.
# Regenerated per run (like a fresh install with an empty cookie_key).
COOKIE_KEY_B64 = base64.b64encode(os.urandom(32)).decode()
COOKIEGEN_RS = RS / "target" / "debug" / "cookiegen"
COOKIEGEN_GO = WORK / "cookiegen-go"
# user3's stored password: Go utils.HashArgon2Id("password123",
# pepper="") with argon2id.DefaultParams. Seeded identically for both sides;
# cookie auth only ever compares sha256(hash) bindings against it.
USER3_PASSWORD = "password123"
USER3_HASH = "$argon2id$v=19$m=65536,t=1,p=8$oy9X7asLWvK9mvApyMCf9g$l57M3zi2hSnIoSqIWcZQfBmiPVJI3hMqSZ2JacjE2QQ"


def sh(cmd, cwd, env=None, check=True):
    return subprocess.run(cmd, cwd=cwd, env=env, check=check, text=True,
                          stdout=subprocess.PIPE, stderr=subprocess.STDOUT)


def find_go():
    go = shutil.which("go")
    if go:
        return go
    for cand in ("/usr/local/go/bin/go", "/usr/sbin/go", "/usr/bin/go"):
        if Path(cand).is_file() and os.access(cand, os.X_OK):
            return cand
    return None


def ensure_go_source():
    if (ROOT / "go.mod").exists():
        return
    if ROOT != WORK / "wakapi-go-src":
        print(f"BLOCKER: WAKAPI_GO_DIR ({ROOT}) does not contain go.mod", file=sys.stderr)
        sys.exit(2)
    print(f"[build] extract Go upstream from branch {GO_BRANCH} -> {ROOT}")
    shutil.rmtree(ROOT, ignore_errors=True)
    ROOT.mkdir(parents=True, exist_ok=True)
    archive = subprocess.Popen(["git", "archive", GO_BRANCH], cwd=RS, stdout=subprocess.PIPE)
    untar = subprocess.run(["tar", "-x", "-C", str(ROOT)], stdin=archive.stdout, check=True)
    archive.stdout.close()
    if archive.wait() != 0 or untar.returncode != 0:
        print(f"BLOCKER: failed to extract git branch {GO_BRANCH}", file=sys.stderr)
        sys.exit(2)


def build_all():
    ensure_go_source()
    print("[build] cargo build (wakapi-rs)")
    r = sh(["cargo", "build"], cwd=RS)
    print(r.stdout.strip().splitlines()[-1] if r.stdout.strip() else "ok")

    go = find_go()
    if not go:
        print("BLOCKER: go binary not found in PATH or /usr/local/go/bin/go", file=sys.stderr)
        sys.exit(2)
    print(f"[build] go build ({go}) -> {WORK / 'wakapi-go'}")
    r = sh([go, "build", "-o", str(WORK / "wakapi-go"), "."], cwd=ROOT)
    print(r.stdout.strip() or "ok")

    print(f"[build] go helper cookiegen-go -> {WORK / 'cookiegen-go'}")
    r = sh([go, "build", "-o", str(WORK / "cookiegen-go"), "."],
           cwd=RS / "scripts" / "cookiegen-go")
    print(r.stdout.strip() or "ok")


def generate_go_config(db_path):
    src = (ROOT / "config.default.yml").read_text()
    lines = src.splitlines()
    out = []
    section = None
    overrides = {
        (None, "quick_start"): "true",
        ("server", "port"): str(PORT),
        ("server", "listen_ipv6"): "'-'",
        ("server", "listen_socket"): "'-'",
        ("server", "public_url"): f"http://localhost:{PORT}",
        ("db", "name"): str(db_path),
        ("db", "dialect"): "sqlite3",
        ("db", "max_conn"): "1",
        ("app", "warm_caches"): "false",
        ("app", "leaderboard_enabled"): "true",
        ("security", "expose_metrics"): "true" if os.environ.get("PARITY_EXPOSE_METRICS") == "1" else "false",
        # Fase 4.1: identical derived session/auth keys on both sides.
        ("security", "cookie_key"): f"'{COOKIE_KEY_B64}'",
        # Fase 4.2: rate limits are exercised by the dedicated smoke check;
        # the parity flow intentionally exceeds 5/hour otherwise.
        ("security", "signup_max_rate"): "'100/1h'",
        ("security", "login_max_rate"): "'100/1m'",
        ("mail", "skip_verify_mx_record"): "true",
    }
    for ln in lines:
        m = re.match(r"^([A-Za-z_][\w]*):", ln)
        if m and not ln.startswith(" "):
            section = m.group(1)
        replaced = False
        for (sec, key), val in overrides.items():
            if sec is None and not ln.startswith(" ") and re.match(rf"^{re.escape(key)}:", ln):
                out.append(f"{key}: {val}")
                replaced = True
                break
            if sec == section and ln.startswith(" ") and re.match(rf"^\s+{re.escape(key)}:", ln):
                indent = re.match(r"^(\s+)", ln).group(1)
                out.append(f"{indent}{key}: {val}")
                replaced = True
                break
        if not replaced:
            out.append(ln)
    return "\n".join(out) + "\n"


import os as _os_mod
_EXPOSE = _os_mod.environ.get("PARITY_EXPOSE_METRICS", "0") == "1"


def generate_rust_config(db_path):
    return f"""quick_start: true
server:
  listen_ipv4: 127.0.0.1
  port: {PORT}
  base_path: /
  public_url: http://localhost:{PORT}
db:
  name: {db_path}
  dialect: sqlite3
  max_conn: 5
app:
  heartbeat_max_age: '168h'
security:
  expose_metrics: {'true' if _EXPOSE else 'false'}
  # Fase 4.1: mirror config.default.yml (insecure on localhost) + shared key.
  cookie_key: '{COOKIE_KEY_B64}'
  insecure_cookies: true
  cookie_max_age: 172800
  # Fase 4.2: keep parity flows below these limits (rate limit has a dedicated
  # smoke check).
  signup_max_rate: '100/1h'
  login_max_rate: '100/1m'
mail:
  enabled: false
  skip_verify_mx_record: true
"""


def seed_db(template_db):
    db = sqlite3.connect(template_db)
    db.executescript((RS / "migrations" / "0001_init.sql").read_text())
    db.executescript((RS / "migrations" / "0002_phase1_core.sql").read_text())
    db.executescript((RS / "migrations" / "0003_durations_summaries.sql").read_text())
    db.executescript((RS / "migrations" / "0004_diagnostics.sql").read_text())
    db.executescript((RS / "migrations" / "0005_leaderboard_items.sql").read_text())
    now_ms = int(time.time() * 1000)
    # share_data_max_days=-1 (unlimited) so third-party badges pass the
    # breadth check; sharing flags stay 0 for the 403 filter cases.
    db.execute(
        "INSERT INTO users (id, api_key, email, password, created_at, last_logged_in_at, has_data, heartbeats_timeout_sec, share_data_max_days, share_activity_chart) "
        "VALUES (?, ?, ?, ?, ?, ?, 0, 600, -1, 1)",
        ("user1", "apikey1", "user1@example.com", "", now_ms, now_ms),
    )
    db.execute("INSERT INTO api_keys (api_key, user_id, read_only, label) VALUES (?, ?, 0, ?)",
               ("apikey2", "user1", "secondary"))
    db.execute("INSERT INTO api_keys (api_key, user_id, read_only, label) VALUES (?, ?, 1, ?)",
               ("apiro", "user1", "readonly"))

    # Phase 1 scenario user: Asia/Tokyo TZ while the server runs with TZ=UTC.
    db.execute(
        "INSERT INTO users (id, api_key, email, password, created_at, last_logged_in_at, "
        "has_data, heartbeats_timeout_sec, location, start_of_week) "
        "VALUES (?, ?, ?, ?, ?, ?, 0, 600, ?, ?)",
        ("user2", "apikey-u2", "user2@example.com", "", now_ms, now_ms, "Asia/Tokyo", 1),
    )
    # Aliases: key = resolved target, value = incoming value (Go GetAliasOrDefault).
    db.execute(
        "INSERT INTO aliases (type, user_id, key, value) VALUES (0, ?, ?, ?)",
        ("user2", "baru", "lama"),
    )
    db.execute(
        "INSERT INTO aliases (type, user_id, key, value) VALUES (1, ?, ?, ?)",
        ("user2", "JavaScriptLang", "Javascript"),
    )
    # Language mappings: go -> Golang, test.go -> GoTest (higher precision wins).
    db.execute(
        "INSERT INTO language_mappings (user_id, extension, language) VALUES (?, ?, ?)",
        ("user2", "go", "Golang"),
    )
    db.execute(
        "INSERT INTO language_mappings (user_id, extension, language) VALUES (?, ?, ?)",
        ("user2", "test.go", "GoTest"),
    )
    # Project label: proj -> work (everything else falls back to "default").
    db.execute(
        "INSERT INTO project_labels (user_id, project_key, label) VALUES (?, ?, ?)",
        ("user2", "proj", "work"),
    )
    u2 = [
        (now_ms - 300_000, "proj", "/tmp/app.go", "Go", "main", "coding"),
        (now_ms - 230_000, "proj", "/tmp/app.test.go", "Go", "main", "coding"),
        (now_ms - 180_000, "lama", "/tmp/legacy.go", "Go", "dev", "coding"),
        (now_ms - 120_000, "other", "/tmp/script.js", "Javascript", "dev", "coding"),
        (now_ms - 60_000, "other", "/tmp/end.rs", "Rust", "dev", "coding"),
        (now_ms - 30_000, "other", "/tmp/end2.rs", "Rust", "dev", "coding"),
    ]
    for i, (ts, project, entity, language, branch, category) in enumerate(u2):
        db.execute(
            "INSERT INTO heartbeats (user_id, entity, type, category, project, branch, language, "
            "is_write, editor, operating_system, machine, time, hash, created_at) "
            "VALUES (?, ?, 'file', ?, ?, ?, ?, 1, 'vscode', 'Linux', 'box', ?, ?, ?)",
            ("user2", entity, category, project, branch, language, ts, f"u2-h{i}", ts),
        )

    # ---- Fase 2 persistent durations/summaries scenarios ----
    today = datetime.now(timezone.utc).date()

    def day_ms(offset, h=0, mi=0, sec=0, ms=0):
        dd = today + timedelta(days=offset)
        dt = datetime(dd.year, dd.month, dd.day, h, mi, sec, ms * 1000, tzinfo=timezone.utc)
        return int(dt.timestamp() * 1000)

    for uid, key in [("user3", "apikey-u3"), ("user4", "apikey-u4"), ("user5", "apikey-u5")]:
        # user3 carries a real password hash so Fase 4 cookie/login parity has
        # a user with credentials; API-key auth never looks at passwords.
        pw = USER3_HASH if uid == "user3" else ""
        db.execute(
            "INSERT INTO users (id, api_key, email, password, created_at, last_logged_in_at, "
            "has_data, heartbeats_timeout_sec, location, start_of_week) "
            "VALUES (?, ?, ?, ?, ?, ?, 0, 600, ?, 1)",
            (uid, key, f"{uid}@example.com", pw, now_ms, now_ms, ""),
        )

    # Fase 4.4 settings user: real credentials, no data at all, so a time zone
    # change triggers Go's 202 regeneration path without touching summaries.
    db.execute(
        "INSERT INTO users (id, api_key, email, password, created_at, last_logged_in_at, "
        "has_data, heartbeats_timeout_sec, location, start_of_week) "
        "VALUES (?, ?, ?, ?, ?, ?, 0, 600, ?, 1)",
        ("user6", "apikey-u6", "user6@example.com", USER3_HASH, now_ms, now_ms, ""),
    )

    hb_counter = {"user3": 0, "user4": 0, "user5": 0}

    # ---- Fase 4.2 invite codes (key_string_values, Go KeyInviteCode="invite") ----
    now_rfc = datetime.now(timezone.utc).isoformat().replace("+00:00", "Z")
    expired_rfc = (datetime.now(timezone.utc) - timedelta(hours=25)).isoformat().replace("+00:00", "Z")
    db.execute(
        "INSERT INTO key_string_values (key, value) VALUES (?, ?)",
        ("invite_invite_valid", f"user1,{now_rfc}"),
    )
    db.execute(
        "INSERT INTO key_string_values (key, value) VALUES (?, ?)",
        ("invite_invite_expired", f"user1,{expired_rfc}"),
    )

    def add_hb(uid, ts, project, entity=None):
        n = hb_counter[uid]
        hb_counter[uid] = n + 1
        db.execute(
            "INSERT INTO heartbeats (user_id, entity, type, category, project, branch, language, "
            "is_write, editor, operating_system, machine, time, hash, created_at) "
            "VALUES (?, ?, 'file', 'coding', ?, 'main', 'Go', 1, 'vim', 'Linux', 'box', ?, ?, ?)",
            (uid, entity or f"/tmp/{project}.go", project, ts, f"{uid}-seed-{n}", ts),
        )

    def add_summary(uid, from_ms, to_ms, num_hb, project_key, total):
        cur = db.execute(
            "INSERT INTO summaries (user_id, from_time, to_time, num_heartbeats) VALUES (?, ?, ?, ?)",
            (uid, from_ms, to_ms, num_hb),
        )
        sid = cur.lastrowid
        for typ, key in [
            (0, project_key), (1, "Go"), (2, "vim"), (3, "Linux"),
            (4, "box"), (8, "coding"),
        ]:
            db.execute(
                "INSERT INTO summary_items (summary_id, type, key, total) VALUES (?, ?, ?, ?)",
                (sid, typ, key, total),
            )

    # user3: persisted summary matching its 4 heartbeats -> Retrieve uses cache, Summarize recomputes live.
    add_summary("user3", day_ms(-1, 10), day_ms(-1, 10, 5), 4, "cached-proj", 500)
    for i, (mi, sec) in enumerate(((0, 0), (1, 0), (1, 30), (4, 0))):
        add_hb("user3", day_ms(-1, 10, mi, sec), "live-proj" if i < 3 else "cached-proj")

    # user4: persisted summaries with a missing day in between (cross-day gap).
    add_summary("user4", day_ms(-3, 10), day_ms(-3, 10, 2), 2, "seed-old", 100)
    add_summary("user4", day_ms(-1, 12), day_ms(-1, 12, 5), 2, "seed-recent", 300)
    add_hb("user4", day_ms(-3, 10, 0, 0), "old-live")
    add_hb("user4", day_ms(-3, 10, 1, 30), "old-live")
    add_hb("user4", day_ms(-2, 11, 0, 0), "gap-a")
    add_hb("user4", day_ms(-2, 11, 2, 0), "gap-b")
    add_hb("user4", day_ms(-2, 11, 3, 0), "gap-b")
    add_hb("user4", day_ms(-2, 11, 5, 0), "gap-a")
    add_hb("user4", day_ms(-1, 12, 0, 0), "recent-live")
    add_hb("user4", day_ms(-1, 12, 4, 30), "recent-live")

    # user5: stale persisted summary covering seeded heartbeats; an older POST deletes it.
    add_summary("user5", day_ms(-1, 10), day_ms(-1, 10, 3), 2, "stale-cached", 777)
    add_hb("user5", day_ms(-1, 10, 0, 0), "live-new")
    add_hb("user5", day_ms(-1, 10, 1, 0), "live-new")

    # ---- Fase 3.4 scenarios: user_agent + leaderboard_items ----
    # Extra heartbeats for user1 with user_agent (projects/user_agents/htb GET).
    for i, (ts, project, language, entity) in enumerate([
        (day_ms(-1, 10, 0, 0), "alpha", "Go", "/tmp/alpha.go"),
        (day_ms(-1, 10, 2, 0), "alpha", "Go", "/tmp/alpha2.go"),
        (day_ms(-1, 11, 0, 0), "beta proj", "Rust", "/tmp/beta.rs"),
    ]):
        db.execute(
            "INSERT INTO heartbeats (user_id, entity, type, category, project, branch, language, "
            "is_write, editor, operating_system, machine, user_agent, time, hash, created_at) "
            "VALUES (?, ?, 'file', 'coding', ?, 'main', ?, 1, 'vscode', 'Linux', 'box', "
            "'wakatime/vscode', ?, ?, ?)",
            ("user1", entity, project, language, ts, f"u1-ua-{i}", ts),
        )
    # leaderboard_items.total is Go time.Duration: int64 NANOSECONDS in DB.
    # (Rust handler divides by 1e9 to get seconds — same contract.)
    lb_rows = [
        # user_id, interval, by, total_ns, key
        ("user1", "7_days", None, 7_200_000_000_000, None),
        ("user2", "7_days", None, 3_600_000_000_000, None),
        ("user3", "7_days", None, 0, None),
        ("user1", "7_days", 1, 5_400_000_000_000, "Go"),
        ("user1", "7_days", 1, 1_800_000_000_000, "Rust"),
        ("user2", "7_days", 1, 3_600_000_000_000, "Go"),
        ("user3", "7_days", 1, 900_000_000_000, "Rust"),
    ]
    for uid, interval, byv, total, key in lb_rows:
        db.execute(
            'INSERT INTO leaderboard_items (user_id, "interval", "by", total, "key", created_at) '
            "VALUES (?, ?, ?, ?, ?, ?)",
            (uid, interval, byv, total, key, now_ms),
        )
    db.commit()
    db.close()


def wait_ready(proc, log_path):
    deadline = time.time() + 20
    while time.time() < deadline:
        if proc.poll() is not None:
            print(Path(log_path).read_text()[-4000:], file=sys.stderr)
            raise RuntimeError(f"server exited early with {proc.returncode}")
        try:
            with urllib.request.urlopen(BASE + "/api/health", timeout=0.5) as resp:
                if resp.status == 200:
                    return
        except Exception:
            time.sleep(0.1)
    print(Path(log_path).read_text()[-4000:], file=sys.stderr)
    raise RuntimeError("server did not become ready")


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return None


def _resp_headers(h):
    if h is None:
        return {}
    return {
        "location": h.get("Location"),
        "set_cookie": list(h.get_all("Set-Cookie") or []),
    }

def request(method, path, body=None, headers=None):
    hdrs = dict(headers or {})
    data = None
    if body is not None:
        data = body if isinstance(body, bytes) else json.dumps(body).encode()
        hdrs.setdefault("Content-Type", "application/json")
    req = urllib.request.Request(BASE + path, data=data, headers=hdrs, method=method)
    opener = urllib.request.build_opener(NoRedirect)
    try:
        with opener.open(req, timeout=10) as resp:
            return resp.status, resp.read(), _resp_headers(resp.headers)
    except urllib.error.HTTPError as e:
        return e.code, e.read(), _resp_headers(e.headers)


def build_cases():
    now = int(time.time())
    today = datetime.fromtimestamp(now, tz=timezone.utc).date()
    single = {
        "entity": "/tmp/a.go", "type": "file", "project": "proj", "branch": "main",
        "language": "Go", "editor": "vscode", "operating_system": "Linux",
        "machine": "box", "category": "coding", "is_write": True, "time": now - 60,
    }
    valid_a = {
        "entity": "/tmp/a.go", "type": "file", "project": "proj", "branch": "main",
        "language": "Go", "editor": "vscode", "operating_system": "Linux",
        "machine": "box", "category": "coding", "is_write": True, "time": now - 120,
    }
    valid_b = {
        "entity": "/tmp/b.rs", "type": "file", "project": "proj2", "branch": "dev",
        "language": "Rust", "editor": "vscode", "operating_system": "Linux",
        "machine": "box", "category": "coding", "is_write": True, "time": now - 60,
    }
    no_entity = {
        "type": "file", "project": "proj", "branch": "main",
        "language": "Go", "editor": "vscode", "operating_system": "Linux",
        "machine": "box", "category": "coding", "time": now - 30,
    }
    outdated = {
        "entity": "/tmp/old.go", "type": "file", "project": "proj",
        "language": "Go", "time": now - 30 * 86400,
    }
    b64 = base64.b64encode(b"apikey1").decode()
    auth = {"Authorization": f"Basic {b64}"}
    ro_b64 = base64.b64encode(b"apiro").decode()
    ro_auth = {"Authorization": f"Basic {ro_b64}"}
    u2_b64 = base64.b64encode(b"apikey-u2").decode()
    u2_auth = {"Authorization": f"Basic {u2_b64}"}
    u3_b64 = base64.b64encode(b"apikey-u3").decode()
    u3_auth = {"Authorization": f"Basic {u3_b64}"}
    u4_b64 = base64.b64encode(b"apikey-u4").decode()
    u4_auth = {"Authorization": f"Basic {u4_b64}"}
    u5_b64 = base64.b64encode(b"apikey-u5").decode()
    u5_auth = {"Authorization": f"Basic {u5_b64}"}

    yday = (today - timedelta(days=1)).isoformat()
    d3 = (today - timedelta(days=3)).isoformat()
    today_s = today.isoformat()

    def hist_hb(offset_s):
        dd = today + timedelta(days=-1)
        base = datetime(dd.year, dd.month, dd.day, 9, 0, 0, tzinfo=timezone.utc)
        ts = int((base + timedelta(seconds=offset_s)).timestamp())
        return {
            "entity": "/tmp/hist.go", "type": "file", "project": "historical",
            "branch": "main", "language": "Go", "editor": "vim",
            "operating_system": "Linux", "machine": "box", "category": "coding",
            "is_write": True, "time": ts,
        }
    old_batch = [hist_hb(0), hist_hb(60), hist_hb(90)]

    cases = [
        ("01-health-json", "GET", "/api/health", None,
         {"Content-Type": "application/json"}, "json"),
        ("02-health-plain", "GET", "/api/health", None, {}, "text"),
        ("03-heartbeat-no-auth", "POST", "/api/heartbeat", single, {}, "text"),
        ("04-heartbeat-single", "POST", "/api/heartbeat", single, auth, "json"),
        ("05-heartbeat-bulk", "POST", "/api/heartbeats",
         [valid_a, valid_b, no_entity, outdated], auth, "json"),
        ("06a-all-invalid", "POST", "/api/heartbeats", [{}, {"entity": "/tmp/x"}], auth, "text"),
        ("06b-all-outdated", "POST", "/api/heartbeats", [outdated], auth, "text"),
        ("06c-mixed-invalid-outdated", "POST", "/api/heartbeats",
         [{}, outdated], auth, "text"),
        ("06d-malformed-json", "POST", "/api/heartbeat", b"{not json", auth, "text-noise"),
        ("07-heartbeat-readonly-key", "POST", "/api/heartbeat", single, ro_auth, "text"),
        ("08-heartbeat-query-key", "POST", f"/api/heartbeat?api_key=apikey1", single, {}, "json"),
        ("09-summary-today", "GET", "/api/summary?interval=today", None, auth, "summary"),
        ("10-summary-week-recompute", "GET",
         "/api/summary?interval=week&recompute=true", None, auth, "summary"),
        ("11-summary-invalid-interval", "GET", "/api/summary?interval=invalid",
         None, auth, "summary"),
        ("12-summary-missing-range", "GET", "/api/summary", None, auth, "text"),
        ("13-summary-from-to", "GET",
         f"/api/summary?from={(today).isoformat()}&to={(today + __import__('datetime').timedelta(days=1)).isoformat()}",
         None, auth, "summary"),
        ("14-summary-readonly-key", "GET", "/api/summary?interval=today", None, ro_auth, "summary"),
        ("15a-summary-yesterday", "GET", "/api/summary?interval=yesterday", None, auth, "summary"),
        ("15b-summary-month", "GET", "/api/summary?interval=month", None, auth, "summary"),
        ("15c-summary-year", "GET", "/api/summary?interval=year", None, auth, "summary"),
        ("15d-summary-last_7_days", "GET", "/api/summary?interval=last_7_days", None, auth, "summary"),
        ("15e-summary-any", "GET", "/api/summary?interval=any", None, auth, "summary"),
        ("16-summary-u2-today-tz", "GET", "/api/summary?interval=today", None, u2_auth, "summary"),
        ("17-summary-u2-project", "GET", "/api/summary?interval=today&project=proj",
         None, u2_auth, "summary"),
        ("18-summary-u2-label", "GET", "/api/summary?interval=today&label=work",
         None, u2_auth, "summary"),
        ("19-summary-u2-project-alias", "GET", "/api/summary?interval=today&project=baru",
         None, u2_auth, "summary"),
        ("20-summary-u2-language-alias", "GET",
         "/api/summary?interval=today&language=JavaScriptLang", None, u2_auth, "summary"),
        # ---- Fase 2: persisted summaries / cache vs recompute / gaps / invalidation ----
        ("21-cache-seeded-retrieve", "GET",
         f"/api/summary?from={yday}&to={today_s}", None, u3_auth, "summary"),
        ("22-cache-recompute", "GET",
         f"/api/summary?from={yday}&to={today_s}&recompute=true", None, u3_auth, "summary"),
        ("23-gap-seeded-retrieve", "GET",
         f"/api/summary?from={d3}&to={today_s}", None, u4_auth, "summary"),
        ("24-gap-recompute", "GET",
         f"/api/summary?from={d3}&to={today_s}&recompute=true", None, u4_auth, "summary"),
        ("25-oldhb-before", "GET",
         f"/api/summary?from={yday}&to={today_s}", None, u5_auth, "summary"),
        ("26-oldhb-post", "POST", "/api/heartbeats", old_batch, u5_auth, "json"),
        ("27-oldhb-after", "GET",
         f"/api/summary?from={yday}&to={today_s}", None, u5_auth, "summary"),
        # ---- Fase 3.1: root / diagnostics / avatar ----
        ("28-root-browser", "GET", "/api/", None,
         {"User-Agent": "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0 Safari/537.36"}, "text"),
        ("29-root-wakatime-ua", "GET", "/api/", None,
         {"User-Agent": "wakatime/1.0"}, "text"),
        ("30-root-empty-ua", "GET", "/api/", None, {"User-Agent": ""}, "text"),
        ("31-diag-valid", "POST", "/api/plugins/errors",
         {"platform": "linux", "architecture": "amd64", "plugin": "vscode/1.0",
          "cli_version": "16.0", "logs": "line1", "stacktrace": "trace"}, {}, "json"),
        ("32-diag-invalid", "POST", "/api/plugins/errors", b"{not json", {}, "text-noise"),
        ("33a-avatar-known", "GET", "/api/avatar/user1.svg", None, {}, "avatar"),
        ("33b-avatar-unknown", "GET", "/api/avatar/nobody.svg", None, {}, "avatar"),
        ("34-avatar-nosvg", "GET", "/api/avatar/user1", None, {}, "text"),
        # ---- Fase 3.2: badges ----
        ("35-badge-svg-valid", "GET", "/api/badge/user1/interval:last_30_days", None, {}, "badge"),
        ("36-badge-svg-custom", "GET",
         "/api/badge/user1/interval:today?label=Code+time&color=ff0000", None, {}, "badge"),
        ("37-badge-svg-unknown-user", "GET", "/api/badge/nope/interval:today", None, {}, "text"),
        ("38-badge-svg-project-sharing", "GET",
         "/api/badge/user1/interval:today/project:proj", None, {}, "text"),
        ("39-badge-svg-self-any", "GET", "/api/badge/user1/interval:any", None, auth, "badge"),
        ("40-badge-svg-other-any", "GET", "/api/badge/user1/interval:any", None, u2_auth, "badge"),
        ("44-badge-svg-too-broad", "GET", "/api/badge/user2/interval:any", None, {}, "text"),
        ("41-shields-valid", "GET", "/api/compat/shields/v1/user1/interval:today", None, {}, "json"),
        ("42-shields-unknown-user", "GET", "/api/compat/shields/v1/nope/interval:today", None, {}, "text"),
        ("43-shields-project-sharing", "GET",
         "/api/compat/shields/v1/user1/interval:today/project:proj", None, {}, "text"),
        # ---- Fase 3.3: WakaTime compat part 1 ----
        ("45-waka-user-current", "GET",
         "/api/compat/wakatime/v1/users/current", None, auth, "json"),
        ("46-waka-user-self", "GET",
         "/api/compat/wakatime/v1/users/user1", None, auth, "json"),
        ("47-waka-user-other", "GET",
         "/api/compat/wakatime/v1/users/user1", None, u2_auth, "text"),
        ("48-waka-user-noauth", "GET",
         "/api/compat/wakatime/v1/users/current", None, {}, "text"),
        ("49-waka-user-unknown-admin", "GET",
         "/api/compat/wakatime/v1/users/nope", None, auth, "text"),
        ("50-waka-summaries-range-today", "GET",
         "/api/compat/wakatime/v1/users/current/summaries?range=today", None, auth, "json-drift"),
        ("51-waka-summaries-range-7d", "GET",
         "/api/compat/wakatime/v1/users/current/summaries?range=last_7_days", None, auth, "json-drift"),
        ("52-waka-summaries-start-end", "GET",
         f"/api/compat/wakatime/v1/users/current/summaries?start={yday}&end={today_s}", None, auth, "json-drift"),
        ("53-waka-summaries-invalid-range", "GET",
         "/api/compat/wakatime/v1/users/current/summaries?range=nope", None, auth, "text"),
        ("54-waka-summaries-missing-start", "GET",
         "/api/compat/wakatime/v1/users/current/summaries", None, auth, "text"),
        ("55-waka-summaries-end-before-start", "GET",
         f"/api/compat/wakatime/v1/users/current/summaries?start={today_s}&end={yday}", None, auth, "text"),
        ("56-waka-summaries-u2-filter", "GET",
         f"/api/compat/wakatime/v1/users/user2/summaries?range=today&project=proj", None, u2_auth, "json-drift"),
        ("57-waka-stats-today-self", "GET",
         "/api/compat/wakatime/v1/users/user1/stats/today", None, auth, "json-drift"),
        ("58-waka-stats-v1-alias", "GET",
         "/api/v1/users/user1/stats/last_7_days", None, auth, "json-drift"),
        ("59-waka-stats-norange-self", "GET",
         "/api/compat/wakatime/v1/users/user1/stats", None, auth, "json-drift"),
        ("60-waka-stats-thirdparty-today", "GET",
         "/api/compat/wakatime/v1/users/user1/stats/today", None, {}, "json-drift"),
        ("61-waka-stats-thirdparty-filter", "GET",
         "/api/compat/wakatime/v1/users/user1/stats/today?project=proj", None, {}, "text"),
        ("62-waka-stats-unknown-user", "GET",
         "/api/compat/wakatime/v1/users/nope/stats/today", None, {}, "text"),
        ("63-waka-stats-invalid-range", "GET",
         "/api/compat/wakatime/v1/users/user1/stats/nope", None, auth, "text"),
        ("64-waka-stats-too-broad", "GET",
         "/api/compat/wakatime/v1/users/user2/stats/any", None, {}, "text"),
        ("65-waka-statusbar-self", "GET",
         "/api/compat/wakatime/v1/users/current/statusbar/today", None, auth, "json-drift"),
        ("66-waka-statusbar-v1", "GET",
         "/api/v1/users/user1/statusbar/today", None, auth, "json-drift"),
        ("67-waka-statusbar-invalid", "GET",
         "/api/compat/wakatime/v1/users/current/statusbar/nope", None, auth, "text"),
        ("68-waka-statusbar-noauth", "GET",
         "/api/compat/wakatime/v1/users/current/statusbar/today", None, {}, "text"),
        ("69-waka-alltime-self", "GET",
         "/api/compat/wakatime/v1/users/current/all_time_since_today", None, auth, "json-drift"),
        ("70-waka-alltime-filter", "GET",
         "/api/compat/wakatime/v1/users/current/all_time_since_today?project=proj", None, auth, "json-drift"),
        ("71-waka-alltime-other", "GET",
         "/api/compat/wakatime/v1/users/user1/all_time_since_today", None, u2_auth, "text"),
        # Fase 3.4: projects / heartbeats GET / user_agents / leaders
        ("72-waka-projects-self", "GET",
         "/api/compat/wakatime/v1/users/current/projects", None, auth, "json"),
        ("73-waka-projects-q", "GET",
         "/api/compat/wakatime/v1/users/current/projects?q=al", None, auth, "json"),
        ("74-waka-projects-one", "GET",
         "/api/compat/wakatime/v1/users/current/projects/alpha", None, auth, "json"),
        ("75-waka-projects-missing", "GET",
         "/api/compat/wakatime/v1/users/current/projects/nope", None, auth, "text"),
        ("76-waka-projects-noauth", "GET",
         "/api/compat/wakatime/v1/users/current/projects", None, {}, "text"),
        ("77-waka-heartbeats-get", "GET",
         f"/api/compat/wakatime/v1/users/current/heartbeats?date={yday}", None, auth, "json"),
        ("78-waka-heartbeats-bad-date", "GET",
         "/api/compat/wakatime/v1/users/current/heartbeats?date=nope", None, auth, "text"),
        ("79-waka-user-agents", "GET",
         "/api/compat/wakatime/v1/users/current/user_agents", None, auth, "text"),
        ("80-waka-leaders-noauth", "GET",
         "/api/compat/wakatime/v1/leaders", None, {}, "json-drift"),
        ("81-waka-leaders-auth", "GET",
         "/api/compat/wakatime/v1/leaders", None, auth, "json-drift"),
        ("82-waka-leaders-lang", "GET",
         "/api/compat/wakatime/v1/leaders?language=go", None, auth, "json-drift"),
        ("83-waka-leaders-page2", "GET",
         "/api/compat/wakatime/v1/leaders?page=2&page_size=1", None, {}, "json-drift"),
        # Fase 3.5: activity chart
        ("84-activity-self", "GET",
         "/api/activity/chart/user1.svg", None, auth, "activity"),
        ("85-activity-noauth", "GET",
         "/api/activity/chart/user1.svg", None, {}, "activity"),
        ("86-activity-nosvg", "GET",
         "/api/activity/chart/user1", None, auth, "text"),
        ("87-activity-unknown", "GET",
         "/api/activity/chart/nope.svg", None, auth, "text"),
        ("88-activity-dark-noattr", "GET",
         "/api/activity/chart/user1.svg?dark=true&noattr=true", None, auth, "activity"),
        ("89-activity-dark-false-noattr-false", "GET",
         "/api/activity/chart/user1.svg?dark=false&noattr=false", None, auth, "activity"),
        # Fase 3.5: metrics (expose false -> 404; expose true -> filtered kind)
        ("90-metrics-off", "GET",
         "/api/metrics", None, auth, "metrics"),
        ("91-metrics-auth", "GET",
         "/api/metrics", None, auth, "metrics"),
        ("92-metrics-noauth", "GET",
         "/api/metrics", None, {}, "metrics"),
    ]

    # ---- Fase 4.1: cookie (wakapi_auth) auth parity ----
    # Cookies are built by BOTH implementations against the shared cookie_key;
    # the same value is then sent to both servers. Parity compares acceptance,
    # redirect target and Set-Cookie names/attributes — never cookie values
    # (session payloads are gob vs JSON by design, see utils/cookie.rs docs).
    def gen_cookie_rs(username, hash_=None, binding=None, now_offset=0):
        cmd = [str(COOKIEGEN_RS), "--key", COOKIE_KEY_B64, "--username", username]
        if hash_ is not None:
            cmd += ["--hash", hash_]
        if binding is not None:
            cmd += ["--binding", binding]
        cmd += ["--now-offset", str(now_offset)]
        return sh(cmd, cwd=RS).stdout.strip()

    def gen_cookie_go(username, hash_=None, binding=None, now_offset=0):
        cmd = [str(COOKIEGEN_GO), "cookie", "--key", COOKIE_KEY_B64, "--username", username]
        if hash_ is not None:
            cmd += ["--hash", hash_]
        if binding is not None:
            cmd += ["--binding", binding]
        cmd += ["--now-offset", str(now_offset)]
        return sh(cmd, cwd=RS).stdout.strip()

    def ck(value):
        return {"Cookie": f"wakapi_auth={value}"}

    cookie_rs = gen_cookie_rs("user3", hash_=USER3_HASH)
    cookie_go = gen_cookie_go("user3", hash_=USER3_HASH)
    cookie_wrong_binding = gen_cookie_rs("user3", hash_=USER3_HASH, binding="00" * 32)
    cookie_empty_password = gen_cookie_rs("user1", hash_="")  # user1.password == ""
    cookie_expired = gen_cookie_rs("user3", hash_=USER3_HASH, now_offset=-999_999)

    cases += [
        ("30-settings-no-cookie", "GET", "/settings", None, {}, "auth"),
        ("30-settings-cookie-rs", "GET", "/settings", None, ck(cookie_rs), "auth"),
        ("30-settings-cookie-go", "GET", "/settings", None, ck(cookie_go), "auth"),
        ("30-settings-cookie-malformed", "GET", "/settings", None, ck("garbage"), "auth"),
        ("30-settings-cookie-wrong-binding", "GET", "/settings", None,
         ck(cookie_wrong_binding), "auth"),
        ("30-settings-cookie-empty-password", "GET", "/settings", None,
         ck(cookie_empty_password), "auth"),
        ("30-settings-cookie-expired", "GET", "/settings", None, ck(cookie_expired), "auth"),
        # cookie modality also applies to API routes (Go NewApiAuthenticateMiddleware)
        ("30-api-cookie-rs", "GET", "/api/summary?interval=today", None,
         ck(cookie_rs), "auth"),
        # invalid cookie must fall through to the API-key modality on both sides
        ("30-api-cookie-fallback-key", "GET", "/api/summary?interval=today", None,
         {**ck("garbage"), **auth}, "json-drift"),
    ]

    # ---- Fase 4.2: setup / signup / login / logout ----
    # Bodies are form-encoded. The `auth` comparator checks status, redirect
    # target and Set-Cookie name/attributes; HTML bodies are Fase 5.
    def form(data):
        return {"Content-Type": "application/x-www-form-urlencoded"}, urlencode(data).encode()

    def signup_form(username="signupuser", email="signup@example.com", password="secret123",
                    repeat="secret123", invite="", captcha_id="", captcha=""):
        data = {
            "username": username, "email": email, "password": password,
            "password_repeat": repeat, "location": "",
        }
        if invite:
            data["invite_code"] = invite
        if captcha_id or captcha:
            data["captcha_id"] = captcha_id
            data["captcha"] = captcha
        return form(data)

    fh, signup_body = signup_form()
    bad_name_h, bad_name_body = signup_form(username="bad name")
    mismatch_h, mismatch_body = signup_form(repeat="different1")
    expired_h, expired_body = signup_form(username="expireduser",
                                          email="expired@example.com",
                                          invite="invite_expired")
    invited_h, invited_body = signup_form(username="inviteduser",
                                          email="invited@example.com",
                                          invite="invite_valid")
    login_h, login_body = form({"username": "user3", "password": "password123"})
    login_wrong_h, login_wrong_body = form({"username": "user3", "password": "nope"})
    login_missing_h, login_missing_body = form({"username": "user3", "password": ""})
    login_nouser_h, login_nouser_body = form({"username": "nobody", "password": "nope"})
    login_email_h, login_email_body = form({"username": "user3@example.com",
                                            "password": "password123"})
    login_signup_h, login_signup_body = form({"username": "signupuser",
                                              "password": "secret123"})

    cases += [
        ("40-setup-no-auth", "GET", "/setup", None, {}, "auth"),
        ("40-setup-cookie", "GET", "/setup", None, ck(cookie_rs), "auth"),
        ("41-signup-missing", "POST", "/signup", b"", form({})[0], "auth"),
        ("42-signup-bad-username", "POST", "/signup", bad_name_body, bad_name_h, "auth"),
        ("43-signup-password-mismatch", "POST", "/signup", mismatch_body, mismatch_h, "auth"),
        ("44-signup-success", "POST", "/signup", signup_body, fh, "auth"),
        ("45-signup-duplicate", "POST", "/signup", signup_body, fh, "auth"),
        ("46-signup-invite-expired", "POST", "/signup", expired_body, expired_h, "auth"),
        ("47-signup-invite-valid", "POST", "/signup", invited_body, invited_h, "auth"),
        ("48-login-missing", "POST", "/login", login_missing_body, login_missing_h, "auth"),
        ("49-login-unknown-user", "POST", "/login", login_nouser_body, login_nouser_h, "auth"),
        ("50-login-wrong-password", "POST", "/login", login_wrong_body, login_wrong_h, "auth"),
        ("51-login-success", "POST", "/login", login_body, login_h, "auth"),
        ("52-login-by-email", "POST", "/login", login_email_body, login_email_h, "auth"),
        ("53-login-signup-user", "POST", "/login", login_signup_body, login_signup_h, "auth"),
        ("54-login-with-cookie", "POST", "/login", login_body,
         {**ck(cookie_rs), **login_h}, "auth"),
        ("55-logout-no-cookie", "POST", "/logout", None, {}, "auth"),
        ("55-logout-with-cookie", "POST", "/logout", None, ck(cookie_rs), "auth"),
        # ---- Fase 4.3: captcha route (unknown ids render an empty 200 PNG) ----
        ("56-captcha-unknown-png", "GET", "/api/captcha/unknownid.png", None, {}, "text"),
        ("57-captcha-wrong-ext", "GET", "/api/captcha/unknownid.gif", None, {}, "text"),
        ("58-captcha-no-ext", "GET", "/api/captcha/unknownid", None, {}, "text"),
        ("59-captcha-download-path", "GET", "/api/captcha/download/unknownid.png",
         None, {}, "text"),
        ("60-captcha-empty-id", "GET", "/api/captcha/.png", None, {}, "text"),
        # ---- Fase 4.3: gorilla/schema rejects unknown form keys ----
        ("61-signup-unknown-field", "POST", "/signup",
         signup_body + b"&extra_field=1", fh, "auth"),
        ("62-login-unknown-field", "POST", "/login",
         login_body + b"&extra_field=1", login_h, "auth"),
    ]

    # ---- Fase 4.4: settings backend actions ----
    # All mutations authenticate with user6 (real password, zero data). The
    # `auth` comparator covers status + redirect + Set-Cookie; bodies are Fase 5.
    cookie6 = gen_cookie_rs("user6", hash_=USER3_HASH)

    def settings_form(data):
        hdrs = {"Content-Type": "application/x-www-form-urlencoded"}
        return hdrs, urlencode(data, doseq=True).encode()

    noauth_headers, noauth_body = settings_form({"action": "update_user"})

    def settings_case(name, data):
        hdrs, body = settings_form(data)
        return (name, "POST", "/settings", body, {**ck(cookie6), **hdrs}, "auth")

    def update_user(**overrides):
        data = {"action": "update_user", "email": "user6@example.com",
                "location": "Local", "start_of_week": "1",
                "reports_weekly": "true", "public_leaderboard": "true"}
        data.update(overrides)
        return data

    cases += [
        settings_case("70-settings-update-user-ok", update_user(start_of_week="2")),
        settings_case("71-settings-update-user-bad-email", update_user(email="not-an-email")),
        settings_case("72-settings-update-user-bad-tz", update_user(location="Not/AZone")),
        settings_case("73-settings-update-user-bad-week", update_user(start_of_week="9")),
        settings_case("74-settings-update-user-bad-bool", update_user(reports_weekly="maybe")),
        settings_case("75-settings-update-user-unknown-key", update_user(foo="1")),
        settings_case("76-settings-update-user-tz", update_user(location="Asia/Tokyo")),
        settings_case("77-settings-change-password-wrong", {
            "action": "change_password", "password_old": "wrong",
            "password_new": "abcdef", "password_repeat": "abcdef"}),
        settings_case("78-settings-change-password-short", {
            "action": "change_password", "password_old": "password123",
            "password_new": "abc", "password_repeat": "abc"}),
        settings_case("79-settings-add-api-key", {
            "action": "add_api_key", "api_name": "extra", "api_readonly": "true"}),
        settings_case("80-settings-add-api-key-no-label", {
            "action": "add_api_key", "api_name": "", "api_readonly": "false"}),
        settings_case("81-settings-delete-api-key-main", {
            "action": "delete_api_key", "api_key_value": "apikey-u6"}),
        settings_case("82-settings-delete-api-key-missing", {
            "action": "delete_api_key", "api_key_value": "nope"}),
        settings_case("83-settings-reset-apikey", {"action": "reset_apikey"}),
        settings_case("84-settings-add-alias", {
            "action": "add_alias", "key": "foo", "value": "bar", "type": "0"}),
        settings_case("85-settings-add-alias-bad-type", {
            "action": "add_alias", "key": "foo", "value": "bar", "type": "99"}),
        settings_case("86-settings-add-alias-wildcard", {
            "action": "add_alias", "key": "foo", "value": "ab*", "type": "0"}),
        settings_case("87-settings-delete-alias", {
            "action": "delete_alias", "key": "foo", "type": "0"}),
        settings_case("88-settings-delete-alias-missing", {
            "action": "delete_alias", "key": "nope", "type": "0"}),
        settings_case("89-settings-add-label", {
            "action": "add_label", "key": ["proj1", "proj2"], "value": "work"}),
        settings_case("90-settings-add-label-empty", {
            "action": "add_label", "key": [""], "value": "work"}),
        settings_case("91-settings-delete-label", {
            "action": "delete_label", "key": "work", "value": "proj1"}),
        settings_case("92-settings-delete-label-missing", {
            "action": "delete_label", "key": "work", "value": "nope"}),
        settings_case("93-settings-add-mapping", {
            "action": "add_mapping", "extension": ".ts", "language": "TypeScript"}),
        settings_case("94-settings-add-mapping-duplicate", {
            "action": "add_mapping", "extension": "ts", "language": "TypeScript"}),
        settings_case("95-settings-add-mapping-empty-ext", {
            "action": "add_mapping", "extension": "", "language": "Go"}),
        settings_case("96-settings-delete-mapping-bad-id", {
            "action": "delete_mapping", "mapping_id": "x"}),
        settings_case("97-settings-delete-mapping-missing", {
            "action": "delete_mapping", "mapping_id": "99999"}),
        settings_case("98-settings-delete-mapping-other-user", {
            "action": "delete_mapping", "mapping_id": "1"}),
        settings_case("99-settings-delete-mapping-own", {
            "action": "delete_mapping", "mapping_id": "3"}),
        ("100-settings-no-auth", "POST", "/settings", noauth_body, noauth_headers, "auth"),
        settings_case("101-settings-change-password-ok", {
            "action": "change_password", "password_old": "password123",
            "password_new": "newsecret", "password_repeat": "newsecret"}),
    ]

    return cases


def run_server(side, template_db, cases):
    work = WORK
    db_path = work / f"{side}.db"
    shutil.copyfile(template_db, db_path)
    env = os.environ.copy()
    env["TZ"] = TZ
    log_path = work / f"{side}.log"
    if side == "go":
        cfg = work / "config-go.yml"
        cfg.write_text(generate_go_config(db_path))
        cmd = [str(work / "wakapi-go"), "--config", str(cfg)]
        cwd = ROOT
    else:
        cfg = work / "config-rust.yml"
        cfg.write_text(generate_rust_config(db_path))
        cmd = [str(RS / "target" / "debug" / "wakapi-rs"), "--config", str(cfg)]
        cwd = RS
    log = open(log_path, "wb")
    proc = subprocess.Popen(cmd, cwd=cwd, env=env, stdout=log, stderr=subprocess.STDOUT,
                            start_new_session=True)
    try:
        wait_ready(proc, log_path)
        results = {}
        for name, method, path, body, headers, kind in cases:
            status, raw, hdrs = request(method, path, body, headers)
            results[name] = {"status": status, "body": raw.decode("utf-8", "replace"),
                             "kind": kind, "headers": hdrs}
            if name.startswith("05-") or name.endswith("-post"):
                time.sleep(0.6)  # let Go background duration/summary invalidation settle
        return results
    finally:
        try:
            os.killpg(proc.pid, signal.SIGTERM)
        except ProcessLookupError:
            pass
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            try:
                os.killpg(proc.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            proc.wait()
        log.close()
        # wait for port release
        for _ in range(50):
            s = socket.socket()
            try:
                s.bind(("127.0.0.1", PORT))
                s.close()
                break
            except OSError:
                s.close()
                time.sleep(0.05)


def parse_rfc3339(s):
    if not isinstance(s, str):
        return None
    try:
        v = s.replace("Z", "+00:00")
        # Python 3.11 handles fractional; normalize offset
        dt = datetime.fromisoformat(v)
        return dt
    except ValueError:
        return None


def normalize_summary(obj):
    # Only from/to are compared with a clock-drift tolerance in summary_eq;
    # list contents and order are compared as-is.
    return obj


def summary_eq(go_obj, rs_obj):
    """Compare summaries; from/to timestamps may differ by <=60s (clock drift between runs)."""
    g = normalize_summary(go_obj)
    r = normalize_summary(rs_obj)
    details = []
    keys = set(g) | set(r)
    for k in sorted(keys):
        if k in ("from", "to"):
            if (k in g) != (k in r):
                details.append(f"{k}: presence mismatch")
                continue
            gt, rt = parse_rfc3339(g.get(k)), parse_rfc3339(r.get(k))
            if gt is not None and rt is not None:
                diff = abs((gt - rt).total_seconds())
                if diff > 60.0:
                    details.append(f"{k}: go={g[k]} rust={r[k]} diff={diff:.1f}s")
            elif g.get(k) != r.get(k):
                details.append(f"{k}: go={g[k]!r} rust={r.get(k)!r}")
            continue
        if g.get(k) != r.get(k):
            details.append(f"{k}: go={g.get(k)!r} rust={r.get(k)!r}")
    return (not details), details, g, r


def normalize_noise(kind, body):
    if kind == "text-noise":
        # Go encoding/json vs serde_json decoder error text differs; both indicate malformed JSON.
        low = body.lower()
        if any(s in low for s in ("invalid character", "unexpected end", "cannot unmarshal",
                                  "invalid json", "expected value", "eof while parsing",
                                  "trailing characters", "key must be a string",
                                  "expected `:`", "expected `,`")):
            return "<json-decode-error>"
    return body


DRIFT_KEYS = {"date", "cached_at"}

# Keys whose values are instants derived from "now" (range bounds). Go stores
# nanoseconds, Rust milliseconds, and the two servers are queried seconds
# apart, so values may legitimately differ by a few seconds.
# "start_date"/"end_date" are the same now-derived range bounds in the
# leaders view (Go ResolveIntervalTZ from time.Now).
TIME_KEYS = {"start", "end", "from", "to", "start_date", "end_date"}


def parse_time(s):
    if not isinstance(s, str):
        return None
    try:
        from datetime import datetime, timezone
        return datetime.fromisoformat(s.replace("Z", "+00:00"))
    except Exception:
        return None


def strip_drift(obj):
    """Remove wall-clock fields (Go time.Now) that legitimately differ between runs."""
    if isinstance(obj, dict):
        return {k: strip_drift(v) for k, v in obj.items() if k not in DRIFT_KEYS}
    if isinstance(obj, list):
        return [strip_drift(v) for v in obj]
    return obj


def time_eq(a, b, tol=60):
    """True if both parse as timestamps within `tol` seconds (relative-now drift)."""
    ta, tb = parse_time(a), parse_time(b)
    if ta is None or tb is None:
        return a == b
    return abs((ta - tb).total_seconds()) <= tol


def json_drift_eq(a, b):
    """Structural equality tolerating drift only on TIME_KEYS instant values."""
    if isinstance(a, dict) and isinstance(b, dict):
        if set(a) != set(b):
            return False
        for k in a:
            if k in TIME_KEYS and isinstance(a[k], str) and isinstance(b[k], str):
                if not time_eq(a[k], b[k]):
                    return False
            elif not json_drift_eq(a[k], b[k]):
                return False
        return True
    if isinstance(a, list) and isinstance(b, list):
        return len(a) == len(b) and all(json_drift_eq(x, y) for x, y in zip(a, b))
    return a == b


def compare(go, rs):
    rows = []
    ok = True
    for name in go:
        g, r = go[name], rs[name]
        kind = g["kind"]
        status_eq = g["status"] == r["status"]
        if kind in ("json-drift",):
            try:
                go_obj = strip_drift(json.loads(g["body"]))
                rs_obj = strip_drift(json.loads(r["body"]))
                eq = status_eq and json_drift_eq(go_obj, rs_obj)
                if eq:
                    detail = ""
                else:
                    # compact diff: first differing top-level keys
                    keys = sorted(set(go_obj) | set(rs_obj)) if isinstance(go_obj, dict) else []
                    diffs = []
                    if go_obj != rs_obj:
                        for k in keys:
                            if go_obj.get(k) != rs_obj.get(k):
                                diffs.append(f"{k}: go={json.dumps(go_obj.get(k))[:600]!r} rust={json.dumps(rs_obj.get(k))[:600]!r}")
                    detail = "; ".join(diffs) or "objects differ"
                gsum, rsum = go_obj, rs_obj
            except Exception as e:
                eq = False
                detail = f"json parse error: {e}"
                gsum, rsum = g["body"], r["body"]
        elif kind in ("json",):
            try:
                go_obj = json.loads(g["body"])
                rs_obj = json.loads(r["body"])
                eq = status_eq and go_obj == rs_obj
                detail = "" if eq else f"go={go_obj!r} rust={rs_obj!r}"
                gsum, rsum = go_obj, rs_obj
            except Exception as e:
                eq = False
                detail = f"json parse error: {e}"
                gsum, rsum = g["body"], r["body"]
        elif kind == "summary":
            try:
                go_obj = json.loads(g["body"])
                rs_obj = json.loads(r["body"])
                eqj, details, gsum, rsum = summary_eq(go_obj, rs_obj)
                eq = status_eq and eqj
                detail = "; ".join(details)
                gsum, rsum = normalize_summary(go_obj), normalize_summary(rs_obj)
            except Exception as e:
                eq = False
                detail = f"json parse error: {e}"
                gsum, rsum = g["body"], r["body"]
        elif kind == "badge":
            # SVG geometry differs (ponytail renderer); compare scaffold +
            # subject/status text contents only.
            def badge_texts(body):
                return re.findall(r"<text[^>]*>([^<]*)</text>", body)
            eq = status_eq and badge_texts(g["body"]) == badge_texts(r["body"]) \
                and '<svg xmlns="http://www.w3.org/2000/svg"' in g["body"] \
                and '<svg xmlns="http://www.w3.org/2000/svg"' in r["body"]
            detail = "" if eq else f"go={badge_texts(g['body'])!r} rust={badge_texts(r['body'])!r} gstatus={g['status']} rstatus={r['status']}"
            gsum, rsum = (g["status"], badge_texts(g["body"])), (r["status"], badge_texts(r["body"]))
        elif kind == "avatar":
            # Byte-exact avatar art differs (ponytail identicon); compare the
            # svg scaffold only: status, svg root, and the color attribute
            # shape. Headers are compared by dedicated smoke checks.
            eq = status_eq and g["body"].startswith("<svg xmlns='http://www.w3.org/2000/svg'") \
                and r["body"].startswith("<svg xmlns='http://www.w3.org/2000/svg'")
            detail = "" if eq else f"go={g['body'][:120]!r} rust={r['body'][:120]!r}"
            gsum, rsum = g["body"][:80], r["body"][:80]
        elif kind == "activity":
            # Compare status, header range text, and per-rect (title, fill)
            # in document order; byte-exact SVG layout is not required.
            def activity_parts(body):
                titles = re.findall(r"<title>([^<]*)</title>", body)
                rects = re.findall(r'<rect[^>]*/>', body)
                fills = []
                for rect in rects:
                    m = re.search(r'fill:\s*(#[0-9A-Fa-f]+)', rect) or re.search(r'fill="(#[0-9A-Fa-f]+)"', rect)
                    fills.append(m.group(1) if m else None)
                range_text = (titles[0] if titles else None)
                cell_titles = titles[1:] if len(titles) > 1 else titles
                has_image = "<image" in body
                return (range_text, cell_titles, fills, has_image)
            gp, rp = activity_parts(g["body"]), activity_parts(r["body"])
            # Range text is now-derived (resolved at two different instants);
            # compare only its shape, fills/titles/image must match exactly.
            def activity_shape(p):
                rt = p[0]
                shape_ok = (rt is None and p[1] == []) or (
                    rt is not None and " to " in rt and rt.count(", ") >= 2)
                return shape_ok
            eq = status_eq and activity_shape(gp) == activity_shape(rp) \
                and gp[1] == rp[1] and gp[2] == rp[2] and gp[3] == rp[3]
            detail = "" if eq else f"go={gp!r} rust={rp!r} gstatus={g['status']} rstatus={r['status']}"
            gsum, rsum = (g["status"], gp), (r["status"], rp)
        elif kind == "metrics":
            # Runtime + queue metrics are nondeterministic in Go (goroutine
            # count, mem stats, queue finished counters move between runs);
            # compare only the deterministic user/db rows.
            nondet = ("goroutines_total", "mem_alloc", "mem_sys", "mem_heap_sys",
                      "mem_heap_idle", "mem_heap_released", "mem_heap_inuse",
                      "mem_stack_sys", "mem_stack_inuse", "paused_total",
                      "num_gc_total", "queue_jobs_enqueued", "queue_jobs_total_finished")
            def metric_rows(body):
                rows = []
                for line in body.splitlines():
                    if line.startswith("#"):
                        continue
                    if not line.strip():
                        continue
                    name = line.split("{")[0].split(" ")[0]
                    if any(name.endswith("_" + n) or name == "wakatime_" + n for n in nondet):
                        continue
                    rows.append(line)
                return rows
            grow, rrow = metric_rows(g["body"]), metric_rows(r["body"])
            # db_total_bytes legitimately differs (separate DB files per side);
            # compare its presence, not its value.
            def scrub_db(rows):
                out = []
                for line in rows:
                    if line.startswith("wakatime_db_total_bytes"):
                        out.append("wakatime_db_total_bytes <n>")
                    else:
                        out.append(line)
                # Go sort.Sort is unstable for equal metric names, so rows
                # sharing a name may arrive in any order; sort before compare.
                return sorted(out)
            eq = status_eq and scrub_db(grow) == scrub_db(rrow) \
                and (("wakatime_db_total_bytes" in " ".join(grow)) ==
                     ("wakatime_db_total_bytes" in " ".join(rrow)))
            detail = "" if eq else f"go={scrub_db(grow)!r} rust={scrub_db(rrow)!r} gstatus={g['status']} rstatus={r['status']}"
            gsum, rsum = (g["status"], scrub_db(grow)), (r["status"], scrub_db(rrow))
        elif kind == "auth":
            # Web/API auth behaviour: status, redirect target and the ordered
            # list of Set-Cookie names + attributes. Cookie *values* are
            # normalized away (session payloads are gob vs JSON by design) and
            # so are Expires timestamps (time.Now()-derived at issuance).
            def norm_cookies(hdrs):
                out = []
                for h in hdrs.get("set_cookie") or []:
                    parts = [p.strip() for p in h.split(";")]
                    name = parts[0].split("=", 1)[0]
                    attrs = {}
                    for p in parts[1:]:
                        if not p:
                            continue
                        if "=" in p:
                            k, v = p.split("=", 1)
                            attrs[k.strip().lower()] = v.strip()
                        else:
                            attrs[p.lower()] = True
                    attrs.pop("expires", None)
                    out.append((name, attrs))
                return out
            gck = norm_cookies(g.get("headers") or {})
            rck = norm_cookies(r.get("headers") or {})
            gloc = (g.get("headers") or {}).get("location")
            rloc = (r.get("headers") or {}).get("location")
            eq = status_eq and gloc == rloc and gck == rck
            detail = "" if eq else (
                f"go status={g['status']} loc={gloc!r} cookies={gck!r} | "
                f"rust status={r['status']} loc={rloc!r} cookies={rck!r}")
            gsum, rsum = (g["status"], gloc, gck), (r["status"], rloc, rck)
        else:
            gb = normalize_noise(kind, g["body"])
            rb = normalize_noise(kind, r["body"])
            eq = status_eq and gb == rb
            detail = "" if eq else f"go status={g['status']} body={g['body']!r} | rust status={r['status']} body={r['body']!r}"
            gsum, rsum = (g["status"], gb), (r["status"], rb)
        if not eq:
            ok = False
            rows.append((name, "FAIL", detail, gsum, rsum))
        else:
            note = ""
            if kind == "text-noise" and g["body"] != r["body"]:
                note = "PASS (normalized JSON decode-error text, known-noise)"
            elif kind == "summary":
                note = "PASS"
            rows.append((name, note or "PASS", "", gsum, rsum))
    return ok, rows


def check_persisted():
    counts = {}
    for side in ("go", "rust"):
        con = sqlite3.connect(WORK / f"{side}.db")
        tables = {r[0] for r in con.execute("SELECT name FROM sqlite_master WHERE type='table'")}
        for t in ("durations", "summaries", "summary_items"):
            assert t in tables, f"{side}: missing table {t}"
        d = con.execute("SELECT COUNT(*) FROM durations").fetchone()[0]
        sm = con.execute("SELECT COUNT(*) FROM summaries").fetchone()[0]
        si = con.execute("SELECT COUNT(*) FROM summary_items").fetchone()[0]
        con.close()
        assert d > 0, f"{side}: durations table not populated"
        counts[side] = (d, sm, si)
    assert counts["go"][1] == counts["rust"][1] > 0, f"summary rows differ: {counts}"
    assert counts["go"][2] == counts["rust"][2] > 0, f"summary_items rows differ: {counts}"
    print(f"[db] persisted rows (durations, summaries, summary_items): go={counts['go']} rust={counts['rust']}")

def check_settings_db():
    """Fase 4.4: settings mutations must leave identical rows on both sides.

    Random values (generated UUIDs, password hashes) are compared by presence,
    never by value.
    """
    snapshots = {}
    for side in ("go", "rust"):
        con = sqlite3.connect(WORK / f"{side}.db")
        # Go's models.User.AfterFind maps an empty location to "Local"; Rust
        # keeps the stored "" (equivalent at every use site), so normalize it.
        users = [
            (r[0], r[1], ("Local" if r[2] == "" else r[2]), r[3], int(r[4] or 0),
             int(r[5] or 0), int(r[6] or 0), bool(r[7]), bool(r[8]))
            for r in con.execute(
                "SELECT id, email, location, start_of_week, reports_weekly, "
                "public_leaderboard, is_admin, api_key IS NOT NULL AND api_key != '', "
                "substr(password, 1, 9) = '$argon2id' FROM users ORDER BY id")
        ]
        aliases = sorted(con.execute(
            "SELECT type, user_id, key, value FROM aliases").fetchall())
        labels = sorted(con.execute(
            "SELECT user_id, project_key, label FROM project_labels").fetchall())
        mappings = sorted((
            (r[0], r[1], r[2]) for r in con.execute(
                "SELECT user_id, extension, language FROM language_mappings").fetchall()
        ))
        api_keys = sorted(con.execute(
            "SELECT user_id, read_only, label FROM api_keys").fetchall())
        con.close()
        snapshots[side] = (users, aliases, labels, mappings, api_keys)
    assert snapshots["go"] == snapshots["rust"], (
        f"settings DB differs:\n go={snapshots['go']!r}\n rust={snapshots['rust']!r}")
    print("[db] settings tables match (users, aliases, project_labels, "
          "language_mappings, api_keys)")

def main():
    WORK.mkdir(parents=True, exist_ok=True)
    build_all()
    template = WORK / "template.db"
    if template.exists():
        template.unlink()
    seed_db(template)
    cases = build_cases()
    print(f"[run] port={PORT} cases={len(cases)}")
    go = run_server("go", template, cases)
    rust = run_server("rust", template, cases)
    check_persisted()
    check_settings_db()
    ok, rows = compare(go, rust)
    (WORK / "results-go.json").write_text(json.dumps(go, indent=2))
    (WORK / "results-rust.json").write_text(json.dumps(rust, indent=2))
    print()
    for name, verdict, detail, gsum, rsum in rows:
        print(f"{verdict:8} {name}")
        if verdict == "FAIL":
            print(f"         {detail[:2000]}")
        if name.startswith(("09-", "10-", "14-", "15", "16-", "17-", "18-", "19-", "20-", "21-", "22-", "23-", "24-", "25-", "27-", "30-")):
            print(f"         GO:   {json.dumps(gsum, ensure_ascii=False)}")
            print(f"         RUST: {json.dumps(rsum, ensure_ascii=False)}")
    print()
    print("RESULT:", "ALL PASS" if ok else "MISMATCHES FOUND")
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
