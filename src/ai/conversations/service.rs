use serde_json::{json, Value};
use std::{collections::HashMap, sync::{Arc, Mutex}, time::Instant};
use tokio::sync::watch;
use crate::ai::{provider::AiProvider, registry::{AiProviderRegistry, AiToolRegistry, ToolApprovalBroker}, types::{AiMessage, AiRequest}};
use uuid::Uuid;

use crate::{context::RequestContext, entities::{ai_conversations, ai_messages}, error::AppError};
use super::{dto::{CreateConversationRequest, CreateMessageRequest, MessagePagination, UpdateConversationRequest}, repository::AiConversationRepository};

struct ActiveGenerationGuard { active_generations: Arc<Mutex<HashMap<Uuid, watch::Sender<bool>>>>, conversation_uuid: Uuid }
impl Drop for ActiveGenerationGuard {
    fn drop(&mut self) { if let Ok(mut active) = self.active_generations.lock() { active.remove(&self.conversation_uuid); } }
}

#[derive(Clone)]
pub struct AiConversationService { repository: AiConversationRepository, providers: AiProviderRegistry, tools: AiToolRegistry, approval_broker: Arc<ToolApprovalBroker>, active_generations: Arc<Mutex<HashMap<Uuid, watch::Sender<bool>>>> }

