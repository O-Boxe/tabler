use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use uuid::Uuid;

fn deserialize_nullable_value<'de, D>(deserializer: D) -> Result<Option<Option<Value>>, D::Error>
where
    D: Deserializer<'de>,
{
    Option::<Value>::deserialize(deserializer).map(Some)
}

#[derive(Debug, Deserialize)]
pub struct CreateConversationRequest {
    pub title: Option<String>,
    pub provider_id: Option<String>,
    pub model_id: Option<String>,
    pub system_instruction: Option<Value>,
    pub generation_config: Option<Value>,
    pub metadata: Option<Value>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateConversationRequest {
    pub title: Option<String>,
    pub status: Option<String>,
    pub provider_id: Option<Option<String>>,
    pub model_id: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_nullable_value")]
    pub system_instruction: Option<Option<Value>>,
    pub generation_config: Option<Value>,
    pub metadata: Option<Value>,
}

#[derive(Debug, Deserialize)]
pub struct CreateMessageRequest {
    pub role: Option<String>,
    pub content: Value,
    pub parent_message_uuid: Option<Uuid>,
    pub provider_id: Option<String>,
    pub model_id: Option<String>,
    pub status: Option<String>,
    pub metadata: Option<Value>,
    pub regenerate_message_uuid: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct MessagePagination {
    pub before_sequence: Option<i64>,
    pub limit: Option<u64>,
}

#[derive(Debug, Serialize)]
pub struct ConversationListItem {
    pub uuid: Uuid,
    pub title: String,
    pub status: String,
    pub provider_id: Option<String>,
    pub model_id: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}
