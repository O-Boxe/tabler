//! IMAP adapter. Full message bodies are fetched and indexed locally.
use std::net::TcpStream;

use async_trait::async_trait;
use chrono::DateTime;
use futures_util::{stream, StreamExt, TryStreamExt};
use mailparse::{MailAddr, MailHeaderMap, ParsedMail};
use lettre::{
    message::{header::ContentType, Attachment, Mailbox, MultiPart, SinglePart},
    transport::smtp::authentication::Credentials,
    AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor,
};
use native_tls::TlsConnector;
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

#[derive(Debug, Clone, Deserialize)]
struct ImapConfig {
    imap_host: String,
    #[serde(default = "default_imap_port")]
    imap_port: u16,
    username: String,
    password: String,
    #[serde(default)]
    smtp_host: Option<String>,
    #[serde(default)]
    smtp_port: Option<u16>,
    #[serde(default = "default_smtp_security")]
    smtp_security: String,
    #[serde(default)]
    smtp_username: Option<String>,
    #[serde(default)]
    smtp_password: Option<String>,
}

fn default_imap_port() -> u16 { 993 }
fn default_smtp_security() -> String { "starttls".into() }

fn is_sent_folder_name(name: &str) -> bool {
    let normalized = name.to_ascii_lowercase().replace('_', " ");
    let leaf = normalized.rsplit(|character| character == '.' || character == '/').next().unwrap_or(&normalized).trim();
    matches!(leaf, "sent" | "sent items" | "sent messages" | "sent mail")
}

type ImapSession = imap::Session<native_tls::TlsStream<TcpStream>>;

#[derive(Clone)]
pub struct ImapProvider {
    accounts: MailAccountService,
    connections: std::sync::Arc<tokio::sync::Semaphore>,
}

impl ImapProvider {
    pub fn new(accounts: MailAccountService) -> Self {
        let max_connections = std::env::var("TABLER_IMAP_CONNECTIONS").ok()
            .and_then(|value| value.parse::<usize>().ok()).unwrap_or(8).clamp(1, 16);
        Self { accounts, connections: std::sync::Arc::new(tokio::sync::Semaphore::new(max_connections)) }
    }

    async fn config(&self, account: &MailAccountRef, context: &RequestContext) -> Result<ImapConfig, AppError> {
        let credentials = self.accounts.credentials(account.uuid, context).await?;
        serde_json::from_value(credentials).map_err(|_| AppError::Integration(
            "Mail credentials are invalid. Expected IMAP settings plus SMTP host/port/security for sending.".into()
        ))
    }

    fn connect(config: &ImapConfig) -> Result<ImapSession, String> {
        let tls = TlsConnector::builder().build().map_err(|e| e.to_string())?;
        let client = imap::connect(
            (config.imap_host.as_str(), config.imap_port),
            &config.imap_host,
            &tls,
        ).map_err(|e| format!("IMAP connection failed: {e}"))?;
        client.login(&config.username, &config.password)
            .map_err(|(e, _)| format!("IMAP authentication failed: {e}"))
    }

    fn folders(config: &ImapConfig) -> Result<Vec<String>, String> {
        let mut session = Self::connect(config)?;
        let mut folders = session.list(None, Some("*"))
            .map_err(|e| format!("Unable to list IMAP folders: {e}"))?
            .iter()
            .filter(|mailbox| !format!("{:?}", mailbox.attributes()).contains("NoSelect"))
            .map(|mailbox| mailbox.name().to_owned()).collect::<Vec<_>>();
        folders.sort_by_key(|name| (!name.eq_ignore_ascii_case("INBOX"), name.to_lowercase()));
        let _ = session.logout();
        Ok(folders)
    }

    fn decode_message_uid(message_id: &str) -> Result<(String, u32), AppError> {
        let (encoded_folder, raw_uid) = message_id.rsplit_once('|')
            .ok_or_else(|| AppError::Validation("Invalid IMAP message identifier.".into()))?;
        let folder_bytes = base64::Engine::decode(&base64::engine::general_purpose::URL_SAFE_NO_PAD, encoded_folder)
            .map_err(|_| AppError::Validation("Invalid IMAP folder identifier.".into()))?;
        let folder = String::from_utf8(folder_bytes)
            .map_err(|_| AppError::Validation("Invalid IMAP folder name.".into()))?;
        let uid = raw_uid.parse::<u32>()
            .map_err(|_| AppError::Validation("Invalid IMAP UID.".into()))?;
        Ok((folder, uid))
    }

