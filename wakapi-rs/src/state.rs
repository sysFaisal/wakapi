use sqlx::SqlitePool;

use crate::config::Config;
use crate::repositories::alias::AliasRepository;
use crate::repositories::heartbeat::HeartbeatRepository;
use crate::repositories::key_value::KeyValueRepository;
use crate::repositories::language_mapping::LanguageMappingRepository;
use crate::repositories::project_label::ProjectLabelRepository;
use crate::repositories::user::UserRepository;
use crate::services::alias::AliasService;
use crate::services::heartbeat::HeartbeatService;
use crate::services::key_value::KeyValueService;
use crate::services::language_mapping::LanguageMappingService;
use crate::services::project_label::ProjectLabelService;
use crate::services::user::UserService;

#[derive(Clone)]
pub struct AppState {
    pub config: Config,
    pub pool: SqlitePool,
    pub users: UserService,
    pub heartbeats: HeartbeatService,
    pub aliases: AliasService,
    pub language_mappings: LanguageMappingService,
    pub key_values: KeyValueService,
    pub project_labels: ProjectLabelService,
}

impl AppState {
    pub fn new(config: Config, pool: SqlitePool) -> Self {
        let user_repo = UserRepository::new(pool.clone());
        let heartbeat_repo = HeartbeatRepository::new(pool.clone());
        let alias_repo = AliasRepository::new(pool.clone());
        let language_mapping_repo = LanguageMappingRepository::new(pool.clone());
        let key_value_repo = KeyValueRepository::new(pool.clone());
        let project_label_repo = ProjectLabelRepository::new(pool.clone());
        let custom_languages = config.app.custom_languages.clone();
        Self {
            config,
            pool,
            users: UserService::new(user_repo),
            heartbeats: HeartbeatService::new(heartbeat_repo),
            aliases: AliasService::new(alias_repo),
            language_mappings: LanguageMappingService::new(
                language_mapping_repo,
                custom_languages,
            ),
            key_values: KeyValueService::new(key_value_repo),
            project_labels: ProjectLabelService::new(project_label_repo),
        }
    }
}
