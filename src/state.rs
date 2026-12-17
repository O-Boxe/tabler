use sea_orm::DatabaseConnection;

use crate::{
    auth::{repository::SeaOrmAuthRepository, service::AuthService}, custom_tables::{
        records::CustomTableRecordService,
        repository::SeaOrmCustomTableRepository,
        service::CustomTableService,
        views::CustomTableViewService,
    }, roles::{repository::SeaOrmRoleRepository, service::RoleService}, users::{repository::SeaOrmUserRepository, service::UserService},
};

#[derive(Clone)]
pub struct AppState {
    pub db: DatabaseConnection,
    pub auth: AuthService<SeaOrmAuthRepository>,
    pub user_service: UserService<SeaOrmUserRepository>,
    pub role_service: RoleService<SeaOrmRoleRepository>,
    pub custom_table_service: CustomTableService<SeaOrmCustomTableRepository>,
    pub custom_table_record_service: CustomTableRecordService<SeaOrmCustomTableRepository>,
    pub custom_table_view_service: CustomTableViewService<SeaOrmCustomTableRepository>,
}