    fn parse_addresses(value: Option<String>) -> Vec<MailAddress> {
        let Some(value) = value else { return Vec::new() };
        let Ok(addresses) = mailparse::addrparse(&value) else { return Vec::new() };
        let mut result = Vec::new();
        for address in addresses.iter() {
            match address {
                MailAddr::Single(info) => result.push(MailAddress {
                    name: info.display_name.clone(),
                    email: info.addr.clone(),
                }),
                MailAddr::Group(group) => for info in &group.addrs {
                    result.push(MailAddress { name: info.display_name.clone(), email: info.addr.clone() });
                },
            }
        }
        result
    }

    fn collect_parts(
        part: &ParsedMail<'_>,
        text: &mut Option<String>,
        html: &mut Option<String>,
        attachments: &mut Vec<NormalizedMailAttachment>,
        counter: &mut usize,
    ) {
        let disposition = part.get_content_disposition();
        let filename = disposition.params.get("filename")
            .or_else(|| part.ctype.params.get("name")).cloned();
        if !part.subparts.is_empty() {
            for child in &part.subparts {
                Self::collect_parts(child, text, html, attachments, counter);
            }
            return;
        }
        let body = part.get_body().ok();
        if let Some(filename) = filename {
            let size = part.get_body_raw().ok().map(|bytes| bytes.len() as i64);
            attachments.push(NormalizedMailAttachment {
                provider_attachment_id: Some(format!("part-{}", *counter)),
                filename,
                mime_type: Some(part.ctype.mimetype.clone()),
                size_bytes: size,
                content_id: part.headers.get_first_value("Content-ID"),
                is_inline: format!("{:?}", disposition.disposition).to_ascii_lowercase().contains("inline"),
                metadata: json!({}),
            });
            *counter += 1;
        } else if part.ctype.mimetype.eq_ignore_ascii_case("text/plain") {
            if text.is_none() { *text = body; }
        } else if part.ctype.mimetype.eq_ignore_ascii_case("text/html") {
            if html.is_none() { *html = body; }
        }
    }

    fn normalize(raw: &[u8], folder: &str, uid: u32, flags: &str) -> Result<NormalizedMailMessage, String> {
        let parsed = mailparse::parse_mail(raw).map_err(|e| format!("Invalid MIME message: {e}"))?;
        let header = |name: &str| parsed.headers.get_first_value(name);
        let from = Self::parse_addresses(header("From")).into_iter().next();
        let to = Self::parse_addresses(header("To"));
        let cc = Self::parse_addresses(header("Cc"));
        let bcc = Self::parse_addresses(header("Bcc"));
        let reply_to = Self::parse_addresses(header("Reply-To"));
        let mut body_text = None;
        let mut body_html = None;
        let mut attachments = Vec::new();
        let mut counter = 0;
        Self::collect_parts(&parsed, &mut body_text, &mut body_html, &mut attachments, &mut counter);
        let date = header("Date").and_then(|value| DateTime::parse_from_rfc2822(&value).ok());
        let subject = header("Subject");
        let message_id = header("Message-ID");
        let snippet = body_text.as_deref().or_else(|| body_html.as_deref())
            .map(|value| value.split_whitespace().collect::<Vec<_>>().join(" "))
            .map(|value| value.chars().take(240).collect::<String>());
        Ok(NormalizedMailMessage {
            provider_message_id: format!("{}|{}", base64::Engine::encode(&base64::engine::general_purpose::URL_SAFE_NO_PAD, folder), uid),
            provider_thread_id: message_id.clone(),
            internet_message_id: message_id,
            subject,
            from, to, cc, bcc, reply_to,
            body_text, body_html, snippet,
            received_at: date.clone(),
            sent_at: date,
            is_read: flags.contains("Seen"),
            is_starred: flags.contains("Flagged"),
            is_important: flags.contains("Important"),
            headers: json!({
                "date": header("Date"), "message_id": header("Message-ID"),
                "in_reply_to": header("In-Reply-To"), "references": header("References")
            }),
            attachments,
            folder_provider_ids: vec![folder.to_owned()],
        })
    }

