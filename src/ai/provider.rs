//! Contract every AI provider integration must implement.
use async_trait::async_trait;
use serde_json::Value;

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
}
