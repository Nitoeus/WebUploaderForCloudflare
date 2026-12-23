use std::collections::BTreeMap;

use serde::Serialize;

/// A user-facing message. The interface translates `key` from `ui/locales/*.json`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Message {
    pub key: &'static str,
    pub params: BTreeMap<&'static str, String>,
}

pub type Result<T> = std::result::Result<T, Message>;

impl Message {
    pub fn new(key: &'static str) -> Self {
        Self { key, params: BTreeMap::new() }
    }

    pub fn with(mut self, name: &'static str, value: impl ToString) -> Self {
        self.params.insert(name, value.to_string());
        self
    }
}
