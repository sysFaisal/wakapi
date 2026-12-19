use sqlx::SqlitePool;

use crate::config::Config;
use crate::repositories::heartbeat::HeartbeatRepository;
use crate::repositories::user::UserRepository;
use crate::services::heartbeat::HeartbeatService;
use crate::services::user::UserService;

#[derive(Clone)]
pub struct AppState {
    pub config: Config,
    pub pool: SqlitePool,
    pub users: UserService,
    pub heartbeats: HeartbeatService,
}

impl AppState {
    pub fn new(config: Config, pool: SqlitePool) -> Self {
        let user_repo = UserRepository::new(pool.clone());
        let heartbeat_repo = HeartbeatRepository::new(pool.clone());
        Self {
            config,
            pool,
            users: UserService::new(user_repo),
            heartbeats: HeartbeatService::new(heartbeat_repo),
        }
    }
}
