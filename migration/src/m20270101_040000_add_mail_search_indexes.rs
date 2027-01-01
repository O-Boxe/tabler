use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(r#"
            CREATE EXTENSION IF NOT EXISTS pg_trgm;

            CREATE INDEX IF NOT EXISTS idx_mail_messages_subject_trgm
                ON mail_messages USING GIN (lower(coalesce(subject, '')) gin_trgm_ops);
            CREATE INDEX IF NOT EXISTS idx_mail_messages_from_address_trgm
                ON mail_messages USING GIN (lower(coalesce(from_address, '')) gin_trgm_ops);
            CREATE INDEX IF NOT EXISTS idx_mail_messages_from_name_trgm
                ON mail_messages USING GIN (lower(coalesce(from_name, '')) gin_trgm_ops);
            CREATE INDEX IF NOT EXISTS idx_mail_participants_email_trgm
                ON mail_participants USING GIN (normalized_email gin_trgm_ops);
            CREATE INDEX IF NOT EXISTS idx_mail_participants_name_trgm
                ON mail_participants USING GIN (lower(coalesce(name, '')) gin_trgm_ops);
        "#).await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(r#"
            DROP INDEX IF EXISTS idx_mail_participants_name_trgm;
            DROP INDEX IF EXISTS idx_mail_participants_email_trgm;
            DROP INDEX IF EXISTS idx_mail_messages_from_name_trgm;
            DROP INDEX IF EXISTS idx_mail_messages_from_address_trgm;
            DROP INDEX IF EXISTS idx_mail_messages_subject_trgm;
        "#).await?;
        Ok(())
    }
}
