//! Shared AI tool catalogue and provider registry.
use std::{collections::HashMap, sync::Arc, time::{SystemTime, UNIX_EPOCH}};

use sea_orm::DatabaseConnection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::{oneshot, Mutex};
use uuid::Uuid;

use crate::{context::RequestContext, error::AppError};

use super::provider::AiProvider;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiToolDefinition {
    pub name: String,
    pub description: String,
    /// Standard JSON Schema (lowercase types), independent of provider API formats.
    pub parameters: Value,
}

#[derive(Debug, Clone, Serialize)]
pub struct PendingToolApproval {
    pub uuid: Uuid,
    pub conversation_uuid: Uuid,
    pub tool_name: String,
    pub arguments: Value,
    pub description: String,
    pub created_at: i64,
}

struct PendingApprovalEntry {
    user_id: i32,
    request: PendingToolApproval,
    response: oneshot::Sender<bool>,
}

/// One-shot, user-scoped approvals for sensitive AI tool executions.
/// The approval is bound to the exact tool name and arguments requested by the model.
#[derive(Default)]
pub struct ToolApprovalBroker {
    pending: Mutex<HashMap<Uuid, PendingApprovalEntry>>,
}

impl ToolApprovalBroker {
    pub async fn request(
        &self,
        user_id: i32,
        conversation_uuid: Uuid,
        tool_name: &str,
        arguments: &Value,
        events: &tokio::sync::mpsc::UnboundedSender<Value>,
    ) -> Result<bool, AppError> {
        let uuid = Uuid::new_v4();
        let (response, receiver) = oneshot::channel();
        let description = match tool_name {
            "create_record" => "Créer un enregistrement",
            "update_record" => "Modifier un enregistrement",
            "delete_record" => "Supprimer définitivement un enregistrement",
            "send_email" => "Envoyer un email",
            "reply_email" => "Répondre à un email",
            _ => "Exécuter une action sensible",
        }.to_string();
        let request = PendingToolApproval {
            uuid,
            conversation_uuid,
            tool_name: tool_name.to_string(),
            arguments: arguments.clone(),
            description,
            created_at: SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as i64,
        };
        self.pending.lock().await.insert(uuid, PendingApprovalEntry {
            user_id,
            request: request.clone(),
            response,
        });

        if events.send(json!({
            "type": "tool_approval_required",
            "approval": request,
        })).is_err() {
            self.pending.lock().await.remove(&uuid);
            return Ok(false);
        }

        // Never execute by default: no response, disconnected client or timeout means denial.
        let approved = matches!(
            tokio::time::timeout(std::time::Duration::from_secs(300), receiver).await,
            Ok(Ok(true))
        );
        self.pending.lock().await.remove(&uuid);
        Ok(approved)
    }

    pub async fn list(&self, user_id: i32, conversation_uuid: Uuid) -> Vec<PendingToolApproval> {
        self.pending.lock().await.values()
            .filter(|entry| entry.user_id == user_id && entry.request.conversation_uuid == conversation_uuid)
            .map(|entry| entry.request.clone())
            .collect()
    }

    pub async fn resolve(
        &self,
        user_id: i32,
        conversation_uuid: Uuid,
        approval_uuid: Uuid,
        approved: bool,
    ) -> bool {
        let mut pending = self.pending.lock().await;
        let Some(entry) = pending.get(&approval_uuid) else { return false; };
        if entry.user_id != user_id || entry.request.conversation_uuid != conversation_uuid {
            return false;
        }
        let entry = pending.remove(&approval_uuid).expect("approval was checked above");
        entry.response.send(approved).is_ok()
    }

    pub async fn reject_conversation(&self, conversation_uuid: Uuid) {
        let mut pending = self.pending.lock().await;
        let ids = pending.iter()
            .filter_map(|(id, entry)| (entry.request.conversation_uuid == conversation_uuid).then_some(*id))
            .collect::<Vec<_>>();
        for id in ids {
            if let Some(entry) = pending.remove(&id) {
                let _ = entry.response.send(false);
            }
        }
    }
}

#[derive(Clone)]
struct ToolApprovalContext {
    broker: Arc<ToolApprovalBroker>,
    user_id: i32,
    conversation_uuid: Uuid,
    events: tokio::sync::mpsc::UnboundedSender<Value>,
}

#[derive(Default, Clone)]
pub struct AiToolRegistry {
    approval: Option<Arc<ToolApprovalContext>>,
    mail: Option<Arc<MailToolContext>>,
}

#[derive(Clone)]
pub struct MailToolContext {
    pub mail_service: crate::mail::MailService,
    pub account_service: crate::mail::MailAccountService,
    pub search_service: crate::mail::indexing::MailSearchService,
    pub draft_service: crate::mail::drafts::MailDraftService,
}

impl AiToolRegistry {
    pub fn with_mail_services(
        mut self,
        mail_service: crate::mail::MailService,
        account_service: crate::mail::MailAccountService,
        search_service: crate::mail::indexing::MailSearchService,
        draft_service: crate::mail::drafts::MailDraftService,
    ) -> Self {
        self.mail = Some(Arc::new(MailToolContext { mail_service, account_service, search_service, draft_service }));
        self
    }

    pub fn with_approval(
        &self,
        broker: Arc<ToolApprovalBroker>,
        user_id: i32,
        conversation_uuid: Uuid,
        events: tokio::sync::mpsc::UnboundedSender<Value>,
    ) -> Self {
        Self {
            approval: Some(Arc::new(ToolApprovalContext { broker, user_id, conversation_uuid, events })),
            mail: self.mail.clone(),
        }
    }

    pub fn definitions(&self) -> Vec<AiToolDefinition> {
        super::tools::definitions()
    }

    pub async fn execute(
        &self,
        db: &DatabaseConnection,
        context: &RequestContext,
        name: &str,
        arguments: &Value,
    ) -> Result<Value, AppError> {
        if matches!(name, "create_record" | "update_record" | "delete_record" | "send_email" | "reply_email") {
            let Some(approval) = &self.approval else {
                return Err(AppError::AccessRestricted);
            };
            let approved = approval.broker.request(
                approval.user_id,
                approval.conversation_uuid,
                name,
                arguments,
                &approval.events,
            ).await?;
            if !approved {
                return Err(AppError::Validation(
                    "Action refusée ou autorisation expirée. Aucune modification n'a été effectuée.".into()
                ));
            }
        }
        super::tools::execute(db, context, name, arguments, self.mail.as_deref()).await
    }
}


#[derive(Clone, Default)]
pub struct AiProviderRegistry {
    providers: HashMap<String, Arc<dyn AiProvider>>,
}

impl AiProviderRegistry {
    pub fn register<P: AiProvider + 'static>(&mut self, provider: P) {
        self.providers.insert(provider.id().to_string(), Arc::new(provider));
    }

    pub fn get(&self, id: &str) -> Option<Arc<dyn AiProvider>> {
        self.providers.get(id).cloned()
    }

    pub fn ids(&self) -> Vec<String> {
        let mut ids = self.providers.keys().cloned().collect::<Vec<_>>();
        ids.sort();
        ids
    }
}
