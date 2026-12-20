// SPDX-License-Identifier: GPL-3.0-only

use serde::{Deserialize, Serialize};

use crate::rng::Mulberry32;
use crate::types::{Arrows, CardType, hex_digit};

pub const CARD_COUNT: usize = 100;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardSpecies {
    pub id: u8,
    pub slug: String,
    pub tier: u8,
    pub rarity: u8,
    pub default_atk: u8,
    pub max_atk: u8,
    pub default_pdef: u8,
    pub max_pdef: u8,
    pub default_mdef: u8,
    pub max_mdef: u8,
    pub base_type: CardType,
    pub sprite_key: String,
}

impl CardSpecies {
    pub const fn instantiate(&self, arrows: Arrows) -> CardInstance {
        CardInstance {
            species_id: self.id,
            arrows,
            atk: self.default_atk,
            pdef: self.default_pdef,
            mdef: self.default_mdef,
            card_type: self.base_type,
        }
    }

    /// Generate a card using the original stat, arrow and initial type rolls.
    pub fn roll_instance(&self, rng: &mut Mulberry32) -> CardInstance {
        fn roll_stat(max: u8, rng: &mut Mulberry32) -> u8 {
            let half = max >> 1;
            if half == 0 {
                0
            } else {
                half + rng.next_u32_bound(u32::from(half)) as u8
            }
        }

        let atk = roll_stat(self.max_atk, rng);
        let pdef = roll_stat(self.max_pdef, rng);
        let mdef = roll_stat(self.max_mdef, rng);
        let count = match rng.next_u32_bound(100) {
            0 => 0,
            1..=8 => 1,
            9..=33 => 2,
            34..=64 => 3,
            65..=82 => 4,
            83..=91 => 5,
            92..=96 => 6,
            97..=98 => 7,
            _ => 8,
        };
        let mut arrows = 0u8;
        while arrows.count_ones() < count {
            arrows |= 1 << (rng.next_u32() & 7);
        }
        let card_type = if rng.next_u32() & 0x7F == 0 {
            CardType::X
        } else {
            self.base_type
        };
        CardInstance {
            species_id: self.id,
            arrows: Arrows(arrows),
            atk,
            pdef,
            mdef,
            card_type,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardStatProvenance {
    pub value_table: String,
    pub value_source: String,
    pub raw_asset_verified: bool,
    pub default_rule: String,
    pub rarity_source: String,
    pub sprite_key_rule: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardCatalog {
    pub schema_version: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stat_provenance: Option<CardStatProvenance>,
    pub cards: Vec<CardSpecies>,
}

impl CardCatalog {
    pub fn get(&self, id: u8) -> Option<&CardSpecies> {
        self.cards.iter().find(|card| card.id == id)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CardInstance {
    pub species_id: u8,
    pub arrows: Arrows,
    pub atk: u8,
    pub pdef: u8,
    pub mdef: u8,
    pub card_type: CardType,
}

impl CardInstance {
    pub fn max_stat(self) -> u8 {
        self.atk.max(self.pdef).max(self.mdef)
    }

    pub fn min_stat(self) -> u8 {
        self.atk.min(self.pdef).min(self.mdef)
    }

    pub const fn hex_stats(self) -> [char; 4] {
        [
            hex_digit(self.atk),
            self.card_type.as_char(),
            hex_digit(self.pdef),
            hex_digit(self.mdef),
        ]
    }

    pub fn display_code(self) -> String {
        self.hex_stats().into_iter().collect()
    }
}
