//! Microsoft Graph adapter for Outlook and Microsoft 365 mailboxes.
use async_trait::async_trait;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use chrono::{DateTime, Utc};
use reqwest::{Client, Method};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{
    context::RequestContext,
    error::AppError,
    mail::{
        accounts::MailAccountService,
        provider::{MailIndexStrategy, MailProvider, MailProviderSyncBatch},
        types::*,
    },
};

const GRAPH: &str = "https://graph.microsoft.com/v1.0";

#[derive(Clone)]
pub struct OutlookProvider {
    accounts: MailAccountService,
    http: Client,
}

#[derive(Debug, Deserialize)]
struct RefreshedToken {
    access_token: String,
    expires_in: i64,
    refresh_token: Option<String>,
    token_type: Option<String>,
    scope: Option<String>,
}

impl OutlookProvider {
    pub fn new(accounts: MailAccountService) -> Self {
        Self { accounts, http: Client::builder().connect_timeout(std::time::Duration::from_secs(15))
            .timeout(std::time::Duration::from_secs(60)).build().expect("Failed to build Microsoft Graph HTTP client") }
    }

    fn component(value: &str) -> String {
        {
        let mut encoded = String::new();
        for byte in value.bytes() {
            if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') { encoded.push(byte as char); }
            else { encoded.push_str(&format!("%{byte:02X}")); }
        }
        encoded
    }
    }

    async fn access_token(&self, account: &MailAccountRef, context: &RequestContext) -> Result<String, AppError> {
        let mut credentials = self.accounts.credentials(account.uuid, context).await?;
        let token = credentials.get("access_token").and_then(Value::as_str)
            .ok_or_else(|| AppError::Integration("Microsoft access token is missing.".into()))?;
        if credentials.get("expires_at").and_then(Value::as_i64).unwrap_or(0) > Utc::now().timestamp() + 90 {
            return Ok(token.to_owned());
        }
        let refresh = credentials.get("refresh_token").and_then(Value::as_str)
            .ok_or_else(|| AppError::Integration("Microsoft refresh token is missing. Reconnect this account.".into()))?.to_owned();
        let client_id = std::env::var("MICROSOFT_MAIL_CLIENT_ID")
            .map_err(|_| AppError::Integration("MICROSOFT_MAIL_CLIENT_ID is not configured.".into()))?;
        let client_secret = std::env::var("MICROSOFT_MAIL_CLIENT_SECRET")
            .map_err(|_| AppError::Integration("MICROSOFT_MAIL_CLIENT_SECRET is not configured.".into()))?;
        let refreshed: RefreshedToken = self.http.post("https://login.microsoftonline.com/common/oauth2/v2.0/token")
            .form(&[
                ("client_id", client_id.as_str()), ("client_secret", client_secret.as_str()),
                ("refresh_token", refresh.as_str()), ("grant_type", "refresh_token"),
                ("scope", "openid profile email offline_access User.Read Mail.ReadWrite Mail.Send"),
            ]).send().await
            .map_err(|e| AppError::Integration(format!("Microsoft token refresh failed: {e}")))?
            .error_for_status().map_err(|e| AppError::Integration(format!("Microsoft token refresh rejected: {e}")))?
            .json().await.map_err(|e| AppError::Integration(format!("Invalid Microsoft refresh response: {e}")))?;
        let object = credentials.as_object_mut().ok_or_else(|| AppError::Integration("Stored Microsoft credentials are invalid.".into()))?;
        object.insert("access_token".into(), json!(refreshed.access_token));
        object.insert("expires_at".into(), json!(Utc::now().timestamp() + refreshed.expires_in));
        if let Some(value) = refreshed.refresh_token { object.insert("refresh_token".into(), json!(value)); }
        if let Some(value) = refreshed.token_type { object.insert("token_type".into(), json!(value)); }
        if let Some(value) = refreshed.scope { object.insert("scope".into(), json!(value)); }
        let access = object.get("access_token").and_then(Value::as_str).unwrap_or_default().to_owned();
        self.accounts.update_credentials(account.uuid, credentials, context).await?;
        Ok(access)
    }

