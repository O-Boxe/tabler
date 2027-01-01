use chrono::Utc;
use sea_orm::{ActiveModelTrait, ColumnTrait, DatabaseConnection, EntityTrait, PaginatorTrait, QueryFilter, QueryOrder, QuerySelect, Set};
use uuid::Uuid;

use crate::entities::{ai_conversations, ai_messages, ai_generations, ai_tool_calls};

#[derive(Clone)]
pub struct AiConversationRepository {
    db: DatabaseConnection,
}

impl AiConversationRepository {
    pub fn new(db: DatabaseConnection) -> Self { Self { db } }

    pub async fn list(&self, user_id: i32, limit: u64, offset: u64) -> Result<Vec<ai_conversations::Model>, sea_orm::DbErr> {
        ai_conversations::Entity::find()
            .filter(ai_conversations::Column::UserId.eq(user_id))
            .filter(ai_conversations::Column::DeletedAt.is_null())
            .order_by_desc(ai_conversations::Column::UpdatedAt)
            .paginate(&self.db, limit).fetch_page(offset / limit.max(1)).await
    }

    pub async fn find(&self, user_id: i32, uuid: Uuid) -> Result<Option<ai_conversations::Model>, sea_orm::DbErr> {
        ai_conversations::Entity::find_by_id(uuid)
            .filter(ai_conversations::Column::UserId.eq(user_id))
            .filter(ai_conversations::Column::DeletedAt.is_null()).one(&self.db).await
    }

    pub async fn create(&self, user_id: i32, title: String, provider_id: Option<String>, model_id: Option<String>, system_instruction: Option<serde_json::Value>, generation_config: serde_json::Value, metadata: serde_json::Value) -> Result<ai_conversations::Model, sea_orm::DbErr> {
        let now = Utc::now().into();
        ai_conversations::ActiveModel {
            uuid: Set(Uuid::new_v4()), user_id: Set(user_id), title: Set(title), status: Set("active".into()),
            provider_id: Set(provider_id), model_id: Set(model_id), system_instruction: Set(system_instruction),
            generation_config: Set(generation_config), metadata: Set(metadata),
            created_at: Set(now), updated_at: Set(now), deleted_at: Set(None),
        }.insert(&self.db).await
    }

    pub async fn update(&self, model: ai_conversations::Model, title: Option<String>, status: Option<String>, provider_id: Option<Option<String>>, model_id: Option<Option<String>>, system_instruction: Option<Option<serde_json::Value>>, generation_config: Option<serde_json::Value>, metadata: Option<serde_json::Value>) -> Result<ai_conversations::Model, sea_orm::DbErr> {
        let mut active: ai_conversations::ActiveModel = model.into();
        if let Some(value) = title { active.title = Set(value); }
        if let Some(value) = status { active.status = Set(value); }
        if let Some(value) = provider_id { active.provider_id = Set(value); }
        if let Some(value) = model_id { active.model_id = Set(value); }
        if let Some(value) = system_instruction { active.system_instruction = Set(value); }
        if let Some(value) = generation_config { active.generation_config = Set(value); }
        if let Some(value) = metadata { active.metadata = Set(value); }
        active.updated_at = Set(Utc::now().into());
        active.update(&self.db).await
    }

    pub async fn soft_delete(&self, model: ai_conversations::Model) -> Result<(), sea_orm::DbErr> {
        let mut active: ai_conversations::ActiveModel = model.into();
        active.deleted_at = Set(Some(Utc::now().into()));
        active.updated_at = Set(Utc::now().into());
        active.update(&self.db).await?;
        Ok(())
    }

    pub async fn list_messages(&self, conversation_uuid: Uuid, before_sequence: Option<i64>, limit: u64) -> Result<Vec<ai_messages::Model>, sea_orm::DbErr> {
        let mut query = ai_messages::Entity::find().filter(ai_messages::Column::ConversationUuid.eq(conversation_uuid));
        if let Some(sequence) = before_sequence { query = query.filter(ai_messages::Column::Sequence.lt(sequence)); }
        query.order_by_desc(ai_messages::Column::Sequence).limit(limit).all(&self.db).await
    }

    pub async fn find_message(&self, conversation_uuid: Uuid, message_uuid: Uuid) -> Result<Option<ai_messages::Model>, sea_orm::DbErr> {
        ai_messages::Entity::find_by_id(message_uuid)
            .filter(ai_messages::Column::ConversationUuid.eq(conversation_uuid))
            .one(&self.db).await
    }

