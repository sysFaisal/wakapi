use axum::Router;
use sqlx::SqlitePool;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};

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

    let options = SqliteConnectOptions::new()
        .filename(&config.db.name)
        .create_if_missing(true)
        // WAL + busy timeout: concurrent readers with one writer (cron jobs)
        // no longer raise `database is locked` (sqlx defaults to journal
        // DELETE with busy_timeout 5s only on lock).
        .journal_mode(sqlx::sqlite::SqliteJournalMode::Wal)
        .busy_timeout(std::time::Duration::from_secs(15));

    let pool: SqlitePool = SqlitePoolOptions::new()
        .max_connections(config.db.max_conn)
        .connect_with(options)
        .await
        .expect("failed to connect to database");

    // A DB created by Go GORM already contains the full Phase 1 schema but has
    // no sqlx migration table; skip migrations so ALTER TABLE in 0002 doesn't
    // hit duplicate columns. Fresh/0001-seeded DBs still run sqlx migrations.
    let has_sqlx_migrations: bool = sqlx::query_scalar(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = '_sqlx_migrations'",
    )
    .fetch_one(&pool)
    .await
    .unwrap_or(0)
        > 0;
    let has_users_location: bool = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pragma_table_info('users') WHERE name = 'location'",
    )
    .fetch_one(&pool)
    .await
    .unwrap_or(0)
        > 0;
    if !has_sqlx_migrations && has_users_location {
        tracing::info!("detected Go GORM schema, skipping sqlx migrations");
        // Fase 2 tables are additive and GORM-compatible; ensure they exist on
        // DBs initialized from Go or from the 0001+0002 parity seed.
        sqlx::raw_sql(include_str!("../migrations/0003_durations_summaries.sql"))
            .execute(&pool)
            .await
            .expect("failed to ensure fase 2 tables");
    } else {
        sqlx::migrate!("./migrations")
            .run(&pool)
            .await
            .expect("failed to run migrations");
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
