//! The providers this build knows, by kind.

pub mod provider;
pub mod google;
pub mod ics;
pub mod ical;
pub mod microsoft;
pub mod oauth;
pub mod secrets;
pub mod http;
pub mod sync;

use std::collections::HashMap;
use std::sync::Arc;

use crate::providers::google::GoogleProvider;
use crate::providers::ics::IcsProvider;
use crate::providers::microsoft::MicrosoftProvider;
use crate::model::ProviderKind;
use crate::providers::provider::Provider;

pub struct Registry(HashMap<ProviderKind, Arc<dyn Provider>>);

impl Registry {
    pub fn new(http: &reqwest::Client) -> Self {
        let all: Vec<Arc<dyn Provider>> = vec![Arc::new(GoogleProvider::new(http.clone())), Arc::new(IcsProvider::new(http.clone())), Arc::new(MicrosoftProvider::new(http.clone()))];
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