impl AiConversationService {
    pub fn new(repository: AiConversationRepository, providers: AiProviderRegistry, mail_service: crate::mail::MailService, mail_account_service: crate::mail::MailAccountService, mail_search_service: crate::mail::indexing::MailSearchService, mail_draft_service: crate::mail::drafts::MailDraftService) -> Self { Self { repository, providers, tools: AiToolRegistry::default().with_mail_services(mail_service, mail_account_service, mail_search_service, mail_draft_service), approval_broker: Arc::new(ToolApprovalBroker::default()), active_generations: Arc::new(Mutex::new(HashMap::new())) } }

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
        self.approval_broker.reject_conversation(uuid).await;
        if let Ok(active) = self.active_generations.lock() {
            if let Some(token) = active.get(&uuid) { token.send_replace(true); }
        }
        self.repository.soft_delete(model).await?;
        Ok(())
    }

    pub async fn generations(&self, context: &RequestContext, uuid: Uuid, limit: Option<u64>) -> Result<Vec<crate::entities::ai_generations::Model>, AppError> {
        self.get(context, uuid).await?;
        Ok(self.repository.list_generations(uuid, limit.unwrap_or(30).clamp(1, 100)).await?)
    }

    pub async fn pending_tool_approvals(&self, context: &RequestContext, uuid: Uuid) -> Result<Vec<crate::ai::registry::PendingToolApproval>, AppError> {
        self.get(context, uuid).await?;
        Ok(self.approval_broker.list(Self::user_id(context)?, uuid).await)
    }

    pub async fn resolve_tool_approval(&self, context: &RequestContext, uuid: Uuid, approval_uuid: Uuid, approved: bool) -> Result<bool, AppError> {
        self.get(context, uuid).await?;
        Ok(self.approval_broker.resolve(Self::user_id(context)?, uuid, approval_uuid, approved).await)
    }

    pub async fn cancel_generation(&self, context: &RequestContext, uuid: Uuid) -> Result<bool, AppError> {
        self.get(context, uuid).await?;
        self.approval_broker.reject_conversation(uuid).await;
        let active = self.active_generations.lock().map_err(|_| AppError::Validation("État d’annulation indisponible.".into()))?;
        if let Some(token) = active.get(&uuid) { token.send_replace(true); Ok(true) } else { Ok(false) }
    }

    pub async fn messages(&self, context: &RequestContext, uuid: Uuid, pagination: MessagePagination) -> Result<Vec<ai_messages::Model>, AppError> {
        self.get(context, uuid).await?;
        let mut messages = self.repository.list_messages(uuid, pagination.before_sequence, pagination.limit.unwrap_or(50).clamp(1, 100)).await?;
        messages.reverse();
        Ok(messages)
    }


    pub async fn send_message(&self, context: &RequestContext, uuid: Uuid, request: CreateMessageRequest) -> Result<Value, AppError> {
        self.send_message_inner(context, uuid, request, None).await
    }

    pub async fn send_message_stream(&self, context: &RequestContext, uuid: Uuid, request: CreateMessageRequest, sender: tokio::sync::mpsc::UnboundedSender<Value>) -> Result<Value, AppError> {
        self.send_message_inner(context, uuid, request, Some(sender)).await
    }

    async fn send_message_inner(&self, context: &RequestContext, uuid: Uuid, request: CreateMessageRequest, stream: Option<tokio::sync::mpsc::UnboundedSender<Value>>) -> Result<Value, AppError> {
        let conversation = self.get(context, uuid).await?;
        if request.role.as_deref().is_some_and(|role| role != "user") {
            return Err(AppError::Validation("Seuls les messages utilisateur peuvent démarrer une génération.".into()));
        }
        if request.content.is_null() {
            return Err(AppError::Validation("Le contenu du message est obligatoire.".into()));
        }

        let provider_id = request.provider_id.or(conversation.provider_id.clone())
            .ok_or_else(|| AppError::Validation("Aucun fournisseur IA sélectionné pour cette discussion.".into()))?;
        let model_id = request.model_id.or(conversation.model_id.clone())
            .ok_or_else(|| AppError::Validation("Aucun modèle IA sélectionné pour cette discussion.".into()))?;
        let provider = self.providers.get(&provider_id)
            .ok_or_else(|| AppError::Validation(format!("Fournisseur IA indisponible : {provider_id}")))?;
        let mut cancellation_receiver = {
            let mut active = self.active_generations.lock().map_err(|_| AppError::Validation("État d’annulation indisponible.".into()))?;
            if active.contains_key(&uuid) { return Err(AppError::Validation("Une génération est déjà en cours dans cette discussion.".into())); }
            let (cancellation_sender, cancellation_receiver) = watch::channel(false);
            active.insert(uuid, cancellation_sender);
            cancellation_receiver
        };
        let generation_guard = ActiveGenerationGuard { active_generations: self.active_generations.clone(), conversation_uuid: uuid };

        let (user_message, history_cutoff) = if let Some(target_uuid) = request.regenerate_message_uuid {
            let target = self.repository.find_message(uuid, target_uuid).await?.ok_or_else(|| AppError::Validation("Message à régénérer introuvable.".into()))?;
            if target.role != "assistant" { return Err(AppError::Validation("Seul un message assistant peut être régénéré.".into())); }
            let parent_uuid = target.parent_message_uuid.ok_or_else(|| AppError::Validation("Le message assistant n’a pas de message utilisateur parent.".into()))?;
            let parent = self.repository.find_message(uuid, parent_uuid).await?.ok_or_else(|| AppError::Validation("Message utilisateur d’origine introuvable.".into()))?;
            if parent.role != "user" { return Err(AppError::Validation("Le message parent doit être un message utilisateur.".into())); }
            (parent.clone(), Some(parent.sequence))
        } else {
            let user_sequence = self.repository.next_sequence(uuid).await?;
            let user_message = self.repository.create_message(uuid, user_sequence, "user".into(), request.content, request.parent_message_uuid, Some(provider_id.clone()), Some(model_id.clone()), "completed".into(), request.metadata.unwrap_or_else(|| json!({}))).await?;
            (user_message, None)
        };
        let mut history = self.repository.list_messages(uuid, None, 1000).await?;
        if let Some(cutoff) = history_cutoff { history.retain(|message| message.sequence <= cutoff); }
        history.sort_by_key(|message| message.sequence);
        let messages = history.into_iter().map(|message| AiMessage {
            role: message.role,
            content: message.content,
        }).collect::<Vec<_>>();

        let assistant_sequence = self.repository.next_sequence(uuid).await?;
        let assistant_message = self.repository.create_message(
            uuid, assistant_sequence, "assistant".into(), json!({"parts":[]}),
            Some(user_message.uuid), Some(provider_id.clone()), Some(model_id.clone()),
            "pending".into(), json!({}),
        ).await?;
        let generation = self.repository.create_generation(uuid, provider_id.clone(), model_id.clone()).await?;

        let generation_uuid = generation.uuid;
        let started = Instant::now();
        let system_instruction = {
            let citation_rules = "When referring to a Tabler table or record, add an inline citation immediately after its name using exactly [[tabler:table:TABLE_UUID|Table name]] or [[tabler:record:TABLE_UUID:RECORD_ID|Record name]]. list_records and get_record return table_uuid at the top level of their result; use that exact table_uuid together with the record numeric id returned in the record data to build every record citation. The table_uuid argument you supplied to a tool call is also authoritative, but prefer the table_uuid echoed in its result. Never use a record id or record UUID alone as the table UUID, and never guess or invent identifiers. Use only identifiers explicitly present in tool arguments or results in this conversation. If both the table UUID and record id are not available, do not add a record citation.\n\nMarkdown tables are fully supported, including rows containing Tabler citations. A vertical bar inside a citation is part of the citation syntax, not a table-column separator. You may use Markdown tables when they improve readability; do not avoid tables merely because citations are present. Keep each citation marker intact exactly as specified.";
            let instruction = conversation.system_instruction.clone().unwrap_or(Value::Null);
            let instruction = match instruction {
                Value::String(mut text) => {
                    if !text.is_empty() {
                        text.push_str("\\n\\n");
                    }
                    text.push_str(citation_rules);
                    Value::String(text)
                }
                Value::Object(mut object) => {
                    let parts = object.entry("parts").or_insert_with(|| json!([]));
                    if let Some(parts) = parts.as_array_mut() {
                        parts.push(json!({"text": citation_rules}));
                    } else {
                        *parts = json!([{"text": citation_rules}]);
                    }
                    Value::Object(object)
                }
                Value::Null => json!({"parts":[{"text":citation_rules}]}),
                other => json!({"parts":[{"text":other.to_string()},{"text":citation_rules}]}),
            };
            Some(instruction)
        };
        let request = AiRequest {
            model: Some(model_id.clone()),
            messages,
            system_instruction,
            generation_config: Some(conversation.generation_config.clone()),
            provider_options: json!({}),
        };

        let tools = if let Some(events) = stream.clone() {
            self.tools.with_approval(self.approval_broker.clone(), Self::user_id(context)?, uuid, events)
        } else {
            self.tools.clone()
        };
        let mut on_event = |event: Value| { if let Some(sender) = &stream { let _ = sender.send(event); } };
        on_event(json!({"type":"status","phase":"starting"}));
        let generation_result = tokio::select! { result = provider.generate_stream(request, context, &tools, &mut on_event) => Some(result), _ = cancellation_receiver.changed() => None };
        drop(generation_guard);
        match generation_result {
            Some(Ok(response)) => {
                let response_content = response.messages.last()
                    .map(|message| message.content.clone())
                    .unwrap_or_else(|| json!({"parts":[]}));
                let resolved_model = response.model.clone().unwrap_or_else(|| model_id.clone());
                self.repository.update_message(assistant_message.clone(), response_content.clone(), "completed".into(), json!({"tool_calls":response.tool_calls.clone(),"reasoning":response.provider_response.get("reasoning").cloned(),"generation":{"uuid":generation_uuid,"provider_id":provider_id,"model_id":resolved_model.clone(),"usage":response.usage.clone(),"duration_ms":started.elapsed().as_millis(),"finish_reason":response.finish_reason.clone()}})).await?;
                for call in &response.tool_calls {
                    self.repository.create_tool_call(generation_uuid, assistant_message.uuid, call).await?;
                }
                self.repository.complete_generation(
                    generation, assistant_message.uuid, "completed".into(), response.usage.clone(),
                    started.elapsed().as_millis().min(i64::MAX as u128) as i64,
                    response.finish_reason.clone(), Some(response.provider_response.clone()), None,
                ).await?;
                // Keep the conversation model as default only when it was not set yet.
                if conversation.provider_id.is_none() || conversation.model_id.is_none() {
                    self.repository.update(
                        conversation.clone(), None, None,
                        if conversation.provider_id.is_none() { Some(Some(provider_id.clone())) } else { None },
                        if conversation.model_id.is_none() { Some(Some(model_id.clone())) } else { None },
                        None, None, None,
                    ).await?;
                } else {
                    self.repository.update(conversation, None, None, None, None, None, None, None).await?;
                }
                Ok(json!({
                    "user_message": user_message,
                    "assistant_message": {
                        "uuid": assistant_message.uuid,
                        "conversation_uuid": assistant_message.conversation_uuid,
                        "sequence": assistant_message.sequence,
                        "role": assistant_message.role,
                        "content": response_content,
                        "status": "completed",
                        "provider_id": provider_id,
                        "model_id": resolved_model.clone(),
                        "created_at": assistant_message.created_at,
                    },
                    "generation": {
                        "uuid": generation_uuid,
                        "status": "completed",
                        "usage": response.usage,
                        "duration_ms": started.elapsed().as_millis(),
                        "finish_reason": response.finish_reason,
                        "model": resolved_model,
                        "tool_calls": response.tool_calls,
                    }
                }))
            }
            Some(Err(error)) => {
                let message = error.to_string();
                self.repository.update_message(
                    assistant_message.clone(), json!({"error": message.clone()}), "failed".into(), json!({"error":message.clone()})
                ).await?;
                self.repository.complete_generation(
                    generation.clone(), assistant_message.uuid, "failed".into(), None,
                    started.elapsed().as_millis().min(i64::MAX as u128) as i64,
                    None, None, Some(message),
                ).await?;
                self.repository.update(conversation, None, None, None, None, None, None, None).await?;
                Err(error)
            }
            None => {
                let message = "Génération annulée par l’utilisateur.".to_string();
                self.repository.update_message(assistant_message.clone(), json!({"error": message.clone()}), "cancelled".into(), json!({"error":message.clone()})).await?;
                self.repository.complete_generation(generation, assistant_message.uuid, "cancelled".into(), None, started.elapsed().as_millis().min(i64::MAX as u128) as i64, Some("CANCELLED".into()), None, Some(message.clone())).await?;
                self.repository.update(conversation, None, None, None, None, None, None, None).await?;
                Ok(json!({"assistant_message": {"uuid": assistant_message.uuid, "status": "cancelled", "content": {"error": message}}, "generation": {"uuid": generation_uuid, "status": "cancelled"}}))
            }
        }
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
        let message = self.repository.create_message(uuid, sequence, role, request.content, request.parent_message_uuid, request.provider_id.or(conversation.provider_id.clone()), request.model_id.or(conversation.model_id.clone()), request.status.unwrap_or_else(|| "completed".into()), request.metadata.unwrap_or_else(|| json!({}))).await?;
        // Touch conversation so the sidebar order follows recent activity.
        let _ = self.repository.update(conversation, None, None, None, None, None, None, None).await?;
        Ok(message)
    }
}
