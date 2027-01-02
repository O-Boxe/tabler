use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(r#"
            ALTER TABLE mail_sync_states
                ADD COLUMN last_ping_at TIMESTAMPTZ,
                ADD COLUMN processed_count BIGINT NOT NULL DEFAULT 0,
                ADD COLUMN page_count BIGINT NOT NULL DEFAULT 0;
        "#).await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(r#"
            ALTER TABLE mail_sync_states
                DROP COLUMN IF EXISTS page_count,
                DROP COLUMN IF EXISTS processed_count,
                DROP COLUMN IF EXISTS last_ping_at;
        "#).await?;
        Ok(())
    }
}
