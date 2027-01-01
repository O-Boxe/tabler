//! Shared AI tool catalogue and provider registry.
use std::{collections::HashMap, sync::Arc};

use sea_orm::DatabaseConnection;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{context::RequestContext, error::AppError};

use super::provider::AiProvider;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiToolDefinition {
    pub name: String,
    pub description: String,
    /// Standard JSON Schema (lowercase types), independent of provider API formats.
    pub parameters: Value,
}

#[derive(Default, Clone)]
pub struct AiToolRegistry;

impl AiToolRegistry {
    pub fn definitions(&self) -> Vec<AiToolDefinition> {
        super::tools::definitions()
    }

    pub async fn execute(
        &self,
        db: &DatabaseConnection,
        context: &RequestContext,
        name: &str,
        arguments: &Value,
    ) -> Result<Value, AppError> {
        super::tools::execute(db, context, name, arguments).await
    }
}


#[derive(Clone, Default)]
pub struct AiProviderRegistry {
    providers: HashMap<String, Arc<dyn AiProvider>>,
}

impl AiProviderRegistry {
    pub fn register<P: AiProvider + 'static>(&mut self, provider: P) {
        self.providers.insert(provider.id().to_string(), Arc::new(provider));
    }

    pub fn get(&self, id: &str) -> Option<Arc<dyn AiProvider>> {
        self.providers.get(id).cloned()
    }

    pub fn ids(&self) -> Vec<String> {
        let mut ids = self.providers.keys().cloned().collect::<Vec<_>>();
        ids.sort();
        ids
    }
}
