use axum::Router;

use wakapi_rs::config::Config;
use wakapi_rs::routes::api;
use wakapi_rs::state::AppState;

#[tokio::main]
async fn main() {
    let mut config_path = "config.yml".to_string();
    let mut print_version = false;

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--version" | "-version" => print_version = true,
            "--config" | "-config" => {
                config_path = args.next().unwrap_or_default();
            }
            _ if arg.starts_with("--config=") => {
                config_path = arg["--config=".len()..].to_string();
            }
            _ => {}
        }
    }

    if print_version {
        println!("{}", env!("CARGO_PKG_VERSION"));
        return;
    }

    tracing_subscriber::fmt::init();

    let config = match Config::load(&config_path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("failed to load config: {}", e);
            std::process::exit(1);
        }
    };

    tracing::info!("Wakapi-rs v{}", env!("CARGO_PKG_VERSION"));
    tracing::info!("starting with database dialect={}", config.db.dialect);

    // Multi-dialect pool (sqlite3 / postgres / mysql) via sqlx Any.
    let dialect = wakapi_rs::db::Dialect::from_str(&config.db.dialect)
        .unwrap_or_else(|e| panic!("{}", e));
    wakapi_rs::db::set_dialect(dialect);
    sqlx::any::install_default_drivers();

    let mut pool_opts = sqlx::any::AnyPoolOptions::new().max_connections(config.db.max_conn);
    // SQLite: apply performance and concurrency PRAGMAs on *every* connection
    // in the pool (busy_timeout, synchronous, temp_store, cache_size, mmap_size
    // are per-connection settings).
    if dialect == wakapi_rs::db::Dialect::Sqlite {
        pool_opts = pool_opts.after_connect(|conn, _meta| {
            Box::pin(async move {
                use sqlx::Executor;
                conn.execute(
                    "PRAGMA busy_timeout=15000;\
                     PRAGMA synchronous=NORMAL;\
                     PRAGMA temp_store=MEMORY;\
                     PRAGMA cache_size=-16000;\
                     PRAGMA mmap_size=0;",
                )
                .await?;
                Ok(())
            })
        });
    }

    let pool: sqlx::AnyPool = pool_opts
        .connect(&wakapi_rs::db::connect_url(&config))
        .await
        .expect("failed to connect to database");

    // journal_mode=WAL is database-level (persisted in the DB header).
    if dialect == wakapi_rs::db::Dialect::Sqlite {
        wakapi_rs::db::query("PRAGMA journal_mode=WAL")
            .execute(&pool)
            .await
            .expect("failed to set WAL mode");
    }

    match dialect {
        wakapi_rs::db::Dialect::Sqlite => {
            // Bookkeeping table: which migration versions are applied. We
            // track versions ourselves (sqlx::migrate! panics on checksum
            // drift when the SQL files are edited after a DB was migrated).
            wakapi_rs::db::query(
                "CREATE TABLE IF NOT EXISTS _wakapi_migrations \
                 (version TEXT PRIMARY KEY, applied_at INTEGER)",
            )
            .execute(&pool)
            .await
            .expect("failed to create migration table");
            // Versions recorded by the old sqlx runner count as applied.
            if let Err(e) = wakapi_rs::db::query(
                "INSERT OR IGNORE INTO _wakapi_migrations SELECT version, 0 FROM _sqlx_migrations",
            )
            .execute(&pool)
            .await
            {
                tracing::warn!("could not import sqlx migrations: {e}");
            }

            // A DB created by Go GORM already contains the Phase 1 schema;
            // our 0001/0002 CREATE/ALTER would fail, so mark them applied.
            let has_users_location: bool = wakapi_rs::db::query_scalar(
                "SELECT COUNT(*) FROM pragma_table_info('users') WHERE name = 'location'",
            )
            .fetch_one(&pool)
            .await
            .unwrap_or(0)
                > 0;
            let has_sqlx_migrations: bool = wakapi_rs::db::query_scalar(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='_sqlx_migrations'",
            )
            .fetch_one(&pool)
            .await
            .unwrap_or(0)
                > 0;
            if has_users_location && !has_sqlx_migrations {
                tracing::info!("detected Go GORM schema, marking fase 1-2 migrations applied");
                for v in ["0001", "0002"] {
                    wakapi_rs::db::query("INSERT OR IGNORE INTO _wakapi_migrations VALUES (?, 0)")
                        .bind(v)
                        .execute(&pool)
                        .await
                        .expect("failed to record migration");
                }
            }

            const MIGRATIONS: [(&str, &str); 6] = [
                ("0001", include_str!("../migrations/0001_init.sql")),
                ("0002", include_str!("../migrations/0002_phase1_core.sql")),
                ("0003", include_str!("../migrations/0003_durations_summaries.sql")),
                ("0004", include_str!("../migrations/0004_diagnostics.sql")),
                ("0005", include_str!("../migrations/0005_leaderboard_items.sql")),
                ("0006", include_str!("../migrations/0006_webauthn_credentials.sql")),
            ];
            for (version, sql) in MIGRATIONS {
                let applied: i64 = wakapi_rs::db::query_scalar(
                    "SELECT COUNT(*) FROM _wakapi_migrations WHERE version = ?",
                )
                .bind(version)
                .fetch_one(&pool)
                .await
                .unwrap_or(0);
                if applied > 0 {
                    continue;
                }
                sqlx::raw_sql(sql)
                    .execute(&pool)
                    .await
                    .unwrap_or_else(|e| panic!("migration {version} failed: {e}"));
                wakapi_rs::db::query("INSERT INTO _wakapi_migrations VALUES (?, ?)")
                    .bind(version)
                    .bind(chrono::Utc::now().timestamp())
                    .execute(&pool)
                    .await
                    .expect("failed to record migration");
                tracing::info!("applied migration {version}");
            }
            ensure_sqlite_compat_columns(&pool).await;
        }
        wakapi_rs::db::Dialect::Postgres | wakapi_rs::db::Dialect::Mysql => {
            // Full idempotent schema DDL per dialect.
            let ddl = match dialect {
                wakapi_rs::db::Dialect::Postgres => {
                    include_str!("../migrations/any/postgres_schema.sql")
                }
                _ => include_str!("../migrations/any/mysql_schema.sql"),
            };
            sqlx::raw_sql(ddl)
                .execute(&pool)
                .await
                .expect("failed to run dialect schema DDL");
        }
    }

    let state = AppState::new(config.clone(), pool);
    if !config.quick_start {
        // Fase 6: schedule daily aggregation, leaderboard generation, data
        // cleanup and vacuum via cron; run one aggregation pass shortly
        // after startup so fresh installs have summaries.
        wakapi_rs::services::scheduler::schedule(state.clone()).await;
        let agg_state = state.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
            if let Err(e) = agg_state.aggregation.aggregate_summaries().await {
                tracing::error!("startup aggregation failed: {}", e);
            }
        });
    }
    // ponytail: Axum 0.8 nest does not match the bare "/api" prefix (empty
    // remainder), which Go's chi mount handles as "/". Merge a prefixed copy
    // of just the root route; upgrade if more bare-prefix routes appear.
    // The cookie layer must be registered after every route (axum applies
    // `Router::layer` to the routes present at call time) and before
    // `with_state`, so `WebUser`/`AuthUser` see the `Principal` extension.
    let app = Router::new()
        .nest("/api", api::router())
        .route(
            "/api/",
            axum::routing::get(wakapi_rs::routes::api::root::get),
        )
        .merge(wakapi_rs::routes::web::router())
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            wakapi_rs::middlewares::cookie_auth::cookie_auth_middleware,
        ))
        .with_state(state);

    // Serve concurrently over every enabled listener: Unix socket, IPv4, and IPv6
    // (with optional TLS via rustls on TCP listeners).
    let tls_acceptor = if config.has_tls() {
        let cert_path = config.server.tls_cert_path.as_deref().unwrap().trim();
        let key_path = config.server.tls_key_path.as_deref().unwrap().trim();
        Some(
            load_tls_acceptor(cert_path, key_path)
                .unwrap_or_else(|e| panic!("failed to load TLS cert/key: {}", e)),
        )
    } else {
        None
    };

    let mut servers = tokio::task::JoinSet::new();

    if let Some(socket_path) = config.listen_socket() {
        #[cfg(unix)]
        {
            let _ = std::fs::remove_file(&socket_path);
            let listener = tokio::net::UnixListener::bind(&socket_path)
                .unwrap_or_else(|e| panic!("failed to bind unix socket {}: {}", socket_path, e));
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(
                &socket_path,
                std::fs::Permissions::from_mode(config.server.listen_socket_mode),
            );
            tracing::info!("listening on unix://{}", socket_path);
            let app_clone = app.clone();
            servers.spawn(async move {
                axum::serve(listener, app_clone)
                    .await
                    .expect("unix socket server error");
            });
        }
        #[cfg(not(unix))]
        {
            tracing::warn!("unix socket {} ignored on non-unix platform", socket_path);
        }
    }

    let mut tcp_addrs = Vec::new();
    if let Some(v4) = config.listen_ipv4_opt() {
        tcp_addrs.push(format!("{}:{}", v4, config.server.port));
    }
    if let Some(v6) = config.listen_ipv6() {
        tcp_addrs.push(format!("[{}]:{}", v6, config.server.port));
    }
    if tcp_addrs.is_empty() && servers.is_empty() {
        tcp_addrs.push(format!("127.0.0.1:{}", config.server.port));
    }

    for addr in tcp_addrs {
        let listener = tokio::net::TcpListener::bind(&addr)
            .await
            .unwrap_or_else(|e| panic!("failed to bind {}: {}", addr, e));
        let app_clone = app.clone();
        if let Some(acceptor) = tls_acceptor.clone() {
            tracing::info!("listening on https://{}", addr);
            servers.spawn(async move {
                serve_tls(listener, acceptor, app_clone).await;
            });
        } else {
            tracing::info!("listening on http://{}", addr);
            servers.spawn(async move {
                axum::serve(
                    listener,
                    app_clone.into_make_service_with_connect_info::<std::net::SocketAddr>(),
                )
                .await
                .expect("server error");
            });
        }
    }

    while let Some(res) = servers.join_next().await {
        if let Err(e) = res {
            tracing::error!("server task exited with error: {}", e);
        }
    }
}

