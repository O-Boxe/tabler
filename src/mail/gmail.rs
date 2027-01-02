//! Gmail API adapter. Provider-specific transport is kept outside the shared mail index.
use std::{collections::{HashMap, HashSet}, net::{IpAddr, Ipv4Addr}, sync::Arc, time::{Duration, Instant}};

use futures_util::{stream, StreamExt, TryStreamExt};

use async_trait::async_trait;
use base64::{engine::general_purpose::{STANDARD, URL_SAFE, URL_SAFE_NO_PAD}, Engine as _};
use chrono::{DateTime, Utc};
use reqwest::Client;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{
    context::RequestContext,
    error::AppError,
    mail::{
        accounts::MailAccountService,
        indexing::normalizer::{NormalizedMailAttachment, NormalizedMailMessage},
        provider::{MailProvider, MailProviderSyncBatch},
        types::*,
    },
};

const API: &str = "https://gmail.googleapis.com/gmail/v1/users/me";

#[derive(Clone)]
pub struct GmailProvider {
    accounts: MailAccountService,
    http: Client,
    // Shared across clones so sync, search and message reads consume the
    // same per-mailbox quota budget.
    quota_next_slot: Arc<tokio::sync::Mutex<HashMap<Uuid, Instant>>>,
}

#[derive(Debug, Deserialize)]
struct RefreshedToken {
    access_token: String,
    expires_in: i64,
    token_type: Option<String>,
    scope: Option<String>,
}

impl GmailProvider {
    pub fn new(accounts: MailAccountService) -> Self {
        Self {
            accounts,
            // This host has no usable IPv6 route. Bind Gmail's HTTP client to IPv4
            // so reqwest never attempts an IPv6 connection first.
            http: Client::builder()
                .local_address(IpAddr::V4(Ipv4Addr::UNSPECIFIED))
                .connect_timeout(Duration::from_secs(15))
                .timeout(Duration::from_secs(60))
                .build()
                .expect("Failed to build Gmail HTTP client"),
            quota_next_slot: Arc::new(tokio::sync::Mutex::new(HashMap::new())),
        }
    }

    async fn access_token(&self, account: &MailAccountRef, context: &RequestContext) -> Result<String, AppError> {
        let mut credentials = self.accounts.credentials(account.uuid, context).await?;
        let access_token = credentials.get("access_token").and_then(Value::as_str)
            .ok_or_else(|| AppError::Integration("Gmail access token is missing.".into()))?;
        let expires_at = credentials.get("expires_at").and_then(Value::as_i64).unwrap_or(0);
        if expires_at > Utc::now().timestamp() + 90 {
            return Ok(access_token.to_owned());
        }

        let refresh_token = credentials.get("refresh_token").and_then(Value::as_str)
            .ok_or_else(|| AppError::Integration("Gmail refresh token is missing. Reconnect this account.".into()))?
            .to_owned();
        let client_id = std::env::var("GOOGLE_MAIL_CLIENT_ID")
            .map_err(|_| AppError::Integration("GOOGLE_MAIL_CLIENT_ID is not configured.".into()))?;
        let client_secret = std::env::var("GOOGLE_MAIL_CLIENT_SECRET")
            .map_err(|_| AppError::Integration("GOOGLE_MAIL_CLIENT_SECRET is not configured.".into()))?;
        let refreshed: RefreshedToken = self.http.post("https://oauth2.googleapis.com/token")
            .form(&[
                ("client_id", client_id),
                ("client_secret", client_secret),
                ("refresh_token", refresh_token),
                ("grant_type", "refresh_token".to_owned()),
            ])
            .send().await
            .map_err(|error| AppError::Integration(format!("Gmail token refresh failed (connect={}, timeout={}): {error:#}", error.is_connect(), error.is_timeout())))?
            .error_for_status()
            .map_err(|error| AppError::Integration(format!("Gmail token refresh rejected: {error}")))?
            .json().await
            .map_err(|error| AppError::Integration(format!("Invalid Gmail refresh response: {error}")))?;

        let object = credentials.as_object_mut()
            .ok_or_else(|| AppError::Integration("Stored Gmail credentials are invalid.".into()))?;
        object.insert("access_token".into(), json!(refreshed.access_token));
        object.insert("expires_at".into(), json!(Utc::now().timestamp() + refreshed.expires_in));
        if let Some(token_type) = refreshed.token_type {
            object.insert("token_type".into(), json!(token_type));
        }
        if let Some(scope) = refreshed.scope {
            object.insert("scope".into(), json!(scope));
        }
        let new_access_token = object.get("access_token").and_then(Value::as_str).unwrap_or_default().to_owned();
        self.accounts.update_credentials(account.uuid, credentials, context).await?;
        Ok(new_access_token)
    }

    /// Reserves quota at 90% of Gmail's documented 6,000 units/minute/user.
    /// Requests are allowed to overlap on the network, but their start times are
    /// paced according to their actual quota cost (20 metadata / 60 full).
    async fn schedule_quota(&self, account_uuid: Uuid, quota_units: u32) {
        const TARGET_UNITS_PER_SECOND: f64 = 90.0;
        let now = Instant::now();
        let scheduled = {
            let mut slots = self.quota_next_slot.lock().await;
            let slot = slots.entry(account_uuid).or_insert(now);
            let scheduled = (*slot).max(now);
            *slot = scheduled + Duration::from_secs_f64(
                f64::from(quota_units) / TARGET_UNITS_PER_SECOND,
            );
            scheduled
        };
        tokio::time::sleep_until(tokio::time::Instant::from_std(scheduled)).await;
    }

