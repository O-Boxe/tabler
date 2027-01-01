use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::mail::types::MailAddress;

/// Canonical address role used in the local mail index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MailParticipantRole {
    From,
    To,
    Cc,
    Bcc,
    ReplyTo,
}

impl MailParticipantRole {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::From => "from",
            Self::To => "to",
            Self::Cc => "cc",
            Self::Bcc => "bcc",
            Self::ReplyTo => "reply_to",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NormalizedMailParticipant {
    pub role: MailParticipantRole,
    pub address: MailAddress,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NormalizedMailAttachment {
    pub provider_attachment_id: Option<String>,
    pub filename: String,
    pub mime_type: Option<String>,
    pub size_bytes: Option<i64>,
    pub content_id: Option<String>,
    pub is_inline: bool,
    pub metadata: Value,
}

/// Canonical message payload accepted by the indexing layer, independent from
/// Gmail, Microsoft Graph or IMAP's transport-specific message representations.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NormalizedMailMessage {
    pub provider_message_id: String,
    pub provider_thread_id: Option<String>,
    pub internet_message_id: Option<String>,
    pub subject: Option<String>,
    pub from: Option<MailAddress>,
    pub to: Vec<MailAddress>,
    pub cc: Vec<MailAddress>,
    pub bcc: Vec<MailAddress>,
    pub reply_to: Vec<MailAddress>,
    pub body_text: Option<String>,
    pub body_html: Option<String>,
    pub snippet: Option<String>,
    pub received_at: Option<chrono::DateTime<chrono::FixedOffset>>,
    pub sent_at: Option<chrono::DateTime<chrono::FixedOffset>>,
    pub is_read: bool,
    pub is_starred: bool,
    pub is_important: bool,
    pub headers: Value,
    pub attachments: Vec<NormalizedMailAttachment>,
    pub folder_provider_ids: Vec<String>,
}

impl NormalizedMailMessage {
    pub fn participants(&self) -> Vec<NormalizedMailParticipant> {
        let mut participants = Vec::new();
        if let Some(address) = &self.from {
            participants.push(NormalizedMailParticipant { role: MailParticipantRole::From, address: address.clone() });
        }
        for address in &self.to {
            participants.push(NormalizedMailParticipant { role: MailParticipantRole::To, address: address.clone() });
        }
        for address in &self.cc {
            participants.push(NormalizedMailParticipant { role: MailParticipantRole::Cc, address: address.clone() });
        }
        for address in &self.bcc {
            participants.push(NormalizedMailParticipant { role: MailParticipantRole::Bcc, address: address.clone() });
        }
        for address in &self.reply_to {
            participants.push(NormalizedMailParticipant { role: MailParticipantRole::ReplyTo, address: address.clone() });
        }
        participants
    }
}

/// Produces a stable local UUID for a message record when one is first indexed.
pub fn new_message_uuid() -> Uuid {
    Uuid::new_v4()
}

/// Normalizes an address for case-insensitive participant lookup.
pub fn normalize_email(email: &str) -> String {
    email.trim().to_lowercase()
}
