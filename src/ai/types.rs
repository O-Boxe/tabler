//! Provider-neutral request and response types shared by every AI integration.
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AiModel {
    pub id: String,
    pub name: Option<String>,
    pub description: Option<String>,
    pub input_token_limit: Option<u64>,
    pub output_token_limit: Option<u64>,
    #[serde(default)]
    pub capabilities: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiMessage {
    pub role: String,
    /// Provider-neutral content. Usually text, but may contain structured multimodal parts.
    pub content: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AiRequest {
    pub model: Option<String>,
    pub messages: Vec<AiMessage>,
    pub system_instruction: Option<Value>,
    pub generation_config: Option<Value>,
    /// Provider-specific options only; shared orchestration must not inspect this field.
    #[serde(default)]
    pub provider_options: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AiUsage {
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub total_tokens: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AiToolCall {
    pub name: String,
    pub arguments: Value,
    pub result: Option<Value>,
    pub status: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiResponse {
    pub messages: Vec<AiMessage>,
    pub model: Option<String>,
    pub finish_reason: Option<String>,
    pub usage: Option<AiUsage>,
    /// Original provider response retained for diagnostics and advanced clients.
    pub provider_response: Value,
    #[serde(default)]
    pub tool_calls: Vec<AiToolCall>,
}
