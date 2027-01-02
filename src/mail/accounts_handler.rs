use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use std::collections::HashSet;
use chrono::DateTime;
use serde::{Deserialize, Serialize};
use axum::{
    extract::{Extension, Path, Query, State},
    http::{header, HeaderValue, StatusCode},
    body::Body,
    response::Response,
    Json,
};
use sea_orm::{ActiveModelTrait, ActiveValue::Set, ColumnTrait, EntityTrait, QueryFilter, TransactionTrait};
use serde_json::Value;
use uuid::Uuid;

use crate::{context::RequestContext, error::AppError, state::AppState};
use super::{accounts::{CreateMailAccount, MailAccountSummary}, types::{MailAddress, MailAttachment, MailMessage, MailMessageQuery, MailMessageSummary, MailSendRequest, MailSendResult}};
use crate::entities::{mail_attachments, mail_folders, mail_message_folders, mail_messages, mail_participants};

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
) -> Result<(StatusCode, Json<crate::mail::indexing::sync::MailSyncStatus>), AppError> {
    let status = state.mail_sync_service.start_sync(uuid, &context).await?;
    Ok((StatusCode::ACCEPTED, Json(status)))
}

pub async fn get_sync_status(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Path(uuid): Path<Uuid>,
) -> Result<Json<crate::mail::indexing::sync::MailSyncStatus>, AppError> {
    Ok(Json(state.mail_sync_service.get_status(uuid, &context).await?))
}


#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct HybridSearchCursor {
    local_next: Option<String>,
    provider_next: Option<String>,
    local_done: bool,
    provider_done: bool,
    provider_started: bool,
    emitted_ids: Vec<String>,
    buffered: Vec<MailMessageSummary>,
}

/// Hybrid search cursor stores both source cursors and unconsumed results.
/// This prevents losing items when the two independently sorted result streams
/// are merged into one page.
fn decode_hybrid_cursor(value: &str) -> Result<HybridSearchCursor, AppError> {
    let encoded = value.strip_prefix("hybrid:")
        .ok_or_else(|| AppError::Validation("Invalid hybrid mail search cursor.".into()))?;
    let bytes = URL_SAFE_NO_PAD.decode(encoded)
        .map_err(|_| AppError::Validation("Invalid hybrid mail search cursor.".into()))?;
    serde_json::from_slice(&bytes)
        .map_err(|_| AppError::Validation("Invalid hybrid mail search cursor.".into()))
}

fn encode_hybrid_cursor(cursor: &HybridSearchCursor) -> Result<String, AppError> {
    let bytes = serde_json::to_vec(cursor)
        .map_err(|error| AppError::Integration(format!("Could not encode mail search cursor: {error}")))?;
    Ok(format!("hybrid:{}", URL_SAFE_NO_PAD.encode(bytes)))
}

fn message_sort_timestamp(message: &MailMessageSummary) -> i64 {
    message.received_at.as_deref()
        .and_then(|value| DateTime::parse_from_rfc3339(value).ok())
        .map(|date| date.timestamp_millis())
        .unwrap_or(0)
}

