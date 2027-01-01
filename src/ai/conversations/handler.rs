use axum::{extract::{Extension, Path, Query, State}, response::{sse::{Event, KeepAlive}, Sse}, Json};
use futures_util::StreamExt;
use std::convert::Infallible;
use serde::Deserialize;
use uuid::Uuid;

use crate::{context::RequestContext, error::AppError, state::AppState};
use super::dto::{CreateConversationRequest, CreateMessageRequest, MessagePagination, UpdateConversationRequest};

#[derive(Deserialize)]
pub struct ResolveToolApprovalRequest { pub approved: bool }

#[derive(Deserialize)]
pub struct ListQuery { pub limit: Option<u64>, pub offset: Option<u64> }

pub async fn list(State(state): State<AppState>, Extension(context): Extension<RequestContext>, Query(query): Query<ListQuery>) -> Result<Json<serde_json::Value>, AppError> {
    let items = state.ai_conversation_service.list(&context, query.limit, query.offset).await?;
    Ok(Json(serde_json::to_value(items).unwrap_or_default()))
}
pub async fn create(State(state): State<AppState>, Extension(context): Extension<RequestContext>, Json(request): Json<CreateConversationRequest>) -> Result<Json<serde_json::Value>, AppError> {
    Ok(Json(serde_json::to_value(state.ai_conversation_service.create(&context, request).await?).unwrap_or_default()))
}
pub async fn get(State(state): State<AppState>, Extension(context): Extension<RequestContext>, Path(uuid): Path<Uuid>) -> Result<Json<serde_json::Value>, AppError> {
    Ok(Json(serde_json::to_value(state.ai_conversation_service.get(&context, uuid).await?).unwrap_or_default()))
}
pub async fn update(State(state): State<AppState>, Extension(context): Extension<RequestContext>, Path(uuid): Path<Uuid>, Json(request): Json<UpdateConversationRequest>) -> Result<Json<serde_json::Value>, AppError> {
    Ok(Json(serde_json::to_value(state.ai_conversation_service.update(&context, uuid, request).await?).unwrap_or_default()))
}
pub async fn delete(State(state): State<AppState>, Extension(context): Extension<RequestContext>, Path(uuid): Path<Uuid>) -> Result<axum::http::StatusCode, AppError> {
    state.ai_conversation_service.delete(&context, uuid).await?;
    Ok(axum::http::StatusCode::NO_CONTENT)
}
pub async fn list_messages(State(state): State<AppState>, Extension(context): Extension<RequestContext>, Path(uuid): Path<Uuid>, Query(query): Query<MessagePagination>) -> Result<Json<serde_json::Value>, AppError> {
    Ok(Json(serde_json::to_value(state.ai_conversation_service.messages(&context, uuid, query).await?).unwrap_or_default()))
}
pub async fn create_message(State(state): State<AppState>, Extension(context): Extension<RequestContext>, Path(uuid): Path<Uuid>, Json(request): Json<CreateMessageRequest>) -> Result<Json<serde_json::Value>, AppError> {
    Ok(Json(serde_json::to_value(state.ai_conversation_service.send_message(&context, uuid, request).await?).unwrap_or_default()))
}

pub async fn stream_message(State(state): State<AppState>, Extension(context): Extension<RequestContext>, Path(uuid): Path<Uuid>, Json(request): Json<CreateMessageRequest>) -> Sse<impl futures_util::Stream<Item = Result<Event, Infallible>>> {
    let service = state.ai_conversation_service.clone();
    let context = context.clone();
    let (sender, receiver) = tokio::sync::mpsc::unbounded_channel::<serde_json::Value>();
    tokio::spawn(async move {
        match service.send_message_stream(&context, uuid, request, sender.clone()).await {
            Ok(data) => { let _ = sender.send(serde_json::json!({"type":"done","data":data})); }
            Err(error) => { let _ = sender.send(serde_json::json!({"type":"error","message":error.to_string()})); }
        }
    });
    let stream = futures_util::stream::unfold(receiver, |mut receiver| async move { receiver.recv().await.map(|payload| (payload, receiver)) }).map(|payload| {
        let event_name = payload.get("type").and_then(serde_json::Value::as_str).unwrap_or("message");
        let data = serde_json::to_string(&payload).unwrap_or_else(|_| "{}".into());
        Ok(Event::default().event(event_name).data(data))
    });
    Sse::new(stream).keep_alive(KeepAlive::default())
}

