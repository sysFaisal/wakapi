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

    let pool: sqlx::AnyPool = sqlx::any::AnyPoolOptions::new()
        .max_connections(config.db.max_conn)
        .connect(&wakapi_rs::db::connect_url(&config))
        .await
        .expect("failed to connect to database");

    // SQLite: enable WAL + busy timeout once the pool is up.
    if dialect == wakapi_rs::db::Dialect::Sqlite {
        wakapi_rs::db::query("PRAGMA journal_mode=WAL")
            .execute(&pool)
            .await
            .expect("failed to set WAL mode");
        wakapi_rs::db::query("PRAGMA busy_timeout=15000")
            .execute(&pool)
            .await
            .expect("failed to set busy timeout");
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

            const MIGRATIONS: [(&str, &str); 5] = [
                ("0001", include_str!("../migrations/0001_init.sql")),
                ("0002", include_str!("../migrations/0002_phase1_core.sql")),
                ("0003", include_str!("../migrations/0003_durations_summaries.sql")),
                ("0004", include_str!("../migrations/0004_diagnostics.sql")),
                ("0005", include_str!("../migrations/0005_leaderboard_items.sql")),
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

    let host = config.listen_ipv4();
    let addr = format!("{}:{}", host, config.server.port);
    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .unwrap_or_else(|e| panic!("failed to bind {}: {}", addr, e));
    tracing::info!("listening on http://{}", addr);

    // TODO Phase 0+: IPv6, unix sockets, TLS.
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .await
    .expect("server error");
}