    fn fetch_chunk(config: &ImapConfig, folder: &str, uids: &[u32]) -> Result<Vec<NormalizedMailMessage>, String> {
        if uids.is_empty() { return Ok(Vec::new()); }
        let mut session = Self::connect(config)?;
        session.select(folder).map_err(|e| format!("Unable to select {folder}: {e}"))?;
        let uid_set = uids.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
        let fetched = session.uid_fetch(&uid_set, "(UID BODY.PEEK[] FLAGS)")
            .map_err(|e| format!("Unable to fetch IMAP messages: {e}"))?;
        let mut messages = Vec::new();
        for item in fetched.iter() {
            let Some(uid) = item.uid else { continue };
            let Some(body) = item.body() else { continue };
            let flags = format!("{:?}", item.flags());
            messages.push(Self::normalize(body, folder, uid, &flags)?);
        }
        drop(fetched);
        let _ = session.logout();
        Ok(messages)
    }

    fn provider_error(error: impl std::fmt::Display) -> AppError {
        AppError::Integration(format!("IMAP: {error}"))
    }
}

#[async_trait]
impl MailProvider for ImapProvider {
    fn info(&self) -> MailProviderInfo {
        MailProviderInfo {
            id: "imap".into(),
            name: "IMAP".into(),
            description: Some("IMAP over TLS with full local message indexing.".into()),
            authentication: vec![MailAuthenticationMethod::ImapSmtp, MailAuthenticationMethod::ApplicationPassword],
            capabilities: MailCapabilities {
                folders: true, list_messages: true, read_message: true, search: true,
                send_message: true, attachments: true,
                incremental_sync: true,
                ..Default::default()
            },
        }
    }

    fn index_strategy(&self) -> crate::mail::provider::MailIndexStrategy {
        crate::mail::provider::MailIndexStrategy::Full
    }

    async fn test_connection(&self, account: &MailAccountRef, context: &RequestContext) -> Result<MailConnectionTest, AppError> {
        let config = self.config(account, context).await?;
        let email = config.username.clone();
        tokio::task::spawn_blocking(move || {
            let mut session = Self::connect(&config).map_err(Self::provider_error)?;
            let _ = session.logout();
            Ok(MailConnectionTest { connected: true, email: Some(email), message: Some("Connexion IMAP sécurisée active.".into()) })
        }).await.map_err(Self::provider_error)?
    }

    async fn list_folders(&self, account: &MailAccountRef, context: &RequestContext) -> Result<Vec<MailFolder>, AppError> {
        let config = self.config(account, context).await?;
        tokio::task::spawn_blocking(move || {
            Self::folders(&config).map_err(Self::provider_error).map(|names| names.into_iter().map(|name| MailFolder {
                id: name.clone(), name: name.clone(), path: Some(name), kind: None,
                unread_count: None, total_count: None,
            }).collect())
        }).await.map_err(Self::provider_error)?
    }

    async fn list_messages(&self, account: &MailAccountRef, query: MailMessageQuery, context: &RequestContext) -> Result<MailMessagePage, AppError> {
        let batch = self.fetch_sync_batch(account, query.page_token.as_deref(), query.limit.unwrap_or(100), context).await?;
        let items = batch.messages.into_iter().map(|message| MailMessageSummary {
            id: message.provider_message_id, thread_id: message.provider_thread_id,
            folder_id: message.folder_provider_ids.first().cloned(), subject: message.subject,
            from: message.from, to: message.to,
            received_at: message.received_at.map(|date| date.to_rfc3339()),
            snippet: message.snippet, is_read: message.is_read, is_starred: message.is_starred,
            has_attachments: !message.attachments.is_empty(),
        }).collect();
        Ok(MailMessagePage { items, next_page_token: batch.next_cursor, total_estimate: None })
    }