    async fn get_raw_limited(
        &self,
        account_uuid: Uuid,
        message_id: &str,
        token: &str,
    ) -> Result<Value, AppError> {
        self.schedule_quota(account_uuid, 60).await;
        self.get_raw(message_id, token).await
    }

    async fn get_json(&self, path: &str, token: &str, query: &[(&str, String)]) -> Result<Value, AppError> {
        // Gmail's per-user quota is cost-based. A 403 rateLimitExceeded is
        // transient, while permission and daily-limit errors are not.
        const MAX_ATTEMPTS: u32 = 8;
        for attempt in 0..MAX_ATTEMPTS {
            let response = self.http.get(format!("{API}{path}"))
                .bearer_auth(token)
                .query(query)
                .send().await
                .map_err(|error| AppError::Integration(format!("Gmail request failed (connect={}, timeout={}): {error:#}", error.is_connect(), error.is_timeout())))?;

            let status = response.status();
            let retry_after = response.headers().get(reqwest::header::RETRY_AFTER)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.parse::<u64>().ok());
            let body = response.text().await
                .map_err(|error| AppError::Integration(format!("Failed to read Gmail response (HTTP {status}): {error}")))?;
            if status.is_success() {
                return serde_json::from_str(&body)
                    .map_err(|error| AppError::Integration(format!("Invalid Gmail API response: {error}")));
            }

            let parsed = serde_json::from_str::<Value>(&body).ok();
            let error = parsed.as_ref().and_then(|value| value.get("error"));
            let reasons = error.and_then(|value| value.get("errors")).and_then(Value::as_array)
                .into_iter().flatten()
                .filter_map(|item| item.get("reason").and_then(Value::as_str))
                .collect::<Vec<_>>();
            let retryable = status.as_u16() == 429
                || (status.as_u16() == 403 && reasons.iter().any(|reason| {
                    matches!(*reason, "rateLimitExceeded" | "userRateLimitExceeded" | "quotaExceeded")
                }))
                || (status.is_server_error() && matches!(status.as_u16(), 500 | 502 | 503 | 504));

            if retryable && attempt + 1 < MAX_ATTEMPTS {
                // Honor Google's Retry-After when present. Otherwise use capped
                // exponential backoff; keep the worker alive through temporary
                // quota pressure instead of failing the entire mailbox sync.
                let exponential = 2_u64.saturating_pow(attempt.min(5)).min(60);
                let delay = retry_after.unwrap_or(exponential).clamp(1, 120);
                tokio::time::sleep(Duration::from_secs(delay)).await;
                continue;
            }

            let message = error.and_then(|value| value.get("message")).and_then(Value::as_str).unwrap_or_default();
            let details = if reasons.is_empty() {
                if message.is_empty() { body.chars().take(1000).collect() } else { message.to_owned() }
            } else {
                format!("{message} (reason: {})", reasons.join(", "))
            };
            return Err(AppError::Integration(format!(
                "Gmail API rejected the request (HTTP {status}): {details}"
            )));
        }

