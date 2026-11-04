pub use sea_orm_migration::prelude::*;

mod m20260908_100222_create_users;
mod m20260908_112921_add_password_hash_to_users;
mod m20260908_120927_create_sessions;
mod m20260908_141942_update_user_for_connexion_system;
mod m20261104_002005_create_table_system;
mod m20261104_010101_create_custom_table_records;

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
            Box::new(m20261104_010101_create_custom_table_records::Migration),
        ]
    }
}