    async fn get_message(&self, account: &MailAccountRef, message_id: &str, context: &RequestContext) -> Result<MailMessage, AppError> {
        let (folder_encoded, uid) = message_id.rsplit_once('|')
            .ok_or_else(|| AppError::Validation("Invalid IMAP message identifier.".into()))?;
        let folder = base64::Engine::decode(&base64::engine::general_purpose::URL_SAFE_NO_PAD, folder_encoded)
            .map_err(|_| AppError::Validation("Invalid IMAP folder identifier.".into()))?;
        let folder = String::from_utf8(folder).map_err(|_| AppError::Validation("Invalid IMAP folder identifier.".into()))?;
        let uid = uid.parse::<u32>().map_err(|_| AppError::Validation("Invalid IMAP UID.".into()))?;
        let config = self.config(account, context).await?;
        let message = tokio::task::spawn_blocking(move || Self::fetch_chunk(&config, &folder, &[uid])
            .map_err(Self::provider_error)?.into_iter().next()
            .ok_or_else(|| AppError::RecordRestricted)).await.map_err(Self::provider_error)??;
        let attachments: Vec<MailAttachment> = message.attachments.iter().enumerate().map(|(index, attachment)| MailAttachment {
            id: attachment.provider_attachment_id.clone().unwrap_or_else(|| format!("part-{index}")),
            filename: attachment.filename.clone(), content_type: attachment.mime_type.clone(),
            size: attachment.size_bytes.and_then(|size| u64::try_from(size).ok()),
            is_inline: attachment.is_inline, content_id: attachment.content_id.clone(),
        }).collect();
        Ok(MailMessage {
            summary: MailMessageSummary {
                id: message.provider_message_id, thread_id: message.provider_thread_id,
                folder_id: message.folder_provider_ids.first().cloned(), subject: message.subject,
                from: message.from, to: message.to,
                received_at: message.received_at.map(|date| date.to_rfc3339()),
                snippet: message.snippet, is_read: message.is_read, is_starred: message.is_starred,
                has_attachments: !attachments.is_empty(),
            },
            cc: message.cc, bcc: message.bcc, reply_to: message.reply_to,
            body_text: message.body_text, body_html: message.body_html,
            headers: Some(message.headers), attachments,
        })
    }

    async fn estimated_message_count(&self, account: &MailAccountRef, context: &RequestContext) -> Result<Option<u64>, AppError> {
        let config = self.config(account, context).await?;
        tokio::task::spawn_blocking(move || {
            let mut session = Self::connect(&config).map_err(Self::provider_error)?;
            let folders = session.list(None, Some("*")).map_err(Self::provider_error)?;
            let names = folders.iter()
                .filter(|mailbox| !format!("{:?}", mailbox.attributes()).contains("NoSelect"))
                .map(|mailbox| mailbox.name().to_owned())
                .collect::<Vec<_>>();
            let mut total = 0_u64;
            for name in names {
                let mailbox = session.select(&name).map_err(Self::provider_error)?;
                total = total.saturating_add(u64::from(mailbox.exists));
            }
            let _ = session.logout();
            Ok(Some(total))
        }).await.map_err(Self::provider_error)?
    }