    async fn request(&self, method: Method, url: &str, token: &str, body: Option<Value>) -> Result<Value, AppError> {
        let mut request = self.http.request(method, url).bearer_auth(token)
            .header("Prefer", "outlook.body-content-type=\"html\", IdType=\"ImmutableId\"");
        if url.contains("$search=") {
            request = request.header("ConsistencyLevel", "eventual");
        }
        if let Some(body) = body { request = request.json(&body); }
        let response = request.send().await.map_err(|e| AppError::Integration(format!("Microsoft Graph request failed: {e}")))?;
        let status = response.status();
        let text = response.text().await.map_err(|e| AppError::Integration(format!("Could not read Microsoft Graph response: {e}")))?;
        if !status.is_success() {
            let detail = serde_json::from_str::<Value>(&text).ok()
                .and_then(|v| v.pointer("/error/message").and_then(Value::as_str).map(str::to_owned))
                .unwrap_or_else(|| text.chars().take(1000).collect());
            return Err(AppError::Integration(format!("Microsoft Graph rejected the request (HTTP {status}): {detail}")));
        }
        if text.trim().is_empty() { Ok(Value::Null) }
        else { serde_json::from_str(&text).map_err(|e| AppError::Integration(format!("Invalid Microsoft Graph response: {e}"))) }
    }

    async fn get(&self, path: &str, token: &str) -> Result<Value, AppError> {
        self.request(Method::GET, &format!("{GRAPH}{path}"), token, None).await
    }

    async fn patch(&self, path: &str, token: &str, body: Value) -> Result<Value, AppError> {
        self.request(Method::PATCH, &format!("{GRAPH}{path}"), token, Some(body)).await
    }

    fn address(value: &Value) -> Option<MailAddress> {
        let address = value.get("emailAddress")?;
        let email = address.get("address")?.as_str()?.to_owned();
        Some(MailAddress { name: address.get("name").and_then(Value::as_str).map(str::to_owned), email })
    }

    fn addresses(value: &Value) -> Vec<MailAddress> {
        value.as_array().into_iter().flatten().filter_map(Self::address).collect()
    }

    fn date(value: &Value) -> Option<chrono::DateTime<chrono::FixedOffset>> {
        value.as_str().and_then(|v| DateTime::parse_from_rfc3339(v).ok())
    }

    fn normalize(raw: &Value) -> Result<crate::mail::indexing::normalizer::NormalizedMailMessage, AppError> {
        use crate::mail::indexing::normalizer::{NormalizedMailAttachment, NormalizedMailMessage};
        let from = raw.get("from").and_then(Self::address);
        let to = Self::addresses(&raw["toRecipients"]);
        let cc = Self::addresses(&raw["ccRecipients"]);
        let bcc = Self::addresses(&raw["bccRecipients"]);
        let reply_to = Self::addresses(&raw["replyTo"]);
        let mut attachments = Vec::new();
        if let Some(items) = raw.get("attachments").and_then(Value::as_array) {
            for item in items {
                attachments.push(NormalizedMailAttachment {
                    provider_attachment_id: item.get("id").and_then(Value::as_str).map(str::to_owned),
                    filename: item.get("name").and_then(Value::as_str).unwrap_or("attachment").to_owned(),
                    mime_type: item.get("contentType").and_then(Value::as_str).map(str::to_owned),
                    size_bytes: item.get("size").and_then(Value::as_i64),
                    content_id: item.get("contentId").and_then(Value::as_str).map(str::to_owned),
                    is_inline: item.get("isInline").and_then(Value::as_bool).unwrap_or(false),
                    metadata: json!({}),
                });
            }
        }
        let body = raw.get("body");
        let body_content = body.and_then(|v| v.get("content")).and_then(Value::as_str).map(str::to_owned);
        let is_html = body.and_then(|v| v.get("contentType")).and_then(Value::as_str)
            .is_some_and(|v| v.eq_ignore_ascii_case("html"));
        let id = raw.get("id").and_then(Value::as_str).ok_or_else(|| AppError::Integration("Microsoft message has no ID.".into()))?;
        let folder = raw.get("parentFolderId").and_then(Value::as_str).map(str::to_owned);
        Ok(NormalizedMailMessage {
            provider_message_id: id.to_owned(),
            provider_thread_id: raw.get("conversationId").and_then(Value::as_str).map(str::to_owned),
            internet_message_id: raw.get("internetMessageId").and_then(Value::as_str).map(str::to_owned),
            subject: raw.get("subject").and_then(Value::as_str).map(str::to_owned),
            from, to, cc, bcc, reply_to,
            body_text: if is_html { None } else { body_content.clone() },
            body_html: if is_html { body_content } else { None },
            snippet: raw.get("bodyPreview").and_then(Value::as_str).map(str::to_owned),
            received_at: Self::date(&raw["receivedDateTime"]),
            sent_at: Self::date(&raw["sentDateTime"]),
            is_read: raw.get("isRead").and_then(Value::as_bool).unwrap_or(false),
            is_starred: raw.get("flag").and_then(|v| v.get("flagStatus")).and_then(Value::as_str).is_some_and(|v| v == "flagged"),
            is_important: raw.get("importance").and_then(Value::as_str).is_some_and(|v| v == "high"),
            headers: raw.get("internetMessageHeaders").cloned().unwrap_or(json!([])),
            attachments,
            folder_provider_ids: folder.into_iter().collect(),
        })
    }

