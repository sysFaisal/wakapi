use sqlx::AnyPool;

use crate::config::Config;
use crate::repositories::alias::AliasRepository;
use crate::repositories::api_key::ApiKeyRepository;
use crate::repositories::diagnostics::DiagnosticsRepository;
use crate::repositories::duration::DurationRepository;
use crate::repositories::heartbeat::HeartbeatRepository;
use crate::repositories::key_value::KeyValueRepository;
use crate::repositories::language_mapping::LanguageMappingRepository;
use crate::repositories::leaderboard::LeaderboardRepository;
use crate::repositories::metrics::MetricsRepository;
use crate::repositories::project_label::ProjectLabelRepository;
use crate::repositories::summary::SummaryRepository;
use crate::repositories::user::UserRepository;
use crate::repositories::webauthn::WebAuthnRepository;
use crate::services::aggregation::AggregationService;
use crate::services::alias::AliasService;
use crate::services::api_key::ApiKeyService;
use crate::services::diagnostics::DiagnosticsService;
use crate::services::duration::DurationService;
use crate::services::heartbeat::HeartbeatService;
use crate::services::key_value::KeyValueService;
use crate::services::language_mapping::LanguageMappingService;
use crate::services::leaderboard::LeaderboardService;
use crate::services::mail::MailService;
use crate::services::metrics::MetricsService;
use crate::services::project_label::ProjectLabelService;
use crate::services::relay::RelayService;
use crate::services::summary::SummaryService;
use crate::services::user::UserService;
use crate::utils::rate_limit::RateLimiter;

#[derive(Clone)]
pub struct AppState {
    pub config: Config,
    pub pool: AnyPool,
    pub users: UserService,
    pub heartbeats: HeartbeatService,
    pub aliases: AliasService,
    pub api_keys: ApiKeyService,
    pub language_mappings: LanguageMappingService,
    pub key_values: KeyValueService,
    pub project_labels: ProjectLabelService,
    pub durations: DurationService,
    pub summaries: SummaryService,
    pub aggregation: AggregationService,
    pub diagnostics: DiagnosticsService,
    pub leaderboards: LeaderboardService,
    pub mail: MailService,
    pub metrics: MetricsService,
    pub relay: RelayService,
    pub webauthn: WebAuthnRepository,
    pub rate_limiter: RateLimiter,
}

impl AppState {
    /// Mirrors Go helpers.PublicHostname with the badge default label.
    pub fn public_hostname(&self) -> String {
        self.config.public_hostname("wakapi")
    }

    pub fn new(config: Config, pool: AnyPool) -> Self {
        let user_repo = UserRepository::new(pool.clone());
        let heartbeat_repo = HeartbeatRepository::new(pool.clone());
        let alias_repo = AliasRepository::new(pool.clone());
        let api_key_repo = ApiKeyRepository::new(pool.clone());
        let language_mapping_repo = LanguageMappingRepository::new(pool.clone());
        let key_value_repo = KeyValueRepository::new(pool.clone());
        let project_label_repo = ProjectLabelRepository::new(pool.clone());
        let duration_repo = DurationRepository::new(pool.clone());
        let summary_repo = SummaryRepository::new(pool.clone());
        let diagnostics_repo = DiagnosticsRepository::new(pool.clone());
        let leaderboard_repo = LeaderboardRepository::new(pool.clone());
        let metrics_repo = MetricsRepository::new(pool.clone());
        let webauthn_repo = WebAuthnRepository::new(pool.clone());
        let custom_languages = config.app.custom_languages.clone();

        let user_service = UserService::new(user_repo);
        let language_mappings =
            LanguageMappingService::new(language_mapping_repo, custom_languages);
        let durations = DurationService::new(
            duration_repo,
            heartbeat_repo.clone(),
            language_mappings.clone(),
        );
        let summaries = SummaryService::new(summary_repo, durations.clone());
        let aggregation = AggregationService::new(
            user_service.clone(),
            summaries.clone(),
            durations.clone(),
            heartbeat_repo.clone(),
        );
        let _ = &aggregation;
        Self {
            config: config.clone(),
            pool,
            users: user_service.clone(),
            heartbeats: HeartbeatService::new(heartbeat_repo.clone()),
            aliases: AliasService::new(alias_repo),
            api_keys: ApiKeyService::new(api_key_repo),
            language_mappings,
            key_values: KeyValueService::new(key_value_repo),
            project_labels: ProjectLabelService::new(project_label_repo),
            durations: durations.clone(),
            summaries: summaries.clone(),
            aggregation: AggregationService::new(
                user_service.clone(),
                summaries.clone(),
                durations.clone(),
                heartbeat_repo.clone(),
            ),
            diagnostics: DiagnosticsService::new(diagnostics_repo),
            leaderboards: LeaderboardService::new(
                leaderboard_repo,
                user_service.clone(),
                summaries.clone(),
                config.app.leaderboard_scope.clone(),
            ),
            mail: MailService::new(&config),
            metrics: MetricsService::new(metrics_repo),
            relay: RelayService::new(),
            webauthn: webauthn_repo,
            rate_limiter: RateLimiter::new(),
        }
    }
}
