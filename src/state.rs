use sea_orm::DatabaseConnection;

use crate::{
    auth::{repository::SeaOrmAuthRepository, service::AuthService},
    constants::service::ConstantService,
    portal_auth::service::PortalAuthService,
    custom_tables::{
        records::CustomTableRecordService,
        import::ImportService,
        export::ExportService,
        repository::SeaOrmCustomTableRepository,
        service::CustomTableService,
        views::CustomTableViewService,
    },
    portal_access::{repository::SeaOrmPortalAccessRepository, service::PortalAccessService},
    roles::{repository::SeaOrmRoleRepository, service::RoleService},
    users::{repository::SeaOrmUserRepository, service::UserService},
};

#[derive(Clone)]
pub struct AppState {
    pub db: DatabaseConnection,
    pub constant_service: ConstantService,
    pub auth: AuthService<SeaOrmAuthRepository>,
    pub portal_auth_service: PortalAuthService<SeaOrmAuthRepository>,
    pub user_service: UserService<SeaOrmUserRepository>,
    pub role_service: RoleService<SeaOrmRoleRepository>,
    pub portal_access_service: PortalAccessService<SeaOrmPortalAccessRepository>,
    pub custom_table_service: CustomTableService<SeaOrmCustomTableRepository>,
    pub custom_table_record_service: CustomTableRecordService<SeaOrmCustomTableRepository>,
    pub import_service: ImportService<SeaOrmCustomTableRepository>,
    pub export_service: ExportService<SeaOrmCustomTableRepository>,
    pub custom_table_view_service: CustomTableViewService<SeaOrmCustomTableRepository>,
}