    async fn fetch_sync_batch(&self, account: &MailAccountRef, cursor: Option<&str>, limit: u16, context: &RequestContext) -> Result<MailProviderSyncBatch, AppError> {
        let config = self.config(account, context).await?;
        let cursor_state = cursor
            .and_then(|value| value.strip_prefix("imapv1:"))
            .and_then(|value| base64::Engine::decode(&base64::engine::general_purpose::URL_SAFE_NO_PAD, value).ok())
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
            .unwrap_or_else(|| json!({ "folder_index": 0, "uids": {} }));
        let mut folder_index = cursor_state.get("folder_index").and_then(Value::as_u64).unwrap_or(0) as usize;
        let mut folder_uids = cursor_state.get("uids").and_then(Value::as_object).cloned().unwrap_or_default();
        let config_for_discovery = config.clone();
        let discovery_folder_index = folder_index;
        let discovery_folder_uids = folder_uids.clone();
        let (folders, selected_folder, uids) = tokio::task::spawn_blocking(move || {
            let mut session = Self::connect(&config_for_discovery).map_err(Self::provider_error)?;
            let mut folders = session.list(None, Some("*"))
                .map_err(Self::provider_error)?
                .iter()
                .filter(|mailbox| !format!("{:?}", mailbox.attributes()).contains("NoSelect"))
                .map(|mailbox| mailbox.name().to_owned()).collect::<Vec<_>>();
            folders.sort_by_key(|name| (!name.eq_ignore_ascii_case("INBOX"), name.to_lowercase()));
            if folders.is_empty() {
                let _ = session.logout();
                return Ok::<(Vec<String>, Option<String>, Vec<u32>), AppError>((folders, None, Vec::new()));
            }
            let folder = folders.get(discovery_folder_index).cloned().unwrap_or_else(|| folders[0].clone());
            session.select(&folder).map_err(Self::provider_error)?;
            let last_uid = discovery_folder_uids.get(&folder).and_then(Value::as_u64).unwrap_or(0) as u32;
            let found = session.uid_search("ALL").map_err(Self::provider_error)?;
            let mut uids = found.into_iter().filter(|uid| *uid > last_uid).collect::<Vec<_>>();
            uids.sort_unstable();
            let _ = session.logout();
            Ok((folders, Some(folder), uids))
        }).await.map_err(Self::provider_error)??;

        let Some(folder) = selected_folder else {
            return Ok(MailProviderSyncBatch { messages: Vec::new(), next_cursor: None, has_more: false });
        };
        let page_size = std::env::var("TABLER_IMAP_BATCH_SIZE").ok()
            .and_then(|value| value.parse::<usize>().ok())
            .unwrap_or_else(|| usize::from(limit.max(100)).saturating_mul(4)).clamp(100, 1000);
        let has_more_in_folder = uids.len() > page_size;
        let selected = uids.into_iter().take(page_size).collect::<Vec<_>>();
        let chunk_size = 25usize;
        let chunks = selected.chunks(chunk_size).map(|chunk| chunk.to_vec()).collect::<Vec<_>>();
        // Keep a small queue of pending chunks; the shared semaphore limits
        // total live IMAP sessions across all accounts and concurrent sync jobs.
        let concurrency = 16usize;
        let config = config.clone();
        let folder_for_fetch = folder.clone();
        let mut messages = stream::iter(chunks.into_iter().map(|chunk| {
            let config = config.clone();
            let folder = folder_for_fetch.clone();
            let semaphore = self.connections.clone();
            async move {
                let permit = semaphore.acquire_owned().await.map_err(Self::provider_error)?;
                tokio::task::spawn_blocking(move || {
                    let _permit = permit;
                    Self::fetch_chunk(&config, &folder, &chunk)
                })
                    .await.map_err(Self::provider_error)?
                    .map_err(Self::provider_error)
            }
        }))
        .buffer_unordered(concurrency)
        .try_collect::<Vec<_>>().await?
        .into_iter().flatten().collect::<Vec<_>>();
        messages.sort_by(|a, b| a.provider_message_id.cmp(&b.provider_message_id));

        if let Some(last) = selected.last() {
            folder_uids.insert(folder.clone(), json!(*last));
        }
        if !has_more_in_folder {
            if folder_index + 1 < folders.len() {
                folder_index += 1;
            } else {
                // A completed full pass is stored at folder zero. The next manual
                // sync starts there and only fetches UIDs newer than the saved ones.
                folder_index = 0;
            }
        }
        let next_state = json!({ "folder_index": folder_index, "uids": folder_uids });
        let encoded = serde_json::to_vec(&next_state)
            .map(|bytes| base64::Engine::encode(&base64::engine::general_purpose::URL_SAFE_NO_PAD, bytes))
            .map_err(Self::provider_error)?;
        let next_cursor = Some(format!("imapv1:{encoded}"));
        let has_more = has_more_in_folder || (folder_index != 0);
        Ok(MailProviderSyncBatch { messages, next_cursor, has_more })
    }