        Err(AppError::Integration("Gmail API request exhausted its retry attempts.".into()))
    }

    async fn post_json(&self, path: &str, token: &str, body: Value) -> Result<(), AppError> {
        self.http.post(format!("{API}{path}"))
            .bearer_auth(token)
            .json(&body)
            .send().await
            .map_err(|error| AppError::Integration(format!("Gmail request failed: {error}")))?
            .error_for_status()
            .map_err(|error| AppError::Integration(format!("Gmail API rejected the request: {error}")))?;
        Ok(())
    }

    async fn get_raw(&self, message_id: &str, token: &str) -> Result<Value, AppError> {
        self.get_json(&format!("/messages/{}", Self::path_component(message_id)), token, &[("format", "full".into())]).await
    }

    fn path_component(value: &str) -> String {
        value.bytes().map(|byte| {
            if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
                (byte as char).to_string()
            } else {
                format!("%{byte:02X}")
            }
        }).collect::<Vec<_>>().join("")
    }

    fn decode_body(value: &str) -> Option<Vec<u8>> {
        URL_SAFE_NO_PAD.decode(value).ok().or_else(|| {
            base64::engine::general_purpose::URL_SAFE.decode(value).ok()
        })
    }

    fn safe_header(value: &str, label: &str) -> Result<String, AppError> {
        if value.contains('\r') || value.contains('\n') {
            return Err(AppError::Validation(format!("Invalid {label} header.")));
        }
        Ok(value.trim().to_owned())
    }

    fn mime_base64(bytes: &[u8]) -> String {
        STANDARD.encode(bytes).as_bytes().chunks(76)
            .map(|line| std::str::from_utf8(line).unwrap_or_default())
            .collect::<Vec<_>>().join("\r\n")
    }

    fn format_address(address: &MailAddress) -> Result<String, AppError> {
        let email = Self::safe_header(&address.email, "email")?;
        if email.is_empty() || !email.contains('@') || email.contains('<') || email.contains('>') {
            return Err(AppError::Validation("Invalid email address.".into()));
        }
        match address.name.as_deref().map(str::trim).filter(|name| !name.is_empty()) {
            Some(name) => {
                let name = Self::safe_header(name, "display name")?;
                Ok(format!("\"{}\" <{}>", name.replace('"', "\\\""), email))
            }
            None => Ok(email),
        }
    }

    fn build_mime(request: &MailSendRequest, reply: Option<(&str, &str)>) -> Result<String, AppError> {
        if request.to.is_empty() && request.cc.is_empty() && request.bcc.is_empty() {
            return Err(AppError::Validation("At least one recipient is required.".into()));
        }
        if request.body_text.is_none() && request.body_html.is_none() {
            return Err(AppError::Validation("An email body is required.".into()));
        }
        let subject = Self::safe_header(&request.subject, "subject")?;
        let mixed = format!("tabler-mixed-{}", Uuid::new_v4().simple());
        let alternative = format!("tabler-alt-{}", Uuid::new_v4().simple());
        let mut headers = vec!["MIME-Version: 1.0".to_owned(), format!("Subject: {subject}")];
        for (name, addresses) in [("To", &request.to), ("Cc", &request.cc), ("Bcc", &request.bcc)] {
            if !addresses.is_empty() {
                headers.push(format!("{name}: {}", addresses.iter().map(Self::format_address).collect::<Result<Vec<_>, _>>()?.join(", ")));
            }
        }
        if let Some((message_id, references)) = reply {
            let message_id = Self::safe_header(message_id, "In-Reply-To")?;
            let references = Self::safe_header(references, "References")?;
            headers.push(format!("In-Reply-To: {message_id}"));
            headers.push(format!("References: {}", if references.is_empty() { message_id.as_str() } else { references.as_str() }));
        }
        if !request.attachments.is_empty() {
            headers.push(format!("Content-Type: multipart/mixed; boundary=\"{mixed}\""));
        } else if request.body_text.is_some() && request.body_html.is_some() {
            headers.push(format!("Content-Type: multipart/alternative; boundary=\"{alternative}\""));
        } else {
            headers.push(format!("Content-Type: {}; charset=UTF-8", if request.body_html.is_some() { "text/html" } else { "text/plain" }));
            headers.push("Content-Transfer-Encoding: base64".into());
        }
        let mut body = String::new();
        if !request.attachments.is_empty() { body.push_str(&format!("--{mixed}\r\n")); }
        if request.body_text.is_some() && request.body_html.is_some() {
            body.push_str(&format!("Content-Type: multipart/alternative; boundary=\"{alternative}\"\r\n\r\n"));
            body.push_str(&format!("--{alternative}\r\nContent-Type: text/plain; charset=UTF-8\r\nContent-Transfer-Encoding: base64\r\n\r\n{}\r\n", Self::mime_base64(request.body_text.as_deref().unwrap_or_default().as_bytes())));
            body.push_str(&format!("--{alternative}\r\nContent-Type: text/html; charset=UTF-8\r\nContent-Transfer-Encoding: base64\r\n\r\n{}\r\n--{alternative}--\r\n", Self::mime_base64(request.body_html.as_deref().unwrap_or_default().as_bytes())));
        } else if let Some(content) = request.body_text.as_deref().or(request.body_html.as_deref()) {
            if !request.attachments.is_empty() {
                body.push_str(&format!("Content-Type: {}; charset=UTF-8\r\nContent-Transfer-Encoding: base64\r\n\r\n", if request.body_html.is_some() { "text/html" } else { "text/plain" }));
            }
            body.push_str(&format!("{}\r\n", Self::mime_base64(content.as_bytes())));
        }
        for attachment in &request.attachments {
            let filename = Self::safe_header(&attachment.filename, "attachment filename")?.replace('"', "_").replace('\\', "_");
            if filename.is_empty() { return Err(AppError::Validation("Attachment filename cannot be empty.".into())); }
            let mime = Self::safe_header(attachment.content_type.as_deref().unwrap_or("application/octet-stream"), "attachment content type")?;
            let bytes = STANDARD.decode(&attachment.content_base64).or_else(|_| URL_SAFE_NO_PAD.decode(&attachment.content_base64))
                .map_err(|_| AppError::Validation(format!("Attachment '{filename}' contains invalid base64 data.")))?;
            if bytes.len() > 20 * 1024 * 1024 { return Err(AppError::Validation(format!("Attachment '{filename}' exceeds the 20 MB limit."))); }
            body.push_str(&format!("--{mixed}\r\nContent-Type: {mime}; name=\"{filename}\"\r\nContent-Disposition: attachment; filename=\"{filename}\"\r\nContent-Transfer-Encoding: base64\r\n\r\n{}\r\n", Self::mime_base64(&bytes)));
        }
        if !request.attachments.is_empty() { body.push_str(&format!("--{mixed}--\r\n")); }
        Ok(format!("{}\r\n\r\n{}", headers.join("\r\n"), body))
    }

    fn parse_address(value: &str) -> MailAddress {
        let value = value.trim();
        if let Some(open) = value.rfind('<') {
            if let Some(close) = value[open..].find('>') {
                let name = value[..open].trim().trim_matches('"').trim();
                return MailAddress {
                    name: if name.is_empty() { None } else { Some(name.to_owned()) },
                    email: value[open + 1..open + close].trim().to_owned(),
                };
            }
        }
        MailAddress { name: None, email: value.trim_matches('"').to_owned() }
    }

    fn parse_addresses(value: Option<&str>) -> Vec<MailAddress> {
        value.unwrap_or_default().split(',').map(str::trim)
            .filter(|part| !part.is_empty()).map(Self::parse_address).collect()
    }

    fn header<'a>(headers: &'a [Value], name: &str) -> Option<&'a str> {
        headers.iter().find(|header| {
            header.get("name").and_then(Value::as_str)
                .is_some_and(|candidate| candidate.eq_ignore_ascii_case(name))
        }).and_then(|header| header.get("value")).and_then(Value::as_str)
    }

    fn collect_part(
        part: &Value,
        text: &mut Option<String>,
        html: &mut Option<String>,
        attachments: &mut Vec<NormalizedMailAttachment>,
    ) {
        let filename = part.get("filename").and_then(Value::as_str).unwrap_or_default();
        let mime = part.get("mimeType").and_then(Value::as_str).unwrap_or_default();
        let body = part.get("body").cloned().unwrap_or(Value::Null);
        if !filename.is_empty() {
            attachments.push(NormalizedMailAttachment {
                provider_attachment_id: body.get("attachmentId").and_then(Value::as_str).map(str::to_owned),
                filename: filename.to_owned(),
                mime_type: if mime.is_empty() { None } else { Some(mime.to_owned()) },
                size_bytes: body.get("size").and_then(Value::as_i64),
                content_id: part.get("headers").and_then(Value::as_array)
                    .and_then(|headers| Self::header(headers, "Content-ID")).map(str::to_owned),
                is_inline: part.get("headers").and_then(Value::as_array)
                    .and_then(|headers| Self::header(headers, "Content-Disposition"))
                    .is_some_and(|value| value.to_ascii_lowercase().contains("inline")),
                metadata: json!({}),
            });
        } else if let Some(data) = body.get("data").and_then(Value::as_str) {
            if let Some(decoded) = Self::decode_body(data) {
                if let Ok(value) = String::from_utf8(decoded) {
                    if mime == "text/plain" && text.is_none() {
                        *text = Some(value);
                    } else if mime == "text/html" && html.is_none() {
                        *html = Some(value);
                    }
                }
            }
        }
        if let Some(parts) = part.get("parts").and_then(Value::as_array) {
            for child in parts {
                Self::collect_part(child, text, html, attachments);
            }
        }
    }

    fn normalize(raw: &Value) -> Result<NormalizedMailMessage, AppError> {
        let payload = raw.get("payload").ok_or_else(|| AppError::Integration("Gmail message has no MIME payload.".into()))?;
        let headers = payload.get("headers").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
        let labels = raw.get("labelIds").and_then(Value::as_array).cloned().unwrap_or_default();
        let folder_provider_ids = labels.iter().filter_map(Value::as_str).map(str::to_owned).collect::<Vec<_>>();
        let mut body_text = None;
        let mut body_html = None;
        let mut attachments = Vec::new();
        Self::collect_part(payload, &mut body_text, &mut body_html, &mut attachments);

        let internal_date = raw.get("internalDate").and_then(Value::as_str)
            .and_then(|value| value.parse::<i64>().ok())
            .and_then(DateTime::<Utc>::from_timestamp_millis)
            .map(|value| value.fixed_offset());
        let sent_at = Self::header(headers, "Date").and_then(|value| DateTime::parse_from_rfc2822(value).ok()).map(|value| value.fixed_offset());
        let from = Self::header(headers, "From").map(Self::parse_address);
        let to = Self::parse_addresses(Self::header(headers, "To"));
        let cc = Self::parse_addresses(Self::header(headers, "Cc"));
        let bcc = Self::parse_addresses(Self::header(headers, "Bcc"));
        let reply_to = Self::parse_addresses(Self::header(headers, "Reply-To"));
        let header_json = Value::Array(headers.to_vec());
        Ok(NormalizedMailMessage {
            provider_message_id: raw.get("id").and_then(Value::as_str).unwrap_or_default().to_owned(),
            provider_thread_id: raw.get("threadId").and_then(Value::as_str).map(str::to_owned),
            internet_message_id: Self::header(headers, "Message-ID").map(str::to_owned),
            subject: Self::header(headers, "Subject").map(str::to_owned),
            from, to, cc, bcc, reply_to,
            body_text, body_html,
            snippet: raw.get("snippet").and_then(Value::as_str).map(str::to_owned),
            received_at: internal_date,
            sent_at,
            is_read: !folder_provider_ids.iter().any(|label| label == "UNREAD"),
            is_starred: folder_provider_ids.iter().any(|label| label == "STARRED"),
            is_important: folder_provider_ids.iter().any(|label| label == "IMPORTANT"),
            headers: header_json,
            attachments,
            folder_provider_ids,
        })
    }

    fn to_message(normalized: NormalizedMailMessage) -> MailMessage {
        let id = normalized.provider_message_id.clone();
        let attachments: Vec<MailAttachment> = normalized.attachments.iter().enumerate().map(|(index, item)| MailAttachment {
            id: item.provider_attachment_id.clone().unwrap_or_else(|| format!("attachment-{index}")),
            filename: item.filename.clone(),
            content_type: item.mime_type.clone(),
            size: item.size_bytes.map(|size| size.max(0) as u64),
            is_inline: item.is_inline,
            content_id: item.content_id.clone(),
        }).collect();
        MailMessage {
            summary: MailMessageSummary {
                id,
                thread_id: normalized.provider_thread_id,
                folder_id: normalized.folder_provider_ids.first().cloned(),
                subject: normalized.subject,
                from: normalized.from,
                to: normalized.to,
                received_at: normalized.received_at.map(|date| date.to_rfc3339()),
                snippet: normalized.snippet,
                is_read: normalized.is_read,
                is_starred: normalized.is_starred,
                has_attachments: !attachments.is_empty(),
            },
            cc: normalized.cc,
            bcc: normalized.bcc,
            reply_to: normalized.reply_to,
            body_text: normalized.body_text,
            body_html: normalized.body_html,
            headers: Some(normalized.headers),
            attachments,
        }
    }

    async fn get_profile(&self, token: &str) -> Result<Value, AppError> {
        self.get_json("/profile", token, &[]).await
    }

    async fn fetch_message_batch(
        &self,
        account_uuid: Uuid,
        ids: Vec<String>,
        next_cursor: Option<String>,
        has_more: bool,
        token: &str,
    ) -> Result<MailProviderSyncBatch, AppError> {
        let messages = stream::iter(ids.into_iter().map(|id| async move {
            self.schedule_quota(account_uuid, 20).await;
            let raw = self.get_json(
                &format!("/messages/{}", Self::path_component(&id)),
                token,
                &[
                    ("format", "metadata".into()),
                    ("metadataHeaders", "From".into()),
                    ("metadataHeaders", "To".into()),
                    ("metadataHeaders", "Cc".into()),
                    ("metadataHeaders", "Bcc".into()),
                    ("metadataHeaders", "Reply-To".into()),
                    ("metadataHeaders", "Subject".into()),
                    ("metadataHeaders", "Date".into()),
                    ("metadataHeaders", "Message-ID".into()),
                ],
            ).await?;
            Self::normalize(&raw)
        }))
        .buffer_unordered(8)
        .try_collect::<Vec<_>>()
        .await?;
        Ok(MailProviderSyncBatch { messages, next_cursor, has_more })
    }
}

