use serde_json::{json, Value};
use uuid::Uuid;

use crate::{context::RequestContext, entities::{ai_conversations, ai_messages}, error::AppError};
use super::{dto::{CreateConversationRequest, CreateMessageRequest, MessagePagination, UpdateConversationRequest}, repository::AiConversationRepository};

#[derive(Clone)]
pub struct AiConversationService { repository: AiConversationRepository }

impl AiConversationService {
    pub fn new(repository: AiConversationRepository) -> Self { Self { repository } }

    fn user_id(context: &RequestContext) -> Result<i32, AppError> {
        let id = context.user_session.as_ref().map(|session| session.user.id).ok_or(AppError::AccessRestricted)?;
        i32::try_from(id).map_err(|_| AppError::AccessRestricted)
    }

    pub async fn list(&self, context: &RequestContext, limit: Option<u64>, offset: Option<u64>) -> Result<Vec<ai_conversations::Model>, AppError> {
        Ok(self.repository.list(Self::user_id(context)?, limit.unwrap_or(30).clamp(1, 100), offset.unwrap_or(0)).await?)
    }

    pub async fn get(&self, context: &RequestContext, uuid: Uuid) -> Result<ai_conversations::Model, AppError> {
        self.repository.find(Self::user_id(context)?, uuid).await?.ok_or_else(|| AppError::Validation("Discussion introuvable.".into()))
    }

    pub async fn create(&self, context: &RequestContext, request: CreateConversationRequest) -> Result<ai_conversations::Model, AppError> {
        let title = request.title.unwrap_or_else(|| "Nouvelle discussion".into()).trim().to_owned();
        if title.is_empty() { return Err(AppError::Validation("Le titre est obligatoire.".into())); }
        Ok(self.repository.create(Self::user_id(context)?, title, request.provider_id, request.model_id, request.system_instruction, request.generation_config.unwrap_or_else(|| json!({})), request.metadata.unwrap_or_else(|| json!({}))).await?)
    }

    pub async fn update(&self, context: &RequestContext, uuid: Uuid, request: UpdateConversationRequest) -> Result<ai_conversations::Model, AppError> {
        let model = self.get(context, uuid).await?;
        if let Some(status) = request.status.as_deref() {
            if !["active", "archived"].contains(&status) { return Err(AppError::Validation("Statut de discussion invalide.".into())); }
        }
        if request.title.as_deref().is_some_and(|title| title.trim().is_empty()) { return Err(AppError::Validation("Le titre est obligatoire.".into())); }
        Ok(self.repository.update(model, request.title.map(|v| v.trim().to_owned()), request.status, request.provider_id, request.model_id, request.system_instruction, request.generation_config, request.metadata).await?)
    }

    pub async fn delete(&self, context: &RequestContext, uuid: Uuid) -> Result<(), AppError> {
        let model = self.get(context, uuid).await?;
        self.repository.soft_delete(model).await?;
        Ok(())
    }

    pub async fn messages(&self, context: &RequestContext, uuid: Uuid, pagination: MessagePagination) -> Result<Vec<ai_messages::Model>, AppError> {
        self.get(context, uuid).await?;
        let mut messages = self.repository.list_messages(uuid, pagination.before_sequence, pagination.limit.unwrap_or(50).clamp(1, 100)).await?;
        messages.reverse();
        Ok(messages)
    }

    pub async fn add_message(&self, context: &RequestContext, uuid: Uuid, request: CreateMessageRequest) -> Result<ai_messages::Model, AppError> {
        let conversation = self.get(context, uuid).await?;
        let role = request.role.unwrap_or_else(|| "user".into());
        if !["user", "assistant", "system", "tool"].contains(&role.as_str()) { return Err(AppError::Validation("Rôle de message invalide.".into())); }
        if request.content.is_null() { return Err(AppError::Validation("Le contenu du message est obligatoire.".into())); }
        if let Some(parent) = request.parent_message_uuid {
            let found = self.repository.list_messages(uuid, None, 1000).await?.into_iter().any(|message| message.uuid == parent);
            if !found { return Err(AppError::Validation("Message parent introuvable dans cette discussion.".into())); }
        }
        let sequence = self.repository.next_sequence(uuid).await?;
        let message = self.repository.create_message(uuid, sequence, role, request.content, request.parent_message_uuid, request.provider_id.or(conversation.provider_id), request.model_id.or(conversation.model_id), request.status.unwrap_or_else(|| "completed".into()), request.metadata.unwrap_or_else(|| json!({}))).await?;
        // Touch conversation so the sidebar order follows recent activity.
        let _ = self.repository.update(conversation, None, None, None, None, None, None, None).await?;
        Ok(message)
    }
}
