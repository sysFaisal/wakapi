use axum::Router;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;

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
        .create_if_missing(true);

    let pool: SqlitePool = SqlitePoolOptions::new()
        .max_connections(config.db.max_conn)
        .connect_with(options)
        .await
        .expect("failed to connect to database");

    sqlx::migrate!("./migrations")
        .run(&pool)
        .await
        .expect("failed to run migrations");

    let state = AppState::new(config.clone(), pool);
    let app = Router::new()
        .nest("/api", api::router())
        .with_state(state);

    let host = config.listen_ipv4();
    let addr = format!("{}:{}", host, config.server.port);
    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .unwrap_or_else(|e| panic!("failed to bind {}: {}", addr, e));
    tracing::info!("listening on http://{}", addr);

    // TODO Phase 0+: IPv6, unix sockets, TLS.
    axum::serve(listener, app).await.expect("server error");
}