/// Searches the local index and, for actual search queries, the provider's native
/// search. Results are deduplicated and merged with a lossless composite cursor.
pub async fn list_account_messages(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Path(uuid): Path<Uuid>,
    Query(mut query): Query<MailMessageQuery>,
) -> Result<Json<crate::mail::MailMessagePage>, AppError> {
    let account = state.mail_account_service.get(uuid, &context).await?;
    let account_ref = mail_account_ref(account);

    // Native providers are the source of truth for listing and search. Avoid
    // merging stale/partial local index rows into their results.
    if state.mail_service.index_strategy(&account_ref)? == crate::mail::provider::MailIndexStrategy::Native {
        query.limit = Some(query.limit.unwrap_or(30).clamp(1, 100));
        if let Some(token) = query.page_token.take() {
            query.page_token = Some(token.strip_prefix("gmail:").unwrap_or(&token).to_owned());
        }
        let page = match state.mail_service.search_provider(&account_ref, query.clone(), &context).await? {
            Some(page) => page,
            None => state.mail_service.messages(&account_ref, query, &context).await?,
        };
        return Ok(Json(page));
    }

    let limit = query.limit.unwrap_or(30).clamp(1, 100) as usize;
    let use_provider_search = query.search.as_ref().is_some_and(|v| !v.trim().is_empty())
        || query.from.as_ref().is_some_and(|v| !v.trim().is_empty())
        || query.to.as_ref().is_some_and(|v| !v.trim().is_empty())
        || query.participant.as_ref().is_some_and(|v| !v.trim().is_empty())
        || query.after.is_some() || query.before.is_some();

    let mut cursor = match query.page_token.take() {
        Some(token) => decode_hybrid_cursor(&token)?,
        None => HybridSearchCursor::default(),
    };

    // Refill each source only when its previous page has been consumed. Each
    // fetched page is buffered in the composite cursor if the other source sorts
    // ahead of it, so pagination never skips remote or local messages.
    let local_page = if cursor.buffered.len() < limit && !cursor.local_done {
        let mut local_query = query.clone();
        local_query.limit = Some(limit as u16);
        local_query.page_token = cursor.local_next.take();
        Some(state.mail_search_service.search(uuid, local_query).await?)
    } else { None };

    if let Some(page) = local_page {
        cursor.local_done = page.next_page_token.is_none();
        cursor.local_next = page.next_page_token;
        cursor.buffered.extend(page.items);
    }

    if use_provider_search && !cursor.provider_done && (!cursor.provider_started || cursor.buffered.len() < limit) {
        let mut provider_query = query.clone();
        provider_query.limit = Some(limit as u16);
        provider_query.page_token = cursor.provider_next.take().map(|token| token.strip_prefix("gmail:").unwrap_or(&token).to_owned());
        cursor.provider_started = true;
        if let Some(page) = state.mail_service.search_provider(&account_ref, provider_query, &context).await? {
            cursor.provider_done = page.next_page_token.is_none();
            cursor.provider_next = page.next_page_token;
            cursor.buffered.extend(page.items);
        } else {
            cursor.provider_next = None;
            cursor.provider_done = true;
        }
    }

    // A native provider may be unavailable; local results remain usable.
    let mut seen = cursor.emitted_ids.iter().cloned().collect::<HashSet<_>>();
    cursor.buffered.retain(|item| seen.insert(item.id.clone()));
    cursor.buffered.sort_by(|a, b| {
        message_sort_timestamp(b).cmp(&message_sort_timestamp(a))
            .then_with(|| b.id.cmp(&a.id))
    });

    let items = cursor.buffered.drain(..cursor.buffered.len().min(limit)).collect::<Vec<_>>();
    cursor.emitted_ids.extend(items.iter().map(|item| item.id.clone()));
    let has_more = !cursor.buffered.is_empty()
        || !cursor.local_done
        || (use_provider_search && !cursor.provider_done);
    let next_page_token = if has_more {
        Some(encode_hybrid_cursor(&cursor)?)
    } else { None };

    Ok(Json(crate::mail::MailMessagePage {
        items,
        next_page_token,
        total_estimate: None,
    }))
}