async fn ensure_sqlite_compat_columns(pool: &sqlx::AnyPool) {
    let checks: &[(&str, &str, &str)] = &[
        ("users", "wakatime_access_token", "TEXT"),
        ("users", "wakatime_refresh_token", "TEXT"),
        ("heartbeats", "cursorpos", "INTEGER"),
        ("heartbeats", "ai_prompt_length", "INTEGER"),
        ("heartbeats", "ai_cached_input_tokens", "INTEGER"),
        ("webauthn_credentials", "credential_id", "TEXT"),
        ("webauthn_credentials", "sign_count", "INTEGER NOT NULL DEFAULT 0"),
        ("webauthn_credentials", "aaguid", "TEXT DEFAULT ''"),
    ];
    for (table, col, col_def) in checks {
        let sql_check = format!("SELECT COUNT(*) FROM pragma_table_info('{table}') WHERE name = '{col}'");
        let exists: i64 = wakapi_rs::db::query_scalar(sql_check)
            .fetch_one(pool)
            .await
            .unwrap_or(0);
        if exists == 0 {
            let alter = format!("ALTER TABLE {table} ADD COLUMN {col} {col_def}");
            if let Err(e) = wakapi_rs::db::query(alter).execute(pool).await {
                tracing::warn!("failed adding compat column {table}.{col}: {e}");
            } else {
                tracing::info!("added compat column {table}.{col}");
            }
        }
    }
    // Copy legacy Go GORM column names only when rows actually need copying,
    // avoiding full-table UPDATE scans on every restart.
    for (legacy, modern) in [("cursor_pos", "cursorpos"), ("a_iprompt_length", "ai_prompt_length")] {
        let has_legacy: i64 = wakapi_rs::db::query_scalar(format!(
            "SELECT COUNT(*) FROM pragma_table_info('heartbeats') WHERE name = '{legacy}'"
        ))
        .fetch_one(pool)
        .await
        .unwrap_or(0);
        if has_legacy > 0 {
            let needs_copy: i64 = wakapi_rs::db::query_scalar(format!(
                "SELECT EXISTS(SELECT 1 FROM heartbeats WHERE {modern} IS NULL AND {legacy} IS NOT NULL LIMIT 1)"
            ))
            .fetch_one(pool)
            .await
            .unwrap_or(0);
            if needs_copy > 0 {
                let _ = wakapi_rs::db::query(format!(
                    "UPDATE heartbeats SET {modern} = {legacy} WHERE {modern} IS NULL AND {legacy} IS NOT NULL"
                ))
                .execute(pool)
                .await;
            }
        }
    }
    let _ = wakapi_rs::db::query(
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_webauthn_cred_id ON webauthn_credentials(credential_id)",
    )
    .execute(pool)
    .await;
}

