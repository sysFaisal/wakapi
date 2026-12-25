use std::collections::HashMap;
use std::path::Path;

use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct Config {
    pub quick_start: bool,
    pub server: ServerConfig,
    pub db: DbConfig,
    pub app: AppConfig,
    #[serde(default)]
    pub security: SecurityConfig,
    #[serde(default)]
    pub mail: MailConfig,
    /// Go `Config.InstanceId`: random per process, used by the WakaTime relay
    /// middleware to stop heartbeat ping-pong between linked instances.
    #[serde(skip)]
    pub instance_id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct ServerConfig {
    pub port: u16,
    pub listen_ipv4: Option<String>,
    pub listen_ipv6: Option<String>,
    pub listen_socket: Option<String>,
    pub listen_socket_mode: u32,
    pub tls_cert_path: Option<String>,
    pub tls_key_path: Option<String>,
    /// Serves the Vue frontend build from the filesystem so the frontend can
    /// be swapped without recompiling the binary. Absolute path or relative
    /// to the working directory (default `frontend/dist`).
    pub frontend_dir: String,
    pub base_path: String,
    pub public_url: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct DbConfig {
    pub name: String,
    pub dialect: String,
    pub max_conn: u32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub heartbeat_max_age: String,
    pub custom_languages: HashMap<String, String>,
    pub canonical_language_names: HashMap<String, String>,
    pub avatar_url_template: String,
    pub leaderboard_enabled: bool,
    pub leaderboard_scope: String,
    pub leaderboard_require_auth: bool,
    pub date_format: String,
    pub datetime_format: String,
    pub inactive_days: i64,
    /// Go `app.aggregation_time` (default "0 15 2 * * *"); also accepts the
    /// deprecated "HH:MM" gocron format.
    pub aggregation_time: String,
    /// Go `app.leaderboard_generation_time` (default "0 0 6 * * *,0 0 18 * * *");
    /// comma-separated list, also accepts "HH:MM".
    pub leaderboard_generation_time: String,
    /// Go `app.data_cleanup_time` (default "0 0 6 * * 0").
    pub data_cleanup_time: String,
    /// Go `app.optimize_database_time` (default "0 0 8 1 * *").
    pub optimize_database_time: String,
    /// Go `app.data_retention_months` (default -1 = keep forever).
    pub data_retention_months: i64,
    /// Go `app.data_cleanup_dry_run` (default false).
    pub data_cleanup_dry_run: bool,
    /// Go `app.max_inactive_months` (default -1 = never delete users).
    pub max_inactive_months: i64,
    /// Go `app.import_enabled` (default true).
    pub import_enabled: bool,
    /// Go `app.import_backoff_min` (default 5 minutes).
    pub import_backoff_min: i64,
    /// Go `app.import_batch_size` (default 50).
    pub import_batch_size: i64,
    /// Go `app.import_max_rate` (default 24 hours between successful imports).
    pub import_max_rate: i64,
    /// Go `app.import_hosts_whitelist` (empty = allow every host).
    pub import_hosts_whitelist: Vec<String>,
    /// Go `app.report_time_weekly` (default "0 0 18 * * 5").
    pub report_time_weekly: String,
    /// Go `app.wakatime_client_id` (empty disables WakaTime OAuth).
    pub wakatime_client_id: String,
    /// Go `app.wakatime_client_secret`.
    pub wakatime_client_secret: String,
    /// Go `app.support_contact` (optional).
    pub support_contact: String,
    /// When true, incoming heartbeats whose language remains empty/"unknown"
    /// after entity inference are accepted with 201 (no client retry) and dropped.
    pub ignore_unknown_languages: bool,
    /// Precomputed `heartbeat_max_age` in milliseconds (set by `Config::load`).
    #[serde(skip)]
    pub heartbeat_max_age_ms: i64,
}

impl AppConfig {
    /// Mirrors Go GetAggregationTimeCron: old "HH:MM" gocron format becomes
    /// "0 MM HH * * *"; anything else is padded to a secondly 6-field cron.
    pub fn aggregation_cron(&self) -> String {
        if self.aggregation_time.contains(':') {
            let parts: Vec<&str> = self.aggregation_time.split(':').collect();
            let (h, m) = (parts[0], parts[1]);
            format!("0 {m} {h} * * *")
        } else {
            pad_to_secondly(&self.aggregation_time)
        }
    }

    /// Mirrors Go GetLeaderboardGenerationTimeCron: comma-separated list of
    /// cron expressions; "HH:MM" entries (old gocron) become "0 MM HH * * *".
    pub fn leaderboard_crons(&self) -> Vec<String> {
        self.leaderboard_generation_time
            .split(',')
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(|s| {
                if s.contains(':') {
                    let parts: Vec<&str> = s.split(':').collect();
                    let (h, m) = (parts[0], parts[1]);
                    format!("0 {m} {h} * * *")
                } else {
                    pad_to_secondly(s)
                }
            })
            .collect()
    }
}

/// Mirrors Go utils.CronPadToSecondly.
fn pad_to_secondly(expr: &str) -> String {
    if expr.split(' ').count() == 6 {
        expr.to_string()
    } else {
        format!("0 {expr}")
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct SecurityConfig {
    pub expose_metrics: bool,
    /// Go `security.allow_signup` (default true).
    pub allow_signup: bool,
    /// Go `security.signup_captcha` (default false).
    pub signup_captcha: bool,
    /// Go `security.invite_codes` (default true).
    pub invite_codes: bool,
    /// Go `security.password_salt` — actually a pepper appended to the plain
    /// password before Argon2id hashing (default empty, like Go).
    pub password_salt: String,
    /// Go `security.cookie_key`, base64-encoded; derives session/auth keys.
    pub cookie_key: String,
    /// Go `security.insecure_cookies` (default false) -> `Secure` attribute.
    pub insecure_cookies: bool,
    /// Go `security.cookie_max_age` (default 172800 seconds).
    pub cookie_max_age: i64,
    /// Go `security.disable_local_auth` (default false).
    pub disable_local_auth: bool,
    /// Go `security.signup_max_rate` pattern (default "5/1h").
    pub signup_max_rate: String,
    /// Go `security.login_max_rate` pattern (default "10/1m").
    pub login_max_rate: String,
    /// Go `security.password_reset_max_rate` (default "5/1h").
    pub password_reset_max_rate: String,
    /// Go `security.disable_webauthn` (default true).
    pub disable_webauthn: bool,
    /// Go `security.oidc_allow_signup` (default true).
    pub oidc_allow_signup: bool,
    /// Go `security.oidc_insecure` (default false).
    pub oidc_insecure: bool,
    /// Go `security.oidc` providers.
    pub oidc: Vec<OidcProviderConfig>,
    /// Decoded `cookie_key` bytes, filled by [`Config::load`]. Empty for
    /// `Config::default()` until [`Config::ensure_cookie_key`] runs.
    #[serde(skip)]
    pub cookie_key_bytes: Vec<u8>,
    /// Go `security.trusted_header_auth` (default false).
    pub trusted_header_auth: bool,
    /// Go `security.trusted_header_auth_key` (default "Remote-User").
    pub trusted_header_auth_key: String,
    /// Go `security.trusted_header_auth_allow_signup` (default false).
    pub trusted_header_auth_allow_signup: bool,
    /// Go `security.trust_reverse_proxy_ips`: comma-separated CIDRs / single IPs.
    pub trust_reverse_proxy_ips: String,
    /// Parsed form of `trust_reverse_proxy_ips`, filled by [`Config::load`].
    #[serde(skip)]
    pub trust_reverse_proxy_ips_parsed: Vec<ipnet::IpNet>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct OidcProviderConfig {
    pub name: String,
    pub display_name: String,
    pub client_id: String,
    pub client_secret: String,
    pub endpoint: String,
    pub username_claim: String,
}

/// Go `mail` section configuration.
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct MailConfig {
    pub enabled: bool,
    pub provider: String,
    pub sender: String,
    /// Go `mail.skip_verify_mx_record` (default false).
    pub skip_verify_mx_record: bool,
    pub smtp: SmtpConfig,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct SmtpConfig {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: String,
    pub tls: bool,
}

impl Default for SmtpConfig {
    fn default() -> Self {
        Self {
            host: String::new(),
            port: 587,
            username: String::new(),
            password: String::new(),
            tls: true,
        }
    }
}

impl Default for MailConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            provider: "smtp".to_string(),
            sender: "Wakapi <wakapi@example.org>".to_string(),
            skip_verify_mx_record: false,
            smtp: SmtpConfig::default(),
        }
    }
}

impl Default for SecurityConfig {
    fn default() -> Self {
        Self {
            expose_metrics: false,
            allow_signup: true,
            signup_captcha: false,
            invite_codes: true,
            password_salt: String::new(),
            cookie_key: String::new(),
            insecure_cookies: false,
            cookie_max_age: 172800,
            disable_local_auth: false,
            signup_max_rate: "5/1h".to_string(),
            login_max_rate: "10/1m".to_string(),
            password_reset_max_rate: "5/1h".to_string(),
            disable_webauthn: true,
            oidc_allow_signup: true,
            oidc_insecure: false,
            oidc: Vec::new(),
            cookie_key_bytes: Vec::new(),
            trusted_header_auth: false,
            trusted_header_auth_key: "Remote-User".to_string(),
            trusted_header_auth_allow_signup: false,
            trust_reverse_proxy_ips: String::new(),
            trust_reverse_proxy_ips_parsed: Vec::new(),
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            quick_start: false,
            server: ServerConfig::default(),
            db: DbConfig::default(),
            app: AppConfig::default(),
            security: SecurityConfig::default(),
            mail: MailConfig::default(),
            instance_id: crate::utils::uuid_v4(),
        }
    }
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            port: 3000,
            listen_ipv4: Some("127.0.0.1".to_string()),
            listen_ipv6: None,
            listen_socket: None,
            listen_socket_mode: 0o666,
            tls_cert_path: None,
            tls_key_path: None,
            frontend_dir: "frontend/dist".to_string(),
            base_path: "/".to_string(),
            public_url: "http://localhost:3000".to_string(),
        }
    }
}

impl Default for DbConfig {
    fn default() -> Self {
        Self {
            name: "wakapi_db.db".to_string(),
            dialect: "sqlite3".to_string(),
            max_conn: 10,
        }
    }
}

impl Default for AppConfig {
    fn default() -> Self {
        // Defaults mirrored from Go config.default.yml (viper merges them into every config).
        let custom_languages = HashMap::from([
            ("vue".to_string(), "Vue".to_string()),
            ("jsx".to_string(), "JSX".to_string()),
            ("tsx".to_string(), "TSX".to_string()),
            ("cjs".to_string(), "JavaScript".to_string()),
            ("ipynb".to_string(), "Python".to_string()),
            ("svelte".to_string(), "Svelte".to_string()),
            ("astro".to_string(), "Astro".to_string()),
        ]);
        let canonical_language_names = HashMap::from([
            ("java".to_string(), "Java".to_string()),
            ("ini".to_string(), "INI".to_string()),
            ("xml".to_string(), "XML".to_string()),
            ("jsx".to_string(), "JSX".to_string()),
            ("tsx".to_string(), "TSX".to_string()),
            ("php".to_string(), "PHP".to_string()),
            ("yaml".to_string(), "YAML".to_string()),
            ("toml".to_string(), "TOML".to_string()),
            ("sql".to_string(), "SQL".to_string()),
            ("css".to_string(), "CSS".to_string()),
            ("scss".to_string(), "SCSS".to_string()),
            ("jsp".to_string(), "JSP".to_string()),
            ("svg".to_string(), "SVG".to_string()),
            ("csv".to_string(), "CSV".to_string()),
        ]);
        Self {
            heartbeat_max_age: "168h".to_string(),
            custom_languages,
            canonical_language_names,
            avatar_url_template: "api/avatar/{username_hash}.svg".to_string(),
            leaderboard_enabled: true,
            leaderboard_scope: "7_days".to_string(),
            leaderboard_require_auth: false,
            date_format: "Mon, 02 Jan 2006".to_string(),
            datetime_format: "Mon, 02 Jan 2006 15:04".to_string(),
            inactive_days: 7,
            aggregation_time: "0 15 2 * * *".to_string(),
            leaderboard_generation_time: "0 0 6 * * *,0 0 18 * * *".to_string(),
            data_cleanup_time: "0 0 6 * * 0".to_string(),
            optimize_database_time: "0 0 8 1 * *".to_string(),
            data_retention_months: -1,
            data_cleanup_dry_run: false,
            max_inactive_months: -1,
            import_enabled: true,
            import_backoff_min: 5,
            import_batch_size: 50,
            import_max_rate: 24,
            import_hosts_whitelist: Vec::new(),
            report_time_weekly: "0 0 18 * * 5".to_string(),
            wakatime_client_id: String::new(),
            wakatime_client_secret: String::new(),
            support_contact: String::new(),
            ignore_unknown_languages: false,
            heartbeat_max_age_ms: 168 * 3_600_000,
        }
    }
}

impl Config {
    pub fn load(path: impl AsRef<Path>) -> Result<Self, String> {
        let raw = std::fs::read_to_string(path.as_ref())
            .map_err(|e| format!("failed to read config {:?}: {}", path.as_ref(), e))?;
        let mut cfg: Config =
            serde_yaml::from_str(&raw).map_err(|e| format!("failed to parse config: {}", e))?;
        // Go config sets empty custom language targets to "unknown".
        for v in cfg.app.custom_languages.values_mut() {
            if v.is_empty() {
                *v = "unknown".to_string();
            }
        }
        if !matches!(cfg.db.dialect.as_str(), "sqlite3" | "postgres" | "mysql") {
            return Err(format!(
                "unsupported db dialect '{}': sqlite3, postgres, mysql",
                cfg.db.dialect
            ));
        }
        cfg.app.heartbeat_max_age_ms =
            crate::utils::parse_go_duration_ms(&cfg.app.heartbeat_max_age)
                .map_err(|e| format!("invalid app.heartbeat_max_age: {}", e))?;
        cfg.instance_id = crate::utils::uuid_v4();
        cfg.parse_trusted_proxy_ips();
        if cfg.security.trusted_header_auth
            && cfg.security.trust_reverse_proxy_ips_parsed.is_empty()
        {
            tracing::warn!(
                "trusted header auth is enabled but no valid trust_reverse_proxy_ips configured; disabling it"
            );
            cfg.security.trusted_header_auth = false;
        }
        cfg.ensure_cookie_key();
        if let Ok(v) = std::env::var("WAKAPI_ALLOW_SIGNUP") {
            match v.trim().to_ascii_lowercase().as_str() {
                "1" | "true" | "yes" | "on" => cfg.security.allow_signup = true,
                "0" | "false" | "no" | "off" => cfg.security.allow_signup = false,
                _ => {}
            }
        }
        Ok(cfg)
    }

    /// Mirrors Go `securityConfig.ParseTrustReverseProxyIPs`.
    pub fn parse_trusted_proxy_ips(&mut self) {
        use ipnet::IpNet;
        let mut parsed = Vec::new();
        for raw in self.security.trust_reverse_proxy_ips.split(',') {
            let raw = raw.trim();
            if raw.is_empty() {
                continue;
            }
            if let Ok(net) = raw.parse::<IpNet>() {
                parsed.push(net);
                continue;
            }
            match raw.parse::<std::net::IpAddr>() {
                Ok(ip) => {
                    let bits = if ip.is_ipv4() { 32 } else { 128 };
                    if let Ok(net) = IpNet::new(ip, bits) {
                        parsed.push(net);
                    }
                }
                Err(_) => tracing::warn!("failed to parse reverse proxy ip range: {}", raw),
            }
        }
        self.security.trust_reverse_proxy_ips_parsed = parsed;
    }

    /// Mirrors Go `config.Load` cookie key handling: base64-decode
    /// `security.cookie_key`, fall back to a random 128-bit key when it is
    /// missing or malformed, and warn when it is shorter than 32 bytes.
    pub fn ensure_cookie_key(&mut self) {
        use base64::Engine as _;
        let decoded =
            base64::engine::general_purpose::STANDARD.decode(self.security.cookie_key.trim());
        let key = match decoded {
            Ok(k) if !k.is_empty() => k,
            Ok(_) => random_key(16),
            Err(_) => {
                tracing::warn!("failed to decode cookie key, generating a random one");
                random_key(16)
            }
        };
        if key.len() < 32 {
            tracing::warn!(
                "cookie key is too short, it is recommended to use at least 32 bytes for security reasons"
            );
        }
        self.security.cookie_key_bytes = key;
    }

    /// Mirrors Go `strings.TrimSuffix(Server.BasePath, "/")` — Go trims a
    /// single trailing slash once at load time, so `"/"` becomes `""` and all
    /// route/redirect/cookie paths are built from that.
    pub fn base_path(&self) -> &str {
        let bp = self.server.base_path.as_str();
        bp.strip_suffix('/').unwrap_or(bp)
    }

    /// Cookie `Path` attribute (Go `createCookie`: empty base path -> "/").
    pub fn cookie_path(&self) -> &str {
        let bp = self.base_path();
        if bp.is_empty() { "/" } else { bp }
    }

    /// Mirrors Go helpers.PublicHostname: hostname of server.public_url,
    /// else the given fallback.
    pub fn public_hostname(&self, fallback: &str) -> String {
        let url = self.server.public_url.trim();
        if let Some(rest) = url.split("://").nth(1) {
            let host = rest
                .split(['/', '?', '#'])
                .next()
                .unwrap_or("")
                .rsplit('@')
                .next()
                .unwrap_or("");
            let host = host
                .split(':')
                .next()
                .unwrap_or("")
                .trim_matches(|c| c == '[' || c == ']');
            if !host.is_empty() {
                let bare = host.trim_start_matches('[').trim_end_matches(']');
                let bare = bare.split(']').next().unwrap_or(bare);
                if !bare.is_empty() {
                    return bare.to_string();
                }
            }
        }
        fallback.to_string()
    }

    /// Mirrors Go `securityConfig.parseRate` ("<limit>/<duration>").
    /// ponytail: malformed patterns fall back to the documented defaults.
    pub fn parse_rate(pattern: &str, default: (u32, &str)) -> (u32, std::time::Duration) {
        let (limit_raw, window_raw) = match pattern.split_once('/') {
            Some((a, b)) => (a.trim().to_string(), b.trim().to_string()),
            None => (default.0.to_string(), default.1.to_string()),
        };
        let limit = limit_raw.parse::<u32>().unwrap_or(default.0);
        let window_ms = crate::utils::parse_go_duration_ms(&window_raw)
            .ok()
            .filter(|ms| *ms > 0)
            .unwrap_or_else(|| crate::utils::parse_go_duration_ms(default.1).unwrap_or(3_600_000));
        (limit, std::time::Duration::from_millis(window_ms as u64))
    }

    pub fn signup_rate(&self) -> (u32, std::time::Duration) {
        Self::parse_rate(&self.security.signup_max_rate, (5, "1h"))
    }

    pub fn login_rate(&self) -> (u32, std::time::Duration) {
        Self::parse_rate(&self.security.login_max_rate, (10, "1m"))
    }

    pub fn password_reset_rate(&self) -> (u32, std::time::Duration) {
        Self::parse_rate(&self.security.password_reset_max_rate, (5, "1h"))
    }

    /// Returns true if `ip` matches any configured `trust_reverse_proxy_ips` CIDR/IP.
    pub fn is_trusted_proxy(&self, ip: std::net::IpAddr) -> bool {
        self.security
            .trust_reverse_proxy_ips_parsed
            .iter()
            .any(|net| net.contains(&ip))
    }

    pub fn listen_ipv6(&self) -> Option<String> {
        self.server
            .listen_ipv6
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && *s != "-")
            .map(|s| s.to_string())
    }

    pub fn listen_socket(&self) -> Option<String> {
        self.server
            .listen_socket
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && *s != "-")
            .map(|s| s.to_string())
    }

    pub fn has_tls(&self) -> bool {
        self.server
            .tls_cert_path
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty())
            && self
                .server
                .tls_key_path
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty())
    }

    /// Mirrors Go `serverConfig.GetPublicUrl` (trailing slash trimmed).
    pub fn public_url(&self) -> String {
        self.server.public_url.trim_end_matches('/').to_string()
    }

    /// Returns the configured IPv4 bind address, or `None` when explicitly disabled with `-`.
    pub fn listen_ipv4_opt(&self) -> Option<String> {
        self.server
            .listen_ipv4
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && *s != "-")
            .map(|s| s.to_string())
    }

    pub fn listen_ipv4(&self) -> String {
        self.listen_ipv4_opt()
            .unwrap_or_else(|| "127.0.0.1".to_string())
    }
}

fn random_key(len: usize) -> Vec<u8> {
    let mut buf = vec![0u8; len];
    getrandom::fill(&mut buf).expect("failed to read random bytes");
    buf
}