    pub async fn create_message(&self, conversation_uuid: Uuid, sequence: i64, role: String, content: serde_json::Value, parent_message_uuid: Option<Uuid>, provider_id: Option<String>, model_id: Option<String>, status: String, metadata: serde_json::Value) -> Result<ai_messages::Model, sea_orm::DbErr> {
        let now = Utc::now().into();
        ai_messages::ActiveModel {
            uuid: Set(Uuid::new_v4()), conversation_uuid: Set(conversation_uuid), parent_message_uuid: Set(parent_message_uuid),
            sequence: Set(sequence), role: Set(role), content: Set(content), status: Set(status),
            provider_id: Set(provider_id), model_id: Set(model_id), metadata: Set(metadata),
            created_at: Set(now), updated_at: Set(now),
        }.insert(&self.db).await
    }


    pub async fn list_generations(&self, conversation_uuid: Uuid, limit: u64) -> Result<Vec<ai_generations::Model>, sea_orm::DbErr> {
        ai_generations::Entity::find()
            .filter(ai_generations::Column::ConversationUuid.eq(conversation_uuid))
            .order_by_desc(ai_generations::Column::CreatedAt)
            .limit(limit).all(&self.db).await
    }

    pub async fn create_generation(&self, conversation_uuid: Uuid, provider_id: String, model_id: String) -> Result<ai_generations::Model, sea_orm::DbErr> {
        ai_generations::ActiveModel {
            uuid: Set(Uuid::new_v4()), conversation_uuid: Set(conversation_uuid),
            assistant_message_uuid: Set(None), provider_id: Set(provider_id), model_id: Set(model_id),
            status: Set("running".into()), input_tokens: Set(None), output_tokens: Set(None),
            total_tokens: Set(None), duration_ms: Set(None), finish_reason: Set(None),
            provider_response: Set(None), error: Set(None), created_at: Set(Utc::now().into()),
            completed_at: Set(None),
        }.insert(&self.db).await
    }

    pub async fn complete_generation(&self, model: ai_generations::Model, assistant_message_uuid: Uuid, status: String, usage: Option<crate::ai::types::AiUsage>, duration_ms: i64, finish_reason: Option<String>, provider_response: Option<serde_json::Value>, error: Option<String>) -> Result<ai_generations::Model, sea_orm::DbErr> {
        let mut active: ai_generations::ActiveModel = model.into();
        active.assistant_message_uuid = Set(Some(assistant_message_uuid));
        active.status = Set(status);
        active.input_tokens = Set(usage.as_ref().and_then(|u| u.input_tokens).and_then(|v| i64::try_from(v).ok()));
        active.output_tokens = Set(usage.as_ref().and_then(|u| u.output_tokens).and_then(|v| i64::try_from(v).ok()));
        active.total_tokens = Set(usage.as_ref().and_then(|u| u.total_tokens).and_then(|v| i64::try_from(v).ok()));
        active.duration_ms = Set(Some(duration_ms));
        active.finish_reason = Set(finish_reason);
        active.provider_response = Set(provider_response);
        active.error = Set(error);
        active.completed_at = Set(Some(Utc::now().into()));
        active.update(&self.db).await
    }


    pub async fn create_tool_call(&self, generation_uuid: Uuid, message_uuid: Uuid, call: &crate::ai::types::AiToolCall) -> Result<ai_tool_calls::Model, sea_orm::DbErr> {
        ai_tool_calls::ActiveModel {
            uuid: Set(Uuid::new_v4()), generation_uuid: Set(generation_uuid),
            message_uuid: Set(Some(message_uuid)), tool_name: Set(call.name.clone()),
            arguments: Set(call.arguments.clone()), result: Set(call.result.clone()),
            status: Set(call.status.clone()), error: Set(call.error.clone()),
            created_at: Set(Utc::now().into()), completed_at: Set(Some(Utc::now().into())),
        }.insert(&self.db).await
    }

    pub async fn update_message(&self, model: ai_messages::Model, content: serde_json::Value, status: String, metadata: serde_json::Value) -> Result<ai_messages::Model, sea_orm::DbErr> {
        let mut active: ai_messages::ActiveModel = model.into();
        active.content = Set(content);
        active.status = Set(status);
        active.metadata = Set(metadata);
        active.updated_at = Set(Utc::now().into());
        active.update(&self.db).await
    }

    pub async fn next_sequence(&self, conversation_uuid: Uuid) -> Result<i64, sea_orm::DbErr> {
        use sea_orm::QuerySelect;
        let max = ai_messages::Entity::find()
            .select_only().column_as(ai_messages::Column::Sequence.max(), "max_sequence")
            .filter(ai_messages::Column::ConversationUuid.eq(conversation_uuid))
            .into_tuple::<Option<i64>>().one(&self.db).await?;
        Ok(max.flatten().unwrap_or(0) + 1)
    }
}