    async fn send_message(&self, account: &MailAccountRef, request: MailSendRequest, context: &RequestContext) -> Result<MailSendResult, AppError> {
        if request.to.is_empty() && request.cc.is_empty() && request.bcc.is_empty() {
            return Err(AppError::Validation("At least one recipient is required.".into()));
        }
        if request.body_text.is_none() && request.body_html.is_none() {
            return Err(AppError::Validation("An email body is required.".into()));
        }
        let config = self.config(account, context).await?;
        let host = config.smtp_host.clone().filter(|value| !value.trim().is_empty())
            .ok_or_else(|| AppError::Integration("SMTP host is not configured for this account.".into()))?;
        let port = config.smtp_port.unwrap_or(587);
        let username = config.smtp_username.clone().unwrap_or_else(|| config.username.clone());
        let password = config.smtp_password.clone().unwrap_or_else(|| config.password.clone());
        let security = config.smtp_security.to_ascii_lowercase();
        let from = Mailbox::new(None, username.parse().map_err(|_| AppError::Validation("Invalid SMTP sender address.".into()))?);
        let mut builder = Message::builder().from(from).subject(request.subject.clone());
        let parse_mailbox = |address: &MailAddress| -> Result<Mailbox, AppError> {
            let email = address.email.parse().map_err(|_| AppError::Validation(format!("Invalid email address: {}", address.email)))?;
            Ok(Mailbox::new(address.name.clone(), email))
        };
        for address in &request.to { builder = builder.to(parse_mailbox(address)?); }
        for address in &request.cc { builder = builder.cc(parse_mailbox(address)?); }
        for address in &request.bcc { builder = builder.bcc(parse_mailbox(address)?); }

        let body = match (request.body_text.clone(), request.body_html.clone()) {
            (Some(text), Some(html)) => MultiPart::alternative()
                .singlepart(SinglePart::plain(text))
                .singlepart(SinglePart::html(html)),
            (Some(text), None) => MultiPart::alternative().singlepart(SinglePart::plain(text)),
            (None, Some(html)) => MultiPart::alternative().singlepart(SinglePart::html(html)),
            (None, None) => unreachable!(),
        };
        let body = if request.attachments.is_empty() {
            body
        } else {
            let mut mixed = MultiPart::mixed().multipart(body);
            for attachment in &request.attachments {
                let bytes = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, &attachment.content_base64)
                    .or_else(|_| base64::Engine::decode(&base64::engine::general_purpose::URL_SAFE_NO_PAD, &attachment.content_base64))
                    .map_err(|_| AppError::Validation(format!("Attachment '{}' contains invalid base64 data.", attachment.filename)))?;
                if bytes.len() > 20 * 1024 * 1024 {
                    return Err(AppError::Validation(format!("Attachment '{}' exceeds the 20 MB limit.", attachment.filename)));
                }
                let mime = ContentType::parse(attachment.content_type.as_deref().unwrap_or("application/octet-stream"))
                    .map_err(|_| AppError::Validation("Invalid attachment MIME type.".into()))?;
                mixed = mixed.singlepart(Attachment::new(attachment.filename.clone()).body(bytes, mime));
            }
            mixed
        };
        let message_id = format!("<{}@tabler>", Uuid::new_v4());
        let message = builder.message_id(Some(message_id.clone())).multipart(body)
            .map_err(|error| AppError::Validation(format!("Could not build email: {error}")))?;
        let credentials = Credentials::new(username, password);
        let transport = match security.as_str() {
            "tls" | "ssl" => AsyncSmtpTransport::<Tokio1Executor>::relay(&host)
                .map_err(|error| AppError::Integration(format!("Invalid SMTP TLS configuration: {error}")))?
                .port(port).credentials(credentials).build(),
            "starttls" => AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&host)
                .map_err(|error| AppError::Integration(format!("Invalid SMTP STARTTLS configuration: {error}")))?
                .port(port).credentials(credentials).build(),
            "none" => AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(&host)
                .port(port).credentials(credentials).build(),
            _ => return Err(AppError::Validation("SMTP security must be 'starttls', 'tls' or 'none'.".into())),
        };
        // Keep the exact MIME payload so the successfully sent message can also
        // be appended to the server's Sent folder over IMAP.
        let sent_mime = message.formatted();
        transport.send(message).await
            .map_err(|error| AppError::Integration(format!("SMTP delivery failed: {error}")))?;

        let append_config = config.clone();
        let append_result = tokio::task::spawn_blocking(move || -> Result<(), String> {
            let mut session = Self::connect(&append_config)?;
            let folders = session.list(None, Some("*"))
                .map_err(|error| format!("Could not list IMAP folders: {error}"))?;
            // Prefer the provider's existing Sent mailbox, including
            // namespaced folders such as INBOX.Sent (common on Dovecot).
            let folder_names = folders.iter()
                .map(|mailbox| mailbox.name().to_owned())
                .collect::<Vec<_>>();
            let sent_folder = folder_names.iter()
                .find(|name| is_sent_folder_name(name) && name.eq_ignore_ascii_case("Sent"))
                .or_else(|| folder_names.iter().find(|name| is_sent_folder_name(name)))
                .cloned()
                .unwrap_or_else(|| "Sent".to_owned());
            let exists = folders.iter().any(|mailbox| mailbox.name() == sent_folder);
            drop(folders);
            if !exists {
                session.create(&sent_folder)
                    .map_err(|error| format!("Could not create IMAP Sent folder: {error}"))?;
            }
            session.append(&sent_folder, &sent_mime)
                .map_err(|error| format!("SMTP succeeded but saving to IMAP Sent failed: {error}"))?;
            let _ = session.logout();
            Ok(())
        }).await.map_err(|error| AppError::Integration(format!("IMAP Sent task failed: {error}")))?;
        let saved_to_sent = append_result.is_ok();
        if let Err(error) = append_result {
            // SMTP already accepted the message. Do not report a send failure,
            // otherwise callers may retry and send a duplicate. The result
            // exposes saved_to_sent=false so the UI can warn the user.
            eprintln!("Mail sent successfully but could not be copied to IMAP Sent: {error}");
        }

        Ok(MailSendResult { message_id, thread_id: request.thread_id, accepted: true, saved_to_sent })
    }

    async fn set_read(&self, account: &MailAccountRef, message_id: &str, is_read: bool, context: &RequestContext) -> Result<(), AppError> {
        let config = self.config(account, context).await?;
        let (folder, uid) = Self::decode_message_uid(message_id)?;
        tokio::task::spawn_blocking(move || {
            let mut session = Self::connect(&config).map_err(AppError::Integration)?;
            session.select(&folder).map_err(|error| AppError::Integration(format!("Could not select IMAP folder {folder}: {error}")))?;
            let operation = if is_read { "+FLAGS.SILENT" } else { "-FLAGS.SILENT" };
            session.uid_store(uid.to_string(), operation, vec![imap::types::Flag::Seen])
                .map_err(|error| AppError::Integration(format!("Could not update IMAP read flag: {error}")))?;
            let _ = session.logout();
            Ok(())
        }).await.map_err(|error| AppError::Integration(format!("IMAP flag task failed: {error}")))?
    }

    async fn set_starred(&self, account: &MailAccountRef, message_id: &str, is_starred: bool, context: &RequestContext) -> Result<(), AppError> {
        let config = self.config(account, context).await?;
        let (folder, uid) = Self::decode_message_uid(message_id)?;
        tokio::task::spawn_blocking(move || {
            let mut session = Self::connect(&config).map_err(AppError::Integration)?;
            session.select(&folder).map_err(|error| AppError::Integration(format!("Could not select IMAP folder {folder}: {error}")))?;
            let operation = if is_starred { "+FLAGS.SILENT" } else { "-FLAGS.SILENT" };
            session.uid_store(uid.to_string(), operation, vec![imap::types::Flag::Flagged])
                .map_err(|error| AppError::Integration(format!("Could not update IMAP starred flag: {error}")))?;
            let _ = session.logout();
            Ok(())
        }).await.map_err(|error| AppError::Integration(format!("IMAP flag task failed: {error}")))?
    }

    async fn move_message(&self, _account: &MailAccountRef, _message_id: &str, _destination_folder_id: &str, _context: &RequestContext) -> Result<(), AppError> {
        Err(AppError::Integration("IMAP message moving is not available yet.".into()))
    }

    async fn delete_message(&self, _account: &MailAccountRef, _message_id: &str, _context: &RequestContext) -> Result<(), AppError> {
        Err(AppError::Integration("IMAP message deletion is not available yet.".into()))
    }

    fn supports_account(&self, account: &MailAccountRef) -> bool {
        account.uuid != Uuid::nil() && account.provider_id == "imap"
    }
}


#[cfg(test)]
mod sent_folder_tests {
    use super::is_sent_folder_name;

    #[test]
    fn recognizes_common_sent_folder_names() {
        assert!(is_sent_folder_name("Sent"));
        assert!(is_sent_folder_name("Sent Items"));
        assert!(is_sent_folder_name("INBOX.Sent"));
        assert!(is_sent_folder_name("INBOX/Sent"));
        assert!(is_sent_folder_name("INBOX.Sent_Messages"));
        assert!(!is_sent_folder_name("INBOX"));
        assert!(!is_sent_folder_name("INBOX.Archive"));
    }
}
