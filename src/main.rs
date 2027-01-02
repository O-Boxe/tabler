mod ai;
mod auth;
mod client;
mod context;
mod constants;
mod custom_tables;
mod database;
mod dashboard;
mod entities;
mod error;
mod middleware;
mod mail;
mod files;
mod integrations;
mod modules;
mod navigation;
mod portal_access;
mod portal_auth;
mod pdf;
mod routes;
mod state;
mod validation;
mod users;
mod roles;

use std::net::SocketAddr;

use axum::http::{header, HeaderName, HeaderValue, Method};
use sea_orm::Database;
use state::AppState;
use tower_http::cors::{AllowOrigin, CorsLayer};

use crate::{
    database::query_statistics::QueryStatisticsService,
    database::write_statistics::WriteStatisticsService,
    modules::{import::ModuleImportService, import_repository::SeaOrmModuleImportRepository},
    navigation::{repository::NavigationRepository, service::NavigationService},
    auth::{repository::SeaOrmAuthRepository, service::AuthService, token::TokenService},
    dashboard::{repository::DashboardRepository, services::{calculation::DashboardCalculationService, row::DashboardRowService, search::DashboardSearchService, sheet::DashboardSheetService, widget::DashboardWidgetService}},
    custom_tables::{
        records::CustomTableRecordService,
        duplicate::CustomTableDuplicateService,
        import::ImportService,
        export::ExportService,
        repository::SeaOrmCustomTableRepository,
        service::CustomTableService,
        views::CustomTableViewService,
        saved_views::CustomTableSavedViewService,
    },
    portal_access::{repository::SeaOrmPortalAccessRepository, service::PortalAccessService},
    roles::{repository::SeaOrmRoleRepository, service::RoleService},
    users::{repository::SeaOrmUserRepository, service::UserService},
};

