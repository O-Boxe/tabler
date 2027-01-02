use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(r#"
            ALTER TABLE mail_messages
                ADD COLUMN content_indexed BOOLEAN NOT NULL DEFAULT FALSE;
            ALTER TABLE mail_sync_states
                ADD COLUMN metadata_processed_count BIGINT NOT NULL DEFAULT 0,
                ADD COLUMN content_processed_count BIGINT NOT NULL DEFAULT 0;
            CREATE INDEX IF NOT EXISTS idx_mail_messages_pending_content
                ON mail_messages (account_uuid, received_at)
                WHERE content_indexed = FALSE;
        "#).await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(r#"
            DROP INDEX IF EXISTS idx_mail_messages_pending_content;
            ALTER TABLE mail_sync_states
                DROP COLUMN IF EXISTS content_processed_count,
                DROP COLUMN IF EXISTS metadata_processed_count;
            ALTER TABLE mail_messages
                DROP COLUMN IF EXISTS content_indexed;
        "#).await?;
        Ok(())
    }
}