fn load_tls_acceptor(
    cert_path: &str,
    key_path: &str,
) -> Result<tokio_rustls::TlsAcceptor, String> {
    use rustls_pki_types::pem::PemObject;
    use rustls_pki_types::{CertificateDer, PrivateKeyDer};
    let cert_bytes = std::fs::read(cert_path).map_err(|e| format!("read cert: {e}"))?;
    let key_bytes = std::fs::read(key_path).map_err(|e| format!("read key: {e}"))?;
    let certs: Vec<CertificateDer<'static>> = CertificateDer::pem_slice_iter(&cert_bytes)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("parse cert pem: {e}"))?;
    let key: PrivateKeyDer<'static> =
        PrivateKeyDer::from_pem_slice(&key_bytes).map_err(|e| format!("parse key pem: {e}"))?;
    #[allow(deprecated)]
    let provider = rustls::crypto::ring::default_provider();
    let cfg = rustls::ServerConfig::builder_with_provider(std::sync::Arc::new(provider))
    .with_safe_default_protocol_versions()
    .map_err(|e| e.to_string())?
    .with_no_client_auth()
    .with_single_cert(certs, key)
    .map_err(|e| format!("tls server config: {e}"))?;
    Ok(tokio_rustls::TlsAcceptor::from(std::sync::Arc::new(cfg)))
}

async fn serve_tls(
    listener: tokio::net::TcpListener,
    acceptor: tokio_rustls::TlsAcceptor,
    app: Router,
) {
    use axum::extract::connect_info::ConnectInfo;
    use hyper::body::Incoming;
    use hyper_util::rt::{TokioExecutor, TokioIo};
    use tower::Service;

    loop {
        let Ok((stream, remote_addr)) = listener.accept().await else {
            continue;
        };
        let acceptor = acceptor.clone();
        let app = app.clone();
        tokio::spawn(async move {
            let Ok(tls_stream) = acceptor.accept(stream).await else {
                return;
            };
            let io = TokioIo::new(tls_stream);
            let service = hyper::service::service_fn(move |mut req: hyper::Request<Incoming>| {
                let mut app = app.clone();
                req.extensions_mut().insert(ConnectInfo(remote_addr));
                async move { app.call(req).await }
            });
            let _ = hyper_util::server::conn::auto::Builder::new(TokioExecutor::new())
                .serve_connection_with_upgrades(io, service)
                .await;
        });
    }
}