/// Returns a complete message from the local index, scoped to the owned account.
pub async fn get_account_message(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Path((account_uuid, message_id)): Path<(Uuid, String)>,
) -> Result<Json<MailMessage>, AppError> {
    let account = state.mail_account_service.get(account_uuid, &context).await?;
    let account_ref = mail_account_ref(account);
    if state.mail_service.index_strategy(&account_ref)? == crate::mail::provider::MailIndexStrategy::Native {
        return Ok(Json(state.mail_service.message(&account_ref, &message_id, &context).await?));
    }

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
        is_starred: row.is_starred,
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


/// Returns every message in a provider conversation, ordered by the provider.
pub async fn get_account_thread(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Path((account_uuid, thread_id)): Path<(Uuid, String)>,
) -> Result<Json<Vec<MailMessage>>, AppError> {
    let account = state.mail_account_service.get(account_uuid, &context).await?;
    let account_ref = mail_account_ref(account);
    if state.mail_service.index_strategy(&account_ref)? != crate::mail::provider::MailIndexStrategy::Native {
        return Err(AppError::Integration("Conversation retrieval is currently available for Gmail and Outlook accounts.".into()));
    }
    Ok(Json(state.mail_service.thread(&account_ref, &thread_id, &context).await?))
}

#[derive(Debug, Deserialize)]
pub struct SetMailMessageFlagRequest {
    pub value: bool,
}

#[derive(Debug, Deserialize)]
pub struct MoveMailMessageRequest {
    pub folder_id: String,
}

async fn owned_message(
    state: &AppState,
    account_uuid: Uuid,
    message_id: &str,
    context: &RequestContext,
) -> Result<mail_messages::Model, AppError> {
    state.mail_account_service.get(account_uuid, context).await?;
    mail_messages::Entity::find()
        .filter(mail_messages::Column::AccountUuid.eq(account_uuid))
        .filter(mail_messages::Column::ProviderMessageId.eq(message_id))
        .one(&state.db)
        .await?
        .ok_or(AppError::RecordRestricted)
}

fn mail_account_ref(account: MailAccountSummary) -> crate::mail::MailAccountRef {
    crate::mail::MailAccountRef { uuid: account.uuid, provider_id: account.provider_id }
}

pub async fn set_account_message_read(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Path((account_uuid, message_id)): Path<(Uuid, String)>,
    Json(payload): Json<SetMailMessageFlagRequest>,
) -> Result<StatusCode, AppError> {
    let account = state.mail_account_service.get(account_uuid, &context).await?;
    let account_ref = mail_account_ref(account);
    let native = state.mail_service.index_strategy(&account_ref)? == crate::mail::provider::MailIndexStrategy::Native;
    let row = if native { None } else { Some(owned_message(&state, account_uuid, &message_id, &context).await?) };
    state.mail_service.set_read(&account_ref, &message_id, payload.value, &context).await?;
    if let Some(row) = row {
        let mut active: mail_messages::ActiveModel = row.into();
        active.is_read = Set(payload.value);
        active.updated_at = Set(chrono::Utc::now().fixed_offset());
        active.update(&state.db).await?;
    }
    Ok(StatusCode::NO_CONTENT)
}

pub async fn set_account_message_starred(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Path((account_uuid, message_id)): Path<(Uuid, String)>,
    Json(payload): Json<SetMailMessageFlagRequest>,
) -> Result<StatusCode, AppError> {
    let account = state.mail_account_service.get(account_uuid, &context).await?;
    let account_ref = mail_account_ref(account);
    let native = state.mail_service.index_strategy(&account_ref)? == crate::mail::provider::MailIndexStrategy::Native;
    let row = if native { None } else { Some(owned_message(&state, account_uuid, &message_id, &context).await?) };
    state.mail_service.set_starred(&account_ref, &message_id, payload.value, &context).await?;
    if let Some(row) = row {
        let mut active: mail_messages::ActiveModel = row.into();
        active.is_starred = Set(payload.value);
        active.updated_at = Set(chrono::Utc::now().fixed_offset());
        active.update(&state.db).await?;
    }
    Ok(StatusCode::NO_CONTENT)
}

pub async fn move_account_message(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Path((account_uuid, message_id)): Path<(Uuid, String)>,
    Json(payload): Json<MoveMailMessageRequest>,
) -> Result<StatusCode, AppError> {
    let account = state.mail_account_service.get(account_uuid, &context).await?;
    let account_ref = mail_account_ref(account);
    let native = state.mail_service.index_strategy(&account_ref)? == crate::mail::provider::MailIndexStrategy::Native;
    let row = if native { None } else { Some(owned_message(&state, account_uuid, &message_id, &context).await?) };
    let destination = if native { None } else {
        Some(mail_folders::Entity::find()
            .filter(mail_folders::Column::AccountUuid.eq(account_uuid))
            .filter(mail_folders::Column::ProviderFolderId.eq(payload.folder_id.clone()))
            .one(&state.db).await?
            .ok_or(AppError::RecordRestricted)?)
    };
    state.mail_service.move_message(&account_ref, &message_id, &payload.folder_id, &context).await?;
    let (Some(row), Some(destination)) = (row, destination) else {
        return Ok(StatusCode::NO_CONTENT);
    };

    let txn = state.db.begin().await?;
    mail_message_folders::Entity::delete_many()
        .filter(mail_message_folders::Column::MessageUuid.eq(row.uuid))
        .exec(&txn).await?;
    mail_message_folders::ActiveModel {
        message_uuid: Set(row.uuid),
        folder_uuid: Set(destination.uuid),
    }.insert(&txn).await?;
    txn.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn trash_account_message(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Path((account_uuid, message_id)): Path<(Uuid, String)>,
) -> Result<StatusCode, AppError> {
    let account = state.mail_account_service.get(account_uuid, &context).await?;
    let account_ref = mail_account_ref(account);
    let native = state.mail_service.index_strategy(&account_ref)? == crate::mail::provider::MailIndexStrategy::Native;
    let row = if native { None } else { Some(owned_message(&state, account_uuid, &message_id, &context).await?) };
    state.mail_service.delete_message(&account_ref, &message_id, &context).await?;
    let Some(row) = row else {
        return Ok(StatusCode::NO_CONTENT);
    };

    let trash = mail_folders::Entity::find()
        .filter(mail_folders::Column::AccountUuid.eq(account_uuid))
        .filter(mail_folders::Column::ProviderFolderId.eq("TRASH"))
        .one(&state.db).await?;
    let txn = state.db.begin().await?;
    mail_message_folders::Entity::delete_many()
        .filter(mail_message_folders::Column::MessageUuid.eq(row.uuid))
        .exec(&txn).await?;
    if let Some(folder) = trash {
        mail_message_folders::ActiveModel {
            message_uuid: Set(row.uuid),
            folder_uuid: Set(folder.uuid),
        }.insert(&txn).await?;
    }
    txn.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}


/// Downloads an attachment lazily, stores it locally and streams it to the caller.
pub async fn download_account_attachment(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Path((account_uuid, message_id, attachment_id)): Path<(Uuid, String, String)>,
) -> Result<Response, AppError> {
    let account = state.mail_account_service.get(account_uuid, &context).await?;
    let message = mail_messages::Entity::find()
        .filter(mail_messages::Column::AccountUuid.eq(account_uuid))
        .filter(mail_messages::Column::ProviderMessageId.eq(message_id.clone()))
        .one(&state.db).await?
        .ok_or(AppError::RecordRestricted)?;
    let attachment = mail_attachments::Entity::find()
        .filter(mail_attachments::Column::MessageUuid.eq(message.uuid))
        .filter(mail_attachments::Column::ProviderAttachmentId.eq(attachment_id.clone()))
        .one(&state.db).await?
        .ok_or(AppError::RecordRestricted)?;

    let storage_root = std::env::var("MAIL_ATTACHMENT_STORAGE_DIR")
        .unwrap_or_else(|_| "./storage/mail-attachments".to_owned());
    let storage_key = format!("{account_uuid}/{}", attachment.uuid);
    let root = std::path::PathBuf::from(storage_root);
    let file_path = root.join(account_uuid.to_string()).join(attachment.uuid.to_string());

    let bytes = if attachment.storage_key.is_some() && tokio::fs::try_exists(&file_path).await.unwrap_or(false) {
        tokio::fs::read(&file_path).await
            .map_err(|error| AppError::Integration(format!("Could not read stored attachment: {error}")))?
    } else {
        let account_ref = crate::mail::MailAccountRef { uuid: account.uuid, provider_id: account.provider_id };
        let provider_id = attachment.provider_attachment_id.as_deref()
            .ok_or_else(|| AppError::Integration("Attachment has no provider identifier.".into()))?;
        let downloaded = state.mail_service.download_attachment(&account_ref, &message_id, provider_id, &context).await?;
        if let Some(parent) = file_path.parent() {
            tokio::fs::create_dir_all(parent).await
                .map_err(|error| AppError::Integration(format!("Could not create attachment storage directory: {error}")))?;
        }
        tokio::fs::write(&file_path, &downloaded).await
            .map_err(|error| AppError::Integration(format!("Could not store attachment: {error}")))?;
        let mut active: mail_attachments::ActiveModel = attachment.clone().into();
        active.storage_key = Set(Some(storage_key));
        active.size_bytes = Set(Some(i64::try_from(downloaded.len()).unwrap_or(i64::MAX)));
        active.update(&state.db).await?;
        downloaded
    };

    let filename = attachment.filename.chars()
        .filter(|character| !character.is_control() && !matches!(character, '"' | '\\' | '/' | ';'))
        .collect::<String>();
    let disposition = format!("attachment; filename=\"{}\"", if filename.is_empty() { "attachment" } else { &filename });
    let mut response = Response::new(Body::from(bytes));
    *response.status_mut() = StatusCode::OK;
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(attachment.mime_type.as_deref().unwrap_or("application/octet-stream"))
            .unwrap_or(HeaderValue::from_static("application/octet-stream")),
    );
    response.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&disposition).unwrap_or(HeaderValue::from_static("attachment")),
    );
    response.headers_mut().insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    Ok(response)
}