#[async_trait]
impl MailProvider for GmailProvider {
    fn index_strategy(&self) -> crate::mail::provider::MailIndexStrategy {
        crate::mail::provider::MailIndexStrategy::Native
    }

    fn info(&self) -> MailProviderInfo {
        MailProviderInfo {
            id: "gmail".into(),
            name: "Gmail".into(),
            description: Some("Google Gmail connected through OAuth 2.0.".into()),
            authentication: vec![MailAuthenticationMethod::OAuth2],
            capabilities: MailCapabilities {
                folders: true,
                list_messages: true,
                read_message: true,
                send_message: true,
                reply: true,
                forward: true,
                attachments: true,
                search: true,
                flags: true,
                move_messages: true,
                delete_messages: true,
                incremental_sync: true,
                ..Default::default()
            },
        }
    }

    async fn test_connection(&self, account: &MailAccountRef, context: &RequestContext) -> Result<MailConnectionTest, AppError> {
        let token = self.access_token(account, context).await?;
        let profile = self.get_profile(&token).await?;
        Ok(MailConnectionTest {
            connected: true,
            email: profile.get("emailAddress").and_then(Value::as_str).map(str::to_owned),
            message: Some("Gmail connection is active.".into()),
        })
    }

    async fn list_folders(&self, account: &MailAccountRef, context: &RequestContext) -> Result<Vec<MailFolder>, AppError> {
        let token = self.access_token(account, context).await?;
        let response = self.get_json("/labels", &token, &[]).await?;
        Ok(response.get("labels").and_then(Value::as_array).into_iter().flatten().map(|label| {
            let id = label.get("id").and_then(Value::as_str).unwrap_or_default().to_owned();
            let name = label.get("name").and_then(Value::as_str).unwrap_or(&id).to_owned();
            MailFolder {
                id: id.clone(),
                name: name.clone(),
                path: Some(name),
                kind: label.get("type").and_then(Value::as_str).map(str::to_owned),
                unread_count: label.get("messagesUnread").and_then(Value::as_u64),
                total_count: label.get("messagesTotal").and_then(Value::as_u64),
            }
        }).collect())
    }

