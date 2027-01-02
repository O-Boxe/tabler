use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(r#"
            ALTER TABLE mail_sync_states
                ADD COLUMN estimated_total BIGINT,
                ADD COLUMN current_phase VARCHAR(40) NOT NULL DEFAULT 'idle';
        "#).await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(r#"
            ALTER TABLE mail_sync_states
                DROP COLUMN IF EXISTS current_phase,
                DROP COLUMN IF EXISTS estimated_total;
        "#).await?;
        Ok(())
    }
}