#[tokio::main]
async fn main() {
    dotenvy::dotenv().ok();

    let database_url = std::env::var("DATABASE_URL").expect("DATABASE_URL must be set");
    let db = Database::connect(&database_url)
        .await
        .expect("Failed to connect to database");

    println!("✅ Connected to PostgreSQL");

    let query_statistics_service = QueryStatisticsService::new(db.clone());
    let write_statistics_service = WriteStatisticsService::new(db.clone());

    let user_repository = SeaOrmUserRepository::new(db.clone());
    let user_service = UserService::new(user_repository);

    let role_repository = SeaOrmRoleRepository::new(db.clone());
    let role_service = RoleService::new(role_repository);

    let custom_table_repository = SeaOrmCustomTableRepository::new(db.clone());
    let pdf_document_service = pdf::document_service::PdfDocumentService::new(
        pdf::document_repository::PdfDocumentRepository::new(db.clone()),
    );
    let pdf_projection_mapping_service = pdf::projection_mapping_service::PdfProjectionMappingService::new(
        pdf::projection_mapping_repository::PdfProjectionMappingRepository::new(db.clone()),
    );
    let module_import_repository = SeaOrmModuleImportRepository::new(db.clone());
    let navigation_service = NavigationService::new(NavigationRepository::new(db.clone()));
    let portal_access_repository = SeaOrmPortalAccessRepository::new(db.clone());
    let portal_access_service = PortalAccessService::new(portal_access_repository);
    let dashboard_repository = DashboardRepository::new(db.clone());
    let dashboard_sheet_service = DashboardSheetService::new(dashboard_repository.clone());
    let dashboard_row_service = DashboardRowService::new(dashboard_repository.clone());
    let dashboard_search_service = DashboardSearchService::new(dashboard_repository.clone());
    let dashboard_calculation_service = DashboardCalculationService::new(dashboard_repository.clone());
    let dashboard_widget_service = DashboardWidgetService::new(
        dashboard_repository.clone(),
        dashboard_search_service.clone(),
        dashboard_calculation_service.clone(),
        CustomTableRecordService::new(custom_table_repository.clone(), query_statistics_service.clone()),
    );
    let module_import_service = ModuleImportService::new(
        module_import_repository,
        CustomTableService::new(custom_table_repository.clone()),
        CustomTableRecordService::new(custom_table_repository.clone(), query_statistics_service.clone()),
        role_service.clone(),
        pdf_document_service.clone(),
        pdf_projection_mapping_service.clone(),
        navigation_service.clone(),
        portal_access_service.clone(),
        dashboard_sheet_service.clone(),
        dashboard_row_service.clone(),
        dashboard_widget_service.clone(),
        CustomTableSavedViewService::new(custom_table_repository.clone()),
    );
    let custom_table_service = CustomTableService::new(custom_table_repository.clone());
    let custom_table_record_service =
        CustomTableRecordService::new(custom_table_repository.clone(), query_statistics_service.clone());
    let import_service = ImportService::new(custom_table_repository.clone(), custom_table_record_service.clone());
    let custom_table_duplicate_service = CustomTableDuplicateService::new(custom_table_service.clone(), custom_table_record_service.clone());
    let export_service = ExportService::new(custom_table_repository.clone(), custom_table_record_service.clone());
    let custom_table_view_service =
        CustomTableViewService::new(custom_table_repository.clone());
    let custom_table_saved_view_service =
        CustomTableSavedViewService::new(custom_table_repository.clone());

    let repository = SeaOrmAuthRepository::new(db.clone());
    let jwt_secret = std::env::var("JWT_SECRET").expect("JWT_SECRET must be set");
    let token_service = TokenService::new(jwt_secret);
    let auth = AuthService::new(repository, token_service, user_service.clone(), db.clone());
    let portal_auth_service = portal_auth::service::PortalAuthService::new(auth.clone(), db.clone());

    let file_service = files::FileService::new(db.clone());

    let mail_account_service = mail::MailAccountService::new(db.clone());
    let mail_draft_service = mail::drafts::MailDraftService::new(db.clone(), mail_account_service.clone());
    let mail_oauth_service = mail::oauth::MailOAuthService::new(db.clone(), mail_account_service.clone());
    let outlook_oauth_service = mail::outlook_oauth::OutlookOAuthService::new(db.clone(), mail_account_service.clone());
    let mut mail_provider_registry = mail::MailProviderRegistry::default();
    mail_provider_registry.register(mail::GmailProvider::new(mail_account_service.clone()));
    mail_provider_registry.register(mail::ImapProvider::new(mail_account_service.clone()));
    mail_provider_registry.register(mail::OutlookProvider::new(mail_account_service.clone()));
    let mail_service = mail::MailService::new(mail_provider_registry.clone());
    let mail_index_service = mail::indexing::MailIndexService::new(db.clone());
    let mail_sync_service = mail::indexing::MailSyncService::new(db.clone(), mail_provider_registry, mail_index_service.clone());
    let mail_search_service = mail::indexing::MailSearchService::new(db.clone());

    let google_gemini_service = integrations::google_gemini::service::GoogleGeminiService::new(db.clone());
    let mut ai_provider_registry = ai::registry::AiProviderRegistry::default();
    ai_provider_registry.register(google_gemini_service.clone());

    let ai_conversation_service = ai::conversations::service::AiConversationService::new(
        ai::conversations::repository::AiConversationRepository::new(db.clone()),
        ai_provider_registry.clone(),
        mail_service.clone(),
        mail_account_service.clone(),
        mail_search_service.clone(),
        mail_draft_service.clone(),
    );

    let state = AppState {
        file_service,
        mail_service,
        mail_account_service,
        mail_draft_service,
        mail_oauth_service,
        outlook_oauth_service,
        mail_index_service,
        mail_search_service,
        mail_sync_service,
        ai_conversation_service,
        ai_provider_registry,
        google_gemini_service,
        pdf_document_service,
        pdf_projection_mapping_service,
        navigation_service,
        pdf_service: pdf::service::PdfService::new(),
        module_import_service,
        constant_service: constants::service::ConstantService::new(constants::repository::ConstantRepository::new(db.clone())),
        db,
        query_statistics_service,
        write_statistics_service,
        auth,
        portal_auth_service,
        user_service,
        custom_table_service,
        custom_table_duplicate_service,
        custom_table_record_service,
        import_service,
        export_service,
        custom_table_view_service,
        custom_table_saved_view_service,
        dashboard_sheet_service,
        dashboard_row_service,
        dashboard_search_service,
        dashboard_calculation_service,
        dashboard_widget_service,
        role_service,
        portal_access_service,
    };

    // Keep production origins explicit while allowing any localhost port in development.
    // Configure additional origins with CORS_ALLOWED_ORIGINS, separated by commas.
    let mut allowed_origins = vec![
        "http://localhost:4040".parse::<HeaderValue>().unwrap(),
        "http://127.0.0.1:4040".parse::<HeaderValue>().unwrap(),
    ];
    if let Ok(origins) = std::env::var("CORS_ALLOWED_ORIGINS") {
        allowed_origins.extend(
            origins
                .split(',')
                .filter_map(|origin| HeaderValue::from_str(origin.trim()).ok()),
        );
    }

    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::predicate(move |origin, _| {
            allowed_origins.iter().any(|allowed| allowed == origin)
                || origin.to_str().ok().is_some_and(|value| {
                    [
                        "http://localhost:",
                        "http://127.0.0.1:",
                        "https://localhost:",
                        "https://127.0.0.1:",
                    ]
                    .iter()
                    .any(|prefix| {
                        value.strip_prefix(prefix).is_some_and(|port| {
                            !port.is_empty() && port.chars().all(|character| character.is_ascii_digit())
                        })
                    })
                })
        }))
        .allow_credentials(true)
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([
            header::ACCEPT,
            header::CONTENT_TYPE,
            header::AUTHORIZATION,
            header::ORIGIN,
            HeaderName::from_static("x-portal-context"),
            HeaderName::from_static("x-requested-with"),
            HeaderName::from_static("cache-control"),
            HeaderName::from_static("last-event-id"),
            HeaderName::from_static("user-agent"),
        ]);

    let app = routes::create_routes(state.clone())
        .with_state(state)
        .layer(cors);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:3000")
        .await
        .unwrap();

    println!("🚀 Server running on http://127.0.0.1:3000");

    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await
    .unwrap();
}