    async fn list_messages(&self, account: &MailAccountRef, query: MailMessageQuery, context: &RequestContext) -> Result<MailMessagePage, AppError> {
        let token = self.access_token(account, context).await?;
        let mut terms = Vec::new();
        if query.unread_only { terms.push("is:unread".to_owned()); }
        if query.starred_only { terms.push("is:starred".to_owned()); }
        if query.important_only { terms.push("is:important".to_owned()); }
        if let Some(search) = query.search { terms.push(search); }
        if let Some(from) = query.from { terms.push(format!("from:{from}")); }
        if let Some(to) = query.to { terms.push(format!("to:{to}")); }
        if let Some(participant) = query.participant { terms.push(format!("{{from:{participant} to:{participant} cc:{participant}}}")); }
        if let Some(after) = query.after { terms.push(format!("after:{after}")); }
        if let Some(before) = query.before { terms.push(format!("before:{before}")); }
        if query.has_attachments == Some(true) { terms.push("has:attachment".into()); }
        if query.has_attachments == Some(false) { terms.push("-has:attachment".into()); }
        let mut params = vec![("maxResults", query.limit.unwrap_or(30).clamp(1, 100).to_string())];
        if let Some(folder) = query.folder_id { params.push(("labelIds", folder)); }
        if !terms.is_empty() { params.push(("q", terms.join(" "))); }
        if let Some(page) = query.page_token { params.push(("pageToken", page)); }
        let response = self.get_json("/messages", &token, &params).await?;
        let ids = response.get("messages").and_then(Value::as_array).into_iter().flatten()
            .filter_map(|message| message.get("id").and_then(Value::as_str).map(str::to_owned)).collect::<Vec<_>>();
        let mut items = Vec::with_capacity(ids.len());
        for id in ids {
            let raw = self.get_raw_limited(account.uuid, &id, &token).await?;
            let normalized = Self::normalize(&raw)?;
            let message = Self::to_message(normalized);
            items.push(message.summary);
        }
        Ok(MailMessagePage {
            items,
            next_page_token: response.get("nextPageToken").and_then(Value::as_str).map(str::to_owned),
            total_estimate: response.get("resultSizeEstimate").and_then(Value::as_u64),
        })
    }