pub async fn send_account_message(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Path(uuid): Path<Uuid>,
    Json(mut payload): Json<MailSendRequest>,
) -> Result<(StatusCode, Json<MailSendResult>), AppError> {
    let account = state.mail_account_service.get(uuid, &context).await?;
    for attachment in &mut payload.attachments {
        if let Some(file_uuid) = attachment.file_uuid {
            let (file, bytes) = state.file_service.read(file_uuid, &context).await?;
            attachment.filename = file.filename;
            attachment.content_type = Some(file.mime_type);
            attachment.content_base64 = base64::engine::general_purpose::STANDARD.encode(bytes);
        }
        if attachment.filename.trim().is_empty() || attachment.content_base64.is_empty() {
            return Err(AppError::Validation("Each email attachment must reference an uploaded file or provide attachment content.".into()));
        }
    }
    let account_ref = crate::mail::MailAccountRef {
        uuid: account.uuid,
        provider_id: account.provider_id,
    };
    let result = state.mail_service.send(&account_ref, payload, &context).await?;
    Ok((StatusCode::ACCEPTED, Json(result)))
}


pub async fn list_account_drafts(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Path(account_uuid): Path<Uuid>,
) -> Result<Json<Vec<crate::entities::mail_drafts::Model>>, AppError> {
    Ok(Json(state.mail_draft_service.list(account_uuid, &context).await?))
}

