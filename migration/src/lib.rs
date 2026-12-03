pub use sea_orm_migration::prelude::*;

mod m20260908_100222_create_users;
mod m20260908_112921_add_password_hash_to_users;
mod m20260908_120927_create_sessions;
mod m20260908_141942_update_user_for_connexion_system;
mod m20261104_002005_create_table_system;
mod m20261104_145922_hash_session_tokens;
mod m20261201_232000_add_relation_metadata_to_custom_tables;
mod m20261202_021000_add_relation_multiple_values;
mod m20261202_214300_create_custom_table_views;

pub struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![
            Box::new(m20260908_100222_create_users::Migration),
            Box::new(m20260908_112921_add_password_hash_to_users::Migration),
            Box::new(m20260908_120927_create_sessions::Migration),
            Box::new(m20260908_141942_update_user_for_connexion_system::Migration),
            Box::new(m20261104_002005_create_table_system::Migration),
            Box::new(m20261104_145922_hash_session_tokens::Migration),
            Box::new(m20261201_232000_add_relation_metadata_to_custom_tables::Migration),
            Box::new(m20261202_021000_add_relation_multiple_values::Migration),
            Box::new(m20261202_214300_create_custom_table_views::Migration),
        ]
    }
}
