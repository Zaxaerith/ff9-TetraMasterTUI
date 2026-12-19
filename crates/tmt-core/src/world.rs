// SPDX-License-Identifier: GPL-3.0-only
//! Career world definitions.

use serde::{Deserialize, Serialize};

use crate::state::HAND_SIZE;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorldCatalog {
    pub schema_version: u8,
    pub starter_deck: [u8; HAND_SIZE],
    pub start_region: String,
    pub regions: Vec<WorldRegion>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorldRegion {
    pub id: String,
    pub name_key: String,
    pub sprite_key: String,
    pub npcs: Vec<WorldNpc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorldNpc {
    pub id: String,
    pub name_key: String,
    pub card_pool: Vec<u8>,
}