    /// Native Gmail search. Fetches only message metadata (headers + labels),
    /// never full MIME bodies, so remote fallback stays substantially cheaper
    /// than the legacy list_messages implementation.
    async fn search_messages(&self, account: &MailAccountRef, query: MailMessageQuery, context: &RequestContext) -> Result<Option<MailMessagePage>, AppError> {
        let token = self.access_token(account, context).await?;
        let mut terms = Vec::new();
        if query.unread_only { terms.push("is:unread".to_owned()); }
        if query.starred_only { terms.push("is:starred".to_owned()); }
        if query.important_only { terms.push("is:important".to_owned()); }
        if let Some(search) = query.search.filter(|value| !value.trim().is_empty()) { terms.push(search); }
        if let Some(from) = query.from.filter(|value| !value.trim().is_empty()) { terms.push(format!("from:{from}")); }
        if let Some(to) = query.to.filter(|value| !value.trim().is_empty()) { terms.push(format!("to:{to}")); }
        if let Some(participant) = query.participant.filter(|value| !value.trim().is_empty()) {
            terms.push(format!("{{from:{participant} to:{participant} cc:{participant}}}"));
        }
        if let Some(after) = query.after { terms.push(format!("after:{after}")); }
        if let Some(before) = query.before { terms.push(format!("before:{before}")); }
        if query.has_attachments == Some(true) { terms.push("has:attachment".into()); }
        if query.has_attachments == Some(false) { terms.push("-has:attachment".into()); }

        let mut params = vec![("maxResults", query.limit.unwrap_or(30).clamp(1, 100).to_string())];
        if let Some(folder) = query.folder_id { params.push(("labelIds", folder)); }
        if !terms.is_empty() { params.push(("q", terms.join(" "))); }
        if let Some(page) = query.page_token { params.push(("pageToken", page)); }
        let response = self.get_json("/messages", &token, &params).await?;
        let ids = response.get("messages").and_then(Value::as_array).into_iter().flatten()
            .filter_map(|message| message.get("id").and_then(Value::as_str).map(str::to_owned))
            .collect::<Vec<_>>();

        let has_attachments_filter = query.has_attachments == Some(true);
        let items = stream::iter(ids.into_iter().map(|id| {
            let token = token.clone();
            async move {
            self.schedule_quota(account.uuid, 20).await;
            let metadata = self.get_json(
                &format!("/messages/{}", Self::path_component(&id)),
                &token,
                &[("format", "metadata".into()), ("metadataHeaders", "From".into()),
                  ("metadataHeaders", "To".into()), ("metadataHeaders", "Cc".into()),
                  ("metadataHeaders", "Subject".into()), ("metadataHeaders", "Date".into()),
                  ("metadataHeaders", "Reply-To".into()), ("metadataHeaders", "Message-ID".into())],
            ).await?;
            let mut summary = Self::to_message(Self::normalize(&metadata)?).summary;
            // Metadata format intentionally omits MIME parts. Preserve a known
            // positive attachment filter rather than reporting a false negative.
            if has_attachments_filter {
                summary.has_attachments = true;
            }
            Ok::<_, AppError>(summary)
            }
        }))
        .buffer_unordered(8)
        .try_collect::<Vec<_>>()
        .await?;

        Ok(Some(MailMessagePage {
            items,
            next_page_token: response.get("nextPageToken").and_then(Value::as_str).map(|token| format!("gmail:{token}")),
            total_estimate: response.get("resultSizeEstimate").and_then(Value::as_u64),
        }))
    }

    async fn get_thread(&self, account: &MailAccountRef, thread_id: &str, context: &RequestContext) -> Result<Vec<MailMessage>, AppError> {
        let token = self.access_token(account, context).await?;
        self.schedule_quota(account.uuid, 10).await;
        let raw = self.get_json(
            &format!("/threads/{}", Self::path_component(thread_id)),
            &token,
            &[("format", "full".into())],
        ).await?;
        let messages = raw.get("messages").and_then(Value::as_array).into_iter().flatten();
        let normalized = messages.map(Self::normalize).collect::<Result<Vec<_>, _>>()?;
        Ok(normalized.into_iter().map(Self::to_message).collect())
    }

    async fn get_message(&self, account: &MailAccountRef, message_id: &str, context: &RequestContext) -> Result<MailMessage, AppError> {
        let token = self.access_token(account, context).await?;
        let raw = self.get_raw_limited(account.uuid, message_id, &token).await?;
        Ok(Self::to_message(Self::normalize(&raw)?))
    }

