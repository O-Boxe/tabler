use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MailAccountRef {
    pub uuid: Uuid,
    pub provider_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MailProviderInfo {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub authentication: Vec<MailAuthenticationMethod>,
    pub capabilities: MailCapabilities,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MailAuthenticationMethod {
    OAuth2,
    ImapSmtp,
    ApiToken,
    ApplicationPassword,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MailCapabilities {
    pub folders: bool,
    pub list_messages: bool,
    pub read_message: bool,
    pub send_message: bool,
    pub reply: bool,
    pub forward: bool,
    pub attachments: bool,
    pub search: bool,
    pub flags: bool,
    pub move_messages: bool,
    pub delete_messages: bool,
    pub drafts: bool,
    pub labels: bool,
    pub contacts: bool,
    pub calendar: bool,
    pub webhooks: bool,
    pub incremental_sync: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MailFolder {
    pub id: String,
    pub name: String,
    pub path: Option<String>,
    pub kind: Option<String>,
    pub unread_count: Option<u64>,
    pub total_count: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MailAddress {
    pub name: Option<String>,
    pub email: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MailAttachment {
    pub id: String,
    pub filename: String,
    pub content_type: Option<String>,
    pub size: Option<u64>,
    pub is_inline: bool,
    pub content_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MailMessageSummary {
    pub id: String,
    pub thread_id: Option<String>,
    pub folder_id: Option<String>,
    pub subject: Option<String>,
    pub from: Option<MailAddress>,
    pub to: Vec<MailAddress>,
    pub received_at: Option<String>,
    pub snippet: Option<String>,
    pub is_read: bool,
    pub is_starred: bool,
    pub has_attachments: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MailMessage {
    #[serde(flatten)]
    pub summary: MailMessageSummary,
    pub cc: Vec<MailAddress>,
    pub bcc: Vec<MailAddress>,
    pub reply_to: Vec<MailAddress>,
    pub body_text: Option<String>,
    pub body_html: Option<String>,
    pub headers: Option<Value>,
    pub attachments: Vec<MailAttachment>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MailMessageQuery {
    pub folder_id: Option<String>,
    pub search: Option<String>,
    #[serde(default)]
    pub unread_only: bool,
    pub page_token: Option<String>,
    pub limit: Option<u16>,
    pub after: Option<String>,
    pub before: Option<String>,
    /// Match sender, recipient or copied participant addresses/names.
    pub participant: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
    pub has_attachments: Option<bool>,
    #[serde(default)]
    pub starred_only: bool,
    #[serde(default)]
    pub important_only: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MailMessagePage {
    pub items: Vec<MailMessageSummary>,
    pub next_page_token: Option<String>,
    pub total_estimate: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MailSendRequest {
    pub to: Vec<MailAddress>,
    pub cc: Vec<MailAddress>,
    pub bcc: Vec<MailAddress>,
    pub subject: String,
    pub body_text: Option<String>,
    pub body_html: Option<String>,
    pub reply_to_message_id: Option<String>,
    pub thread_id: Option<String>,
    pub attachments: Vec<MailAttachmentUpload>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MailAttachmentUpload {
    #[serde(default)]
    pub file_uuid: Option<Uuid>,
    #[serde(default)]
    pub filename: String,
    #[serde(default)]
    pub content_type: Option<String>,
    /// Base64-encoded payload; transport adapters may replace this with streamed uploads later.
    #[serde(default)]
    pub content_base64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MailSendResult {
    pub message_id: String,
    pub thread_id: Option<String>,
    pub accepted: bool,
    #[serde(default)]
    pub saved_to_sent: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MailConnectionTest {
    pub connected: bool,
    pub email: Option<String>,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MailSyncCursor {
    pub account_uuid: Uuid,
    pub cursor: Option<String>,
}