pub async fn create_account_draft(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Path(account_uuid): Path<Uuid>,
    Json(payload): Json<MailSendRequest>,
) -> Result<(StatusCode, Json<crate::entities::mail_drafts::Model>), AppError> {
    let draft = state.mail_draft_service.save(account_uuid, None, payload, &context).await?;
    Ok((StatusCode::CREATED, Json(draft)))
}


pub async fn get_account_draft(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Path((account_uuid, draft_uuid)): Path<(Uuid, Uuid)>,
) -> Result<Json<crate::entities::mail_drafts::Model>, AppError> {
    Ok(Json(state.mail_draft_service.get(account_uuid, draft_uuid, &context).await?))
}

pub async fn update_account_draft(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Path((account_uuid, draft_uuid)): Path<(Uuid, Uuid)>,
    Json(payload): Json<MailSendRequest>,
) -> Result<Json<crate::entities::mail_drafts::Model>, AppError> {
    Ok(Json(state.mail_draft_service.save(account_uuid, Some(draft_uuid), payload, &context).await?))
}

pub async fn delete_account_draft(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Path((account_uuid, draft_uuid)): Path<(Uuid, Uuid)>,
) -> Result<StatusCode, AppError> {
    state.mail_draft_service.delete(account_uuid, draft_uuid, &context).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn send_account_draft(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Path((account_uuid, draft_uuid)): Path<(Uuid, Uuid)>,
) -> Result<(StatusCode, Json<MailSendResult>), AppError> {
    let mut payload = state.mail_draft_service.take(account_uuid, draft_uuid, &context).await?;
    for attachment in &mut payload.attachments {
        if let Some(file_uuid) = attachment.file_uuid {
            let (file, bytes) = state.file_service.read(file_uuid, &context).await?;
            attachment.filename = file.filename;
            attachment.content_type = Some(file.mime_type);
            attachment.content_base64 = base64::engine::general_purpose::STANDARD.encode(bytes);
        }
        if attachment.filename.trim().is_empty() || attachment.content_base64.is_empty() {
            return Err(AppError::Validation("Each email attachment must reference an uploaded file or provide attachment content.".into()));
        }
    }
    let account = state.mail_account_service.get(account_uuid, &context).await?;
    let account_ref = crate::mail::MailAccountRef { uuid: account.uuid, provider_id: account.provider_id };
    let result = state.mail_service.send(&account_ref, payload, &context).await?;
    state.mail_draft_service.delete(account_uuid, draft_uuid, &context).await?;
    Ok((StatusCode::ACCEPTED, Json(result)))
}