pub async fn stream_regenerate_message(State(state): State<AppState>, Extension(context): Extension<RequestContext>, Path((uuid, message_uuid)): Path<(Uuid, Uuid)>, Json(mut request): Json<CreateMessageRequest>) -> Sse<impl futures_util::Stream<Item = Result<Event, Infallible>>> {
    request.regenerate_message_uuid = Some(message_uuid);
    let service = state.ai_conversation_service.clone();
    let context = context.clone();
    let (sender, receiver) = tokio::sync::mpsc::unbounded_channel::<serde_json::Value>();
    tokio::spawn(async move {
        match service.send_message_stream(&context, uuid, request, sender.clone()).await {
            Ok(data) => { let _ = sender.send(serde_json::json!({"type":"done","data":data})); }
            Err(error) => { let _ = sender.send(serde_json::json!({"type":"error","message":error.to_string()})); }
        }
    });
    let stream = futures_util::stream::unfold(receiver, |mut receiver| async move { receiver.recv().await.map(|payload| (payload, receiver)) }).map(|payload| {
        let event_name = payload.get("type").and_then(serde_json::Value::as_str).unwrap_or("message");
        let data = serde_json::to_string(&payload).unwrap_or_else(|_| "{}".into());
        Ok(Event::default().event(event_name).data(data))
    });
    Sse::new(stream).keep_alive(KeepAlive::default())
}

pub async fn regenerate_message(State(state): State<AppState>, Extension(context): Extension<RequestContext>, Path((uuid, message_uuid)): Path<(Uuid, Uuid)>, Json(mut request): Json<CreateMessageRequest>) -> Result<Json<serde_json::Value>, AppError> {
    request.regenerate_message_uuid = Some(message_uuid);
    Ok(Json(serde_json::to_value(state.ai_conversation_service.send_message(&context, uuid, request).await?).unwrap_or_default()))
}

pub async fn list_tool_approvals(State(state): State<AppState>, Extension(context): Extension<RequestContext>, Path(uuid): Path<Uuid>) -> Result<Json<serde_json::Value>, AppError> {
    Ok(Json(serde_json::to_value(state.ai_conversation_service.pending_tool_approvals(&context, uuid).await?).unwrap_or_default()))
}

pub async fn resolve_tool_approval(State(state): State<AppState>, Extension(context): Extension<RequestContext>, Path((uuid, approval_uuid)): Path<(Uuid, Uuid)>, Json(request): Json<ResolveToolApprovalRequest>) -> Result<Json<serde_json::Value>, AppError> {
    let resolved = state.ai_conversation_service.resolve_tool_approval(&context, uuid, approval_uuid, request.approved).await?;
    if !resolved { return Err(AppError::Validation("Cette demande d’autorisation n’est plus disponible.".into())); }
    Ok(Json(serde_json::json!({"resolved": true, "approved": request.approved})))
}

pub async fn cancel_generation(State(state): State<AppState>, Extension(context): Extension<RequestContext>, Path(uuid): Path<Uuid>) -> Result<Json<serde_json::Value>, AppError> {
    let cancelled = state.ai_conversation_service.cancel_generation(&context, uuid).await?;
    Ok(Json(serde_json::json!({"cancelled": cancelled})))
}

pub async fn list_tools() -> Json<serde_json::Value> {
    Json(serde_json::to_value(crate::ai::tools::definitions()).unwrap_or_default())
}

pub async fn list_providers(State(state): State<AppState>) -> Result<Json<Vec<String>>, AppError> {
    let mut configured = Vec::new();
    for provider_id in state.ai_provider_registry.ids() {
        if let Some(provider) = state.ai_provider_registry.get(&provider_id) {
            if let Ok(config) = provider.config().await {
                let is_configured = config.get("api_key_configured").and_then(serde_json::Value::as_bool).unwrap_or(true);
                if is_configured { configured.push(provider_id); }
            }
        }
    }
    Ok(Json(configured))
}

pub async fn list_provider_models(State(state): State<AppState>, Path(provider_id): Path<String>) -> Result<Json<serde_json::Value>, AppError> {
    let provider = state.ai_provider_registry.get(&provider_id)
        .ok_or_else(|| AppError::Validation(format!("Fournisseur IA inconnu : {provider_id}")))?;
    Ok(Json(serde_json::to_value(provider.list_models().await?).unwrap_or_default()))
}

pub async fn list_generations(State(state): State<AppState>, Extension(context): Extension<RequestContext>, Path(uuid): Path<Uuid>, Query(query): Query<ListQuery>) -> Result<Json<serde_json::Value>, AppError> {
    Ok(Json(serde_json::to_value(state.ai_conversation_service.generations(&context, uuid, query.limit).await?).unwrap_or_default()))
}
