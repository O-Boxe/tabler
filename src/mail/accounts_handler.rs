use axum::{
    extract::{Extension, Path, Query, State},
    http::StatusCode,
    Json,
};
use serde::Deserialize;
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};
use serde_json::Value;
use uuid::Uuid;

use crate::{context::RequestContext, error::AppError, state::AppState};
use super::{accounts::{CreateMailAccount, MailAccountSummary}, types::{MailAddress, MailAttachment, MailMessage, MailMessageQuery}};
use crate::entities::{mail_attachments, mail_messages, mail_participants};

#[derive(Debug, Deserialize)]
pub struct UpdateMailCredentialsRequest {
    pub credentials: Value,
}

pub async fn list_accounts(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
) -> Result<Json<Vec<MailAccountSummary>>, AppError> {
    Ok(Json(state.mail_account_service.list(&context).await?))
}

pub async fn get_account(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Path(uuid): Path<Uuid>,
) -> Result<Json<MailAccountSummary>, AppError> {
    Ok(Json(state.mail_account_service.get(uuid, &context).await?))
}

pub async fn create_account(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Json(payload): Json<CreateMailAccount>,
) -> Result<(StatusCode, Json<MailAccountSummary>), AppError> {
    Ok((StatusCode::CREATED, Json(state.mail_account_service.create(payload, &context).await?)))
}

pub async fn update_credentials(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Path(uuid): Path<Uuid>,
    Json(payload): Json<UpdateMailCredentialsRequest>,
) -> Result<Json<MailAccountSummary>, AppError> {
    Ok(Json(state.mail_account_service.update_credentials(uuid, payload.credentials, &context).await?))
}

pub async fn delete_account(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Path(uuid): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    state.mail_account_service.delete(uuid, &context).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn list_providers(
    State(state): State<AppState>,
) -> Json<Vec<crate::mail::MailProviderInfo>> {
    Json(state.mail_service.providers())
}

pub async fn test_account(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Path(uuid): Path<Uuid>,
) -> Result<Json<crate::mail::MailConnectionTest>, AppError> {
    let account = state.mail_account_service.get(uuid, &context).await?;
    let account_ref = crate::mail::MailAccountRef {
        uuid: account.uuid,
        provider_id: account.provider_id,
    };
    Ok(Json(state.mail_service.test_connection(&account_ref, &context).await?))
}

pub async fn list_account_folders(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Path(uuid): Path<Uuid>,
) -> Result<Json<Vec<crate::mail::MailFolder>>, AppError> {
    let account = state.mail_account_service.get(uuid, &context).await?;
    let account_ref = crate::mail::MailAccountRef {
        uuid: account.uuid,
        provider_id: account.provider_id,
    };
    Ok(Json(state.mail_service.folders(&account_ref, &context).await?))
}

pub async fn sync_account(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Path(uuid): Path<Uuid>,
) -> Result<Json<serde_json::Value>, AppError> {
    let report = state.mail_sync_service.sync_account(uuid, &context, 100, 10).await?;
    Ok(Json(serde_json::json!({
        "account_uuid": report.account_uuid,
        "pages": report.pages,
        "indexed": report.indexed,
        "inserted": report.inserted,
        "updated": report.updated,
        "has_more": report.has_more,
        "next_cursor": report.next_cursor,
    })))
}


/// Lists/searches messages from the local PostgreSQL index. Account ownership is
/// checked before any indexed data is returned.
pub async fn list_account_messages(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Path(uuid): Path<Uuid>,
    Query(query): Query<MailMessageQuery>,
) -> Result<Json<crate::mail::MailMessagePage>, AppError> {
    state.mail_account_service.get(uuid, &context).await?;
    let page = state.mail_search_service.search(uuid, query).await?;
    Ok(Json(page))
}


/// Returns a complete message from the local index, scoped to the owned account.
pub async fn get_account_message(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Path((account_uuid, message_id)): Path<(Uuid, String)>,
) -> Result<Json<MailMessage>, AppError> {
    state.mail_account_service.get(account_uuid, &context).await?;

    let row = mail_messages::Entity::find()
        .filter(mail_messages::Column::AccountUuid.eq(account_uuid))
        .filter(mail_messages::Column::ProviderMessageId.eq(message_id))
        .one(&state.db)
        .await?
        .ok_or(AppError::RecordRestricted)?;

    let participants = mail_participants::Entity::find()
        .filter(mail_participants::Column::MessageUuid.eq(row.uuid))
        .all(&state.db)
        .await?;
    let mut to = Vec::new();
    let mut cc = Vec::new();
    let mut bcc = Vec::new();
    let mut reply_to = Vec::new();
    for participant in participants {
        let address = MailAddress { name: participant.name, email: participant.email };
        match participant.role.as_str() {
            "to" => to.push(address),
            "cc" => cc.push(address),
            "bcc" => bcc.push(address),
            "reply_to" => reply_to.push(address),
            _ => {}
        }
    }

    let attachment_rows = mail_attachments::Entity::find()
        .filter(mail_attachments::Column::MessageUuid.eq(row.uuid))
        .all(&state.db)
        .await?;
    let attachments = attachment_rows.into_iter().map(|attachment| MailAttachment {
        id: attachment.provider_attachment_id.unwrap_or_else(|| attachment.uuid.to_string()),
        filename: attachment.filename,
        content_type: attachment.mime_type,
        size: attachment.size_bytes.and_then(|value| u64::try_from(value).ok()),
        is_inline: attachment.is_inline,
        content_id: attachment.content_id,
    }).collect();

    let summary = crate::mail::MailMessageSummary {
        id: row.provider_message_id,
        thread_id: row.provider_thread_id,
        folder_id: None,
        subject: row.subject,
        from: row.from_address.map(|email| MailAddress { name: row.from_name, email }),
        to,
        received_at: row.received_at.as_ref().map(|date| date.to_rfc3339()),
        snippet: row.snippet,
        is_read: row.is_read,
        has_attachments: row.has_attachments,
    };

    Ok(Json(MailMessage {
        summary,
        cc,
        bcc,
        reply_to,
        body_text: row.body_text,
        body_html: row.body_html,
        headers: Some(row.headers),
        attachments,
    }))
}