    async fn download_attachment(&self, account: &MailAccountRef, message_id: &str, attachment_id: &str, context: &RequestContext) -> Result<Vec<u8>, AppError> {
        let token = self.access_token(account, context).await?;
        let response = self.get_json(
            &format!("/messages/{}/attachments/{}", Self::path_component(message_id), Self::path_component(attachment_id)),
            &token,
            &[],
        ).await?;
        let data = response.get("data").and_then(Value::as_str)
            .ok_or_else(|| AppError::Integration("Gmail attachment response did not contain data.".into()))?;
        Self::decode_body(data).ok_or_else(|| AppError::Integration("Gmail returned invalid attachment data.".into()))
    }

    async fn send_message(&self, account: &MailAccountRef, mut request: MailSendRequest, context: &RequestContext) -> Result<MailSendResult, AppError> {
        let token = self.access_token(account, context).await?;
        let mut reply_headers = None;
        if let Some(original_id) = request.reply_to_message_id.as_deref() {
            let original = self.get_raw_limited(account.uuid, original_id, &token).await?;
            let headers = original.get("payload").and_then(|p| p.get("headers")).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
            let original_message_id = Self::header(headers, "Message-ID").ok_or_else(|| AppError::Validation("Original message has no Message-ID header.".into()))?.to_owned();
            let references = Self::header(headers, "References").unwrap_or(&original_message_id).to_owned();
            if request.to.is_empty() {
                if let Some(sender) = Self::header(headers, "Reply-To").or_else(|| Self::header(headers, "From")) {
                    request.to = Self::parse_addresses(Some(sender));
                }
            }
            if request.thread_id.is_none() {
                request.thread_id = original.get("threadId").and_then(Value::as_str).map(str::to_owned);
            }
            reply_headers = Some((original_message_id, references));
        }
        let mime = Self::build_mime(&request, reply_headers.as_ref().map(|(id, refs)| (id.as_str(), refs.as_str())))?;
        let mut payload = json!({"raw": URL_SAFE_NO_PAD.encode(mime.as_bytes())});
        if let Some(thread_id) = request.thread_id.as_deref() {
            payload["threadId"] = json!(Self::safe_header(thread_id, "thread id")?);
        }
        let response = self.http.post(format!("{API}/messages/send"))
            .bearer_auth(token).json(&payload).send().await
            .map_err(|error| AppError::Integration(format!("Gmail send request failed (connect={}, timeout={}): {error:#}", error.is_connect(), error.is_timeout())))?
            .error_for_status().map_err(|error| AppError::Integration(format!("Gmail rejected the message: {error}")))?
            .json::<Value>().await
            .map_err(|error| AppError::Integration(format!("Invalid Gmail send response: {error}")))?;
        let message_id = response.get("id").and_then(Value::as_str)
            .ok_or_else(|| AppError::Integration("Gmail did not return a sent message ID.".into()))?.to_owned();
        Ok(MailSendResult {
            message_id,
            thread_id: response.get("threadId").and_then(Value::as_str).map(str::to_owned),
            accepted: true,
            saved_to_sent: true,
        })
    }

    async fn set_read(&self, account: &MailAccountRef, message_id: &str, is_read: bool, context: &RequestContext) -> Result<(), AppError> {
        let token = self.access_token(account, context).await?;
        let (add, remove) = if is_read { (Vec::<String>::new(), vec!["UNREAD".to_owned()]) } else { (vec!["UNREAD".to_owned()], Vec::new()) };
        self.post_json(&format!("/messages/{}/modify", Self::path_component(message_id)), &token, json!({"addLabelIds": add, "removeLabelIds": remove})).await
    }

    async fn set_starred(&self, account: &MailAccountRef, message_id: &str, is_starred: bool, context: &RequestContext) -> Result<(), AppError> {
        let token = self.access_token(account, context).await?;
        let (add, remove) = if is_starred { (vec!["STARRED"], Vec::<&str>::new()) } else { (Vec::<&str>::new(), vec!["STARRED"]) };
        self.post_json(&format!("/messages/{}/modify", Self::path_component(message_id)), &token, json!({"addLabelIds": add, "removeLabelIds": remove})).await
    }

    async fn move_message(&self, account: &MailAccountRef, message_id: &str, destination_folder_id: &str, context: &RequestContext) -> Result<(), AppError> {
        let token = self.access_token(account, context).await?;
        self.post_json(&format!("/messages/{}/modify", Self::path_component(message_id)), &token, json!({"addLabelIds": [destination_folder_id], "removeLabelIds": ["INBOX"]})).await
    }

    async fn delete_message(&self, account: &MailAccountRef, message_id: &str, context: &RequestContext) -> Result<(), AppError> {
        let token = self.access_token(account, context).await?;
        self.post_json(&format!("/messages/{}/trash", Self::path_component(message_id)), &token, json!({})).await
    }

