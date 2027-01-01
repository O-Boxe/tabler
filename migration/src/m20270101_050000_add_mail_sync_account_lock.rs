use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(r#"
            CREATE UNIQUE INDEX IF NOT EXISTS idx_mail_sync_states_account_level
                ON mail_sync_states(account_uuid)
                WHERE folder_uuid IS NULL;
        "#).await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(r#"
            DROP INDEX IF EXISTS idx_mail_sync_states_account_level;
        "#).await?;
        Ok(())
    }
}
