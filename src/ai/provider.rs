//! Contract every AI provider integration must implement.
use async_trait::async_trait;
use serde_json::{json, Value};

use crate::{context::RequestContext, error::AppError};

use super::{registry::AiToolRegistry, types::{AiModel, AiRequest, AiResponse}};

#[async_trait]
pub trait AiProvider: Send + Sync {
    fn id(&self) -> &'static str;

    async fn config(&self) -> Result<Value, AppError>;
    async fn save_credentials(&self, credentials: Value) -> Result<Value, AppError>;
    async fn delete_credentials(&self) -> Result<(), AppError>;
    async fn list_models(&self) -> Result<Vec<AiModel>, AppError>;
    async fn test_connection(&self) -> Result<Value, AppError>;

    async fn generate(
        &self,
        request: AiRequest,
        context: &RequestContext,
        tools: &AiToolRegistry,
    ) -> Result<AiResponse, AppError>;

    /// Generate a response while forwarding provider-neutral generation events.
    /// Providers without native streaming inherit a single final text-delta fallback.
    async fn generate_stream(
        &self,
        request: AiRequest,
        context: &RequestContext,
        tools: &AiToolRegistry,
        on_event: &mut (dyn FnMut(Value) + Send),
    ) -> Result<AiResponse, AppError> {
        let response = self.generate(request, context, tools).await?;
        for message in &response.messages {
            let text = match &message.content {
                Value::String(value) => value.clone(),
                Value::Array(parts) => parts.iter().filter_map(|part| part.get("text").and_then(Value::as_str)).collect::<String>(),
                Value::Object(object) => object.get("parts").and_then(Value::as_array).map(|parts| parts.iter().filter_map(|part| part.get("text").and_then(Value::as_str)).collect::<String>()).unwrap_or_default(),
                _ => String::new(),
            };
            if !text.is_empty() { on_event(json!({"type":"delta","text":text})); }
        }
        Ok(response)
    }
}