    async fn fetch_sync_batch(&self, account: &MailAccountRef, cursor: Option<&str>, limit: u16, context: &RequestContext) -> Result<MailProviderSyncBatch, AppError> {
        let token = self.access_token(account, context).await?;
        let limit = limit.clamp(1, 100);
        match cursor {
            Some(value) if value.starts_with("history|") || value.starts_with("history-page|") => {
                let parts = value.splitn(3, '|').collect::<Vec<_>>();
                let history_id = parts.get(1).copied().unwrap_or_default();
                let page_token = if parts.first() == Some(&"history-page") { parts.get(2).copied() } else { None };
                let mut params = vec![("startHistoryId", history_id.to_owned()), ("maxResults", limit.to_string()), ("historyTypes", "messageAdded".into()), ("historyTypes", "labelAdded".into()), ("historyTypes", "labelRemoved".into())];
                if let Some(page) = page_token { params.push(("pageToken", page.to_owned())); }
                let response = match self.get_json("/history", &token, &params).await {
                    Ok(response) => response,
                    // Gmail expires history IDs after a period of inactivity. Restart
                    // with a full listing instead of leaving the account permanently stuck.
                    Err(AppError::Integration(message)) if message.contains("404") => {
                        let profile = self.get_profile(&token).await?;
                        let current_history = profile.get("historyId").and_then(Value::as_str).unwrap_or_default().to_owned();
                        let full_params = vec![("maxResults", limit.to_string()), ("includeSpamTrash", "true".into())];
                        let full_response = self.get_json("/messages", &token, &full_params).await?;
                        let ids = full_response.get("messages").and_then(Value::as_array).into_iter().flatten()
                            .filter_map(|message| message.get("id").and_then(Value::as_str).map(str::to_owned))
                            .collect::<Vec<_>>();
                        let next_page = full_response.get("nextPageToken").and_then(Value::as_str);
                        let next_cursor = if let Some(page) = next_page {
                            Some(format!("page|{current_history}|{page}"))
                        } else {
                            Some(format!("history|{current_history}"))
                        };
                        return self.fetch_message_batch(account.uuid, ids, next_cursor, next_page.is_some(), &token).await;
                    }
                    Err(error) => return Err(error),
                };
                let mut ids = HashSet::new();
                for entry in response.get("history").and_then(Value::as_array).into_iter().flatten() {
                    for collection in ["messagesAdded", "labelsAdded", "labelsRemoved"] {
                        if let Some(changes) = entry.get(collection).and_then(Value::as_array) {
                            for change in changes {
                                if let Some(id) = change.get("message").and_then(|message| message.get("id")).and_then(Value::as_str) {
                                    ids.insert(id.to_owned());
                                }
                            }
                        }
                    }
                }
                let next_history = response.get("historyId").and_then(Value::as_str).unwrap_or(history_id);
                let next_page = response.get("nextPageToken").and_then(Value::as_str);
                let next_cursor = if let Some(page) = next_page {
                    Some(format!("history-page|{history_id}|{page}"))
                } else {
                    Some(format!("history|{next_history}"))
                };
                self.fetch_message_batch(account.uuid, ids.into_iter().collect(), next_cursor, next_page.is_some(), &token).await
            }
            other => {
                let (history_id, page_token) = match other {
                    Some(value) if value.starts_with("page|") => {
                        let parts = value.splitn(3, '|').collect::<Vec<_>>();
                        (parts.get(1).copied().unwrap_or_default().to_owned(), parts.get(2).copied().map(str::to_owned))
                    }
                    _ => {
                        let profile = self.get_profile(&token).await?;
                        (profile.get("historyId").and_then(Value::as_str).unwrap_or_default().to_owned(), None)
                    }
                };
                let mut params = vec![("maxResults", limit.to_string()), ("includeSpamTrash", "true".into())];
                if let Some(page) = page_token { params.push(("pageToken", page)); }
                let response = self.get_json("/messages", &token, &params).await?;
                let ids = response.get("messages").and_then(Value::as_array).into_iter().flatten()
                    .filter_map(|message| message.get("id").and_then(Value::as_str).map(str::to_owned)).collect::<Vec<_>>();
                let next_page = response.get("nextPageToken").and_then(Value::as_str);
                let next_cursor = if let Some(page) = next_page {
                    Some(format!("page|{history_id}|{page}"))
                } else {
                    Some(format!("history|{history_id}"))
                };
                self.fetch_message_batch(account.uuid, ids, next_cursor, next_page.is_some(), &token).await
            }
        }
    }

    async fn fetch_message_content(
        &self,
        account: &MailAccountRef,
        message_ids: &[String],
        context: &RequestContext,
    ) -> Result<Vec<NormalizedMailMessage>, AppError> {
        let token = self.access_token(account, context).await?;
        let messages = stream::iter(message_ids.iter().cloned().map(|id| {
            let token = token.clone();
            async move {
            let raw = self.get_raw_limited(account.uuid, &id, &token).await?;
            let mut message = Self::normalize(&raw)?;
            // An empty body is still a completed content fetch; avoid retrying it forever.
            if message.body_text.is_none() && message.body_html.is_none() {
                message.body_text = Some(String::new());
            }
            Ok::<_, AppError>(message)
            }
        }))
        .buffer_unordered(4)
        .try_collect::<Vec<_>>()
        .await?;
        Ok(messages)
    }

    async fn estimated_message_count(&self, account: &MailAccountRef, context: &RequestContext) -> Result<Option<u64>, AppError> {
        let token = self.access_token(account, context).await?;
        let profile = self.get_profile(&token).await?;
        Ok(profile.get("messagesTotal").and_then(Value::as_u64))
    }

    async fn sync_cursor(&self, account: &MailAccountRef, context: &RequestContext) -> Result<Option<String>, AppError> {
        let token = self.access_token(account, context).await?;
        let profile = self.get_profile(&token).await?;
        Ok(profile.get("historyId").and_then(Value::as_str).map(|id| format!("history|{id}")))
    }
}
