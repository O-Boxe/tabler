use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let db = manager.get_connection();
        db.execute_unprepared(
            "ALTER TABLE ai_conversations RENAME TO ia_conversations;
             ALTER TABLE ai_messages RENAME TO ia_messages;
             ALTER TABLE ai_generations RENAME TO ia_generations;
             ALTER TABLE ai_tool_calls RENAME TO ia_tool_calls;

             ALTER INDEX idx_ai_conversations_user_updated RENAME TO idx_ia_conversations_user_updated;
             ALTER INDEX uq_ai_messages_conversation_sequence RENAME TO uq_ia_messages_conversation_sequence;
             ALTER INDEX idx_ai_messages_conversation_created RENAME TO idx_ia_messages_conversation_created;
             ALTER INDEX idx_ai_generations_conversation_created RENAME TO idx_ia_generations_conversation_created;
             ALTER INDEX idx_ai_tool_calls_generation RENAME TO idx_ia_tool_calls_generation;

             ALTER TABLE ia_conversations RENAME CONSTRAINT fk_ai_conversations_user TO fk_ia_conversations_user;
             ALTER TABLE ia_messages RENAME CONSTRAINT fk_ai_messages_conversation TO fk_ia_messages_conversation;
             ALTER TABLE ia_messages RENAME CONSTRAINT fk_ai_messages_parent TO fk_ia_messages_parent;
             ALTER TABLE ia_generations RENAME CONSTRAINT fk_ai_generations_conversation TO fk_ia_generations_conversation;
             ALTER TABLE ia_generations RENAME CONSTRAINT fk_ai_generations_message TO fk_ia_generations_message;
             ALTER TABLE ia_tool_calls RENAME CONSTRAINT fk_ai_tool_calls_generation TO fk_ia_tool_calls_generation;
             ALTER TABLE ia_tool_calls RENAME CONSTRAINT fk_ai_tool_calls_message TO fk_ia_tool_calls_message;"
        ).await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let db = manager.get_connection();
        db.execute_unprepared(
            "ALTER TABLE ia_tool_calls RENAME CONSTRAINT fk_ia_tool_calls_message TO fk_ai_tool_calls_message;
             ALTER TABLE ia_tool_calls RENAME CONSTRAINT fk_ia_tool_calls_generation TO fk_ai_tool_calls_generation;
             ALTER TABLE ia_generations RENAME CONSTRAINT fk_ia_generations_message TO fk_ai_generations_message;
             ALTER TABLE ia_generations RENAME CONSTRAINT fk_ia_generations_conversation TO fk_ai_generations_conversation;
             ALTER TABLE ia_messages RENAME CONSTRAINT fk_ia_messages_parent TO fk_ai_messages_parent;
             ALTER TABLE ia_messages RENAME CONSTRAINT fk_ia_messages_conversation TO fk_ai_messages_conversation;
             ALTER TABLE ia_conversations RENAME CONSTRAINT fk_ia_conversations_user TO fk_ai_conversations_user;

             ALTER INDEX idx_ia_tool_calls_generation RENAME TO idx_ai_tool_calls_generation;
             ALTER INDEX idx_ia_generations_conversation_created RENAME TO idx_ai_generations_conversation_created;
             ALTER INDEX idx_ia_messages_conversation_created RENAME TO idx_ai_messages_conversation_created;
             ALTER INDEX uq_ia_messages_conversation_sequence RENAME TO uq_ai_messages_conversation_sequence;
             ALTER INDEX idx_ia_conversations_user_updated RENAME TO idx_ai_conversations_user_updated;

             ALTER TABLE ia_tool_calls RENAME TO ai_tool_calls;
             ALTER TABLE ia_generations RENAME TO ai_generations;
             ALTER TABLE ia_messages RENAME TO ai_messages;
             ALTER TABLE ia_conversations RENAME TO ai_conversations;"
        ).await?;
        Ok(())
    }
}
