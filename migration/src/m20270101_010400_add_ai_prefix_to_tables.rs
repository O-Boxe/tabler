use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(
            "ALTER TABLE conversations RENAME TO ai_conversations;
             ALTER TABLE messages RENAME TO ai_messages;
             ALTER TABLE generations RENAME TO ai_generations;
             ALTER TABLE tool_calls RENAME TO ai_tool_calls;"
        ).await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(
            "ALTER TABLE ai_tool_calls RENAME TO tool_calls;
             ALTER TABLE ai_generations RENAME TO generations;
             ALTER TABLE ai_messages RENAME TO messages;
             ALTER TABLE ai_conversations RENAME TO conversations;"
        ).await?;
        Ok(())
    }
}