    fn to_message(value: crate::mail::indexing::normalizer::NormalizedMailMessage) -> MailMessage {
        let attachments = value.attachments.iter().enumerate().map(|(i, a)| MailAttachment {
            id: a.provider_attachment_id.clone().unwrap_or_else(|| format!("attachment-{i}")),
            filename: a.filename.clone(), content_type: a.mime_type.clone(),
            size: a.size_bytes.map(|v| v.max(0) as u64), is_inline: a.is_inline, content_id: a.content_id.clone(),
        }).collect::<Vec<_>>();
        MailMessage {
            summary: MailMessageSummary {
                id: value.provider_message_id, thread_id: value.provider_thread_id,
                folder_id: value.folder_provider_ids.first().cloned(), subject: value.subject,
                from: value.from, to: value.to,
                received_at: value.received_at.map(|v| v.to_rfc3339()),
                snippet: value.snippet, is_read: value.is_read, is_starred: value.is_starred,
                has_attachments: !attachments.is_empty(),
            },
            cc: value.cc, bcc: value.bcc, reply_to: value.reply_to,
            body_text: value.body_text, body_html: value.body_html,
            headers: Some(value.headers), attachments,
        }
    }

    fn summary(raw: &Value) -> Result<MailMessageSummary, AppError> {
        let mut summary = Self::to_message(Self::normalize(raw)?).summary;
        summary.has_attachments = raw.get("hasAttachments").and_then(Value::as_bool).unwrap_or(summary.has_attachments);
        Ok(summary)
    }

    fn graph_recipient(address: &MailAddress) -> Value {
        json!({"emailAddress":{"address":address.email,"name":address.name}})
    }

    fn query_path(query: &MailMessageQuery) -> String {
        let folder = query.folder_id.as_deref().filter(|v| !v.is_empty());
        let base = match folder {
            Some(id) => format!("/me/mailFolders/{}/messages", Self::component(id)),
            None => "/me/messages".to_owned(),
        };
        let mut filters = Vec::new();
        if query.unread_only { filters.push("isRead eq false".to_owned()); }
        if query.starred_only { filters.push("flag/flagStatus eq 'flagged'".to_owned()); }
        if query.important_only { filters.push("importance eq 'high'".to_owned()); }
        if let Some(after) = query.after.as_deref() { filters.push(format!("receivedDateTime ge {}", Self::odata_string(after))); }
        if let Some(before) = query.before.as_deref() { filters.push(format!("receivedDateTime le {}", Self::odata_string(before))); }
        if query.has_attachments == Some(true) { filters.push("hasAttachments eq true".into()); }
        if query.has_attachments == Some(false) { filters.push("hasAttachments eq false".into()); }
        if let Some(from) = query.from.as_deref() { filters.push(format!("from/emailAddress/address eq {}", Self::odata_string(from))); }
        if let Some(to) = query.to.as_deref() { filters.push(format!("toRecipients/any(r:r/emailAddress/address eq {})", Self::odata_string(to))); }
        // Full-text search is passed through Graph's $search parameter below.
        let mut params = vec![format!("$top={}", query.limit.unwrap_or(30).clamp(1, 100).max(1))];
        params.push("$orderby=receivedDateTime%20desc".into());
        params.push("$select=id,conversationId,internetMessageId,subject,from,toRecipients,receivedDateTime,sentDateTime,bodyPreview,isRead,flag,importance,hasAttachments,parentFolderId".into());
        if !filters.is_empty() { params.push(format!("$filter={}", Self::component(&filters.join(" and ")))); }
        if query.search.as_deref().is_some_and(|v| !v.trim().is_empty()) {
            // Graph full-text search is mailbox-native and supports body/subject/participants.
            params.push(format!("$search={}", Self::component(&format!("\"{}\"", query.search.as_deref().unwrap_or_default().replace('"', "")))));
            params.push("$count=true".into());
        }
        format!("{base}?{}", params.join("&"))
    }

    fn odata_string(value: &str) -> String { format!("'{}'", value.replace(char::from(39), "''")) }
