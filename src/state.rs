use sea_orm::DatabaseConnection;
use crate::pdf::service::PdfService;

use crate::database::query_statistics::QueryStatisticsService;
use crate::database::write_statistics::WriteStatisticsService;

use crate::modules::{import::ModuleImportService, import_repository::SeaOrmModuleImportRepository};
use crate::navigation::{repository::NavigationRepository, service::NavigationService};

use crate::{
    auth::{repository::SeaOrmAuthRepository, service::AuthService},
    dashboard::{repository::DashboardRepository, services::{calculation::DashboardCalculationService, row::DashboardRowService, search::DashboardSearchService, sheet::DashboardSheetService, widget::DashboardWidgetService}},
    constants::service::ConstantService,
    portal_auth::service::PortalAuthService,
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

#[derive(Clone)]
pub struct AppState {
    pub file_service: crate::files::FileService,
    pub mail_service: crate::mail::MailService,
    pub mail_account_service: crate::mail::MailAccountService,
    pub mail_draft_service: crate::mail::drafts::MailDraftService,
    pub mail_oauth_service: crate::mail::oauth::MailOAuthService,
    pub outlook_oauth_service: crate::mail::outlook_oauth::OutlookOAuthService,
    pub mail_index_service: crate::mail::indexing::MailIndexService,
    pub mail_search_service: crate::mail::indexing::MailSearchService,
    pub mail_sync_service: crate::mail::indexing::MailSyncService,
    pub ai_conversation_service: crate::ai::conversations::service::AiConversationService,
    pub ai_provider_registry: crate::ai::registry::AiProviderRegistry,
    pub google_gemini_service: crate::integrations::google_gemini::service::GoogleGeminiService,
    pub pdf_document_service: crate::pdf::document_service::PdfDocumentService,
    pub pdf_projection_mapping_service: crate::pdf::projection_mapping_service::PdfProjectionMappingService,
    pub pdf_service: PdfService,
    pub navigation_service: NavigationService,
    pub module_import_service: ModuleImportService<SeaOrmModuleImportRepository, SeaOrmCustomTableRepository>,
    pub db: DatabaseConnection,
    pub query_statistics_service: QueryStatisticsService,
    pub write_statistics_service: WriteStatisticsService,
    pub constant_service: ConstantService,
    pub auth: AuthService<SeaOrmAuthRepository>,
    pub portal_auth_service: PortalAuthService<SeaOrmAuthRepository>,
    pub user_service: UserService<SeaOrmUserRepository>,
    pub role_service: RoleService<SeaOrmRoleRepository>,
    pub portal_access_service: PortalAccessService<SeaOrmPortalAccessRepository>,
    pub custom_table_service: CustomTableService<SeaOrmCustomTableRepository>,
    pub custom_table_duplicate_service: CustomTableDuplicateService<SeaOrmCustomTableRepository>,
    pub custom_table_record_service: CustomTableRecordService<SeaOrmCustomTableRepository>,
    pub import_service: ImportService<SeaOrmCustomTableRepository>,
    pub export_service: ExportService<SeaOrmCustomTableRepository>,
    pub custom_table_view_service: CustomTableViewService<SeaOrmCustomTableRepository>,
    pub custom_table_saved_view_service: CustomTableSavedViewService<SeaOrmCustomTableRepository>,
    pub dashboard_sheet_service: DashboardSheetService,
    pub dashboard_row_service: DashboardRowService,
    pub dashboard_search_service: DashboardSearchService,
    pub dashboard_calculation_service: DashboardCalculationService,
    pub dashboard_widget_service: DashboardWidgetService,
}
