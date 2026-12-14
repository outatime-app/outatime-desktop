//! The providers this build knows, by kind.

use std::collections::HashMap;
use std::sync::Arc;

use crate::google::GoogleProvider;
use crate::ics::IcsProvider;
use crate::model::ProviderKind;
use crate::provider::Provider;

pub struct Registry(HashMap<ProviderKind, Arc<dyn Provider>>);

impl Registry {
    pub fn new(http: &reqwest::Client) -> Self {
        let all: Vec<Arc<dyn Provider>> = vec![Arc::new(GoogleProvider::new(http.clone())), Arc::new(IcsProvider::new(http.clone()))];
        Registry(all.into_iter().map(|p| (p.kind(), p)).collect())
    }

    /// A registry of the given providers (tests bring their own).
    #[cfg(test)]
    pub fn with(providers: Vec<Arc<dyn Provider>>) -> Self {
        Registry(providers.into_iter().map(|p| (p.kind(), p)).collect())
    }

    pub fn get(&self, kind: ProviderKind) -> Option<Arc<dyn Provider>> {
        self.0.get(&kind).cloned()
    }
}
