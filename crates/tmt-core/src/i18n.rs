// SPDX-License-Identifier: GPL-3.0-only
//! Localization data contracts.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct I18nCatalog {
    pub schema_version: u8,
    pub locales: BTreeMap<String, BTreeMap<String, String>>,
}

impl I18nCatalog {
    pub fn get(&self, locale: &str, key: &str) -> Option<&str> {
        self.locales.get(locale)?.get(key).map(String::as_str)
    }
}
