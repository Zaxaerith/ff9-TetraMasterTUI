// SPDX-License-Identifier: GPL-3.0-only
//! Career world definitions.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::rng::Mulberry32;
use crate::state::HAND_SIZE;

pub const NPC_POOL_SIZE: usize = 16;
pub const PS1_CARD_POOL_WEIGHTS: [u8; NPC_POOL_SIZE] =
    [20, 20, 20, 20, 20, 20, 20, 20, 20, 20, 20, 20, 12, 2, 1, 1];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorldCatalog {
    pub schema_version: u8,
    pub starter_deck: [u8; HAND_SIZE],
    pub start_region: String,
    pub card_pool_weights: [u8; NPC_POOL_SIZE],
    pub provenance: WorldProvenance,
    pub progression: Vec<WorldProgressNode>,
    pub tournament: WorldTournament,
    pub dialogue: BTreeMap<String, WorldDialogueLine>,
    pub regions: Vec<WorldRegion>,
}

impl WorldCatalog {
    pub fn npc(&self, id: &str) -> Option<&WorldNpc> {
        self.regions
            .iter()
            .flat_map(|region| &region.npcs)
            .find(|npc| npc.id == id)
    }

    pub fn region(&self, id: &str) -> Option<&WorldRegion> {
        self.regions.iter().find(|region| region.id == id)
    }

    pub fn tournament_opponent(&self, round: u8, progress: &BTreeSet<String>) -> Option<&WorldNpc> {
        self.tournament
            .rounds
            .iter()
            .find(|entry| entry.round == round)?
            .opponent_ids
            .iter()
            .filter_map(|id| self.npc(id))
            .find(|npc| npc.is_available(progress))
    }

    /// Select one species from the 256-roll, 16-slot opponent deck table.
    pub fn draw_species(&self, npc: &WorldNpc, rng: &mut Mulberry32) -> u8 {
        let roll = rng.next_u32_bound(256) as u16;
        let mut cumulative = 0;
        npc.card_pool
            .iter()
            .zip(self.card_pool_weights)
            .find_map(|(&id, weight)| {
                cumulative += u16::from(weight);
                (roll < cumulative).then_some(id)
            })
            .expect("complete 256-roll NPC card pool")
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorldProvenance {
    pub slot_weights: String,
    pub pool_status: BTreeMap<String, String>,
    pub ai_level_status: BTreeMap<String, String>,
    pub sources: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorldProgressNode {
    pub id: String,
    pub disc: u8,
    pub name_key: String,
    pub requires: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorldDialogueLine {
    pub i18n_key: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorldRegion {
    pub id: String,
    pub name_key: String,
    pub sprite_key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub map_anchor: Option<WorldMapAnchor>,
    pub unlock: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub available_until: Option<String>,
    pub locations: Vec<WorldLocation>,
    pub npcs: Vec<WorldNpc>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorldMapAnchor {
    pub x160: u16,
    pub y90: u16,
    pub x96: u16,
    pub y54: u16,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorldLocation {
    pub id: String,
    pub name_key: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardPoolStatus {
    PublishedSlots,
    SingleSpeciesDocumented,
    EstimatedFromGuide,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiLevelStatus {
    FieldOpcodeVerified,
    Inferred,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorldNpc {
    pub id: String,
    pub name_key: String,
    pub location_id: String,
    pub unlock: String,
    pub ai_level: u8,
    pub ai_level_status: AiLevelStatus,
    pub card_pool: Vec<u8>,
    pub card_pool_status: CardPoolStatus,
    pub dialogue: BTreeMap<String, WorldDialogueLine>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub available_until: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deck_id: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opponent_id: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tournament_round: Option<u8>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requires_flags: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub excludes_flags: Vec<String>,
}

impl WorldNpc {
    pub fn is_available(&self, progress: &BTreeSet<String>) -> bool {
        progress.contains(&self.unlock)
            && self
                .available_until
                .as_ref()
                .is_none_or(|id| !progress.contains(id))
            && self.requires_flags.iter().all(|id| progress.contains(id))
            && self.excludes_flags.iter().all(|id| !progress.contains(id))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorldTournament {
    pub id: String,
    pub name_key: String,
    pub region_id: String,
    pub location_id: String,
    pub unlock: String,
    pub rounds: Vec<WorldTournamentRound>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorldTournamentRound {
    pub round: u8,
    pub opponent_ids: Vec<String>,
    pub advance_on: TournamentAdvance,
    pub completion: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TournamentAdvance {
    Win,
    DecisiveResult,
}
