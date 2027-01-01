//! Runtime registry of mail provider adapters.
use std::{collections::HashMap, sync::Arc};

use super::provider::MailProvider;

#[derive(Clone, Default)]
pub struct MailProviderRegistry {
    providers: HashMap<String, Arc<dyn MailProvider>>,
}

impl MailProviderRegistry {
    pub fn register<P: MailProvider + 'static>(&mut self, provider: P) {
        self.register_shared(Arc::new(provider));
    }

    pub fn register_shared(&mut self, provider: Arc<dyn MailProvider>) {
        self.providers.insert(provider.info().id, provider);
    }

    pub fn get(&self, id: &str) -> Option<Arc<dyn MailProvider>> {
        self.providers.get(id).cloned()
    }

    pub fn list(&self) -> Vec<super::types::MailProviderInfo> {
        let mut providers = self.providers.values().map(|provider| provider.info()).collect::<Vec<_>>();
        providers.sort_by(|a, b| a.id.cmp(&b.id));
        providers
    }
}
