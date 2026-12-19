// SPDX-License-Identifier: GPL-3.0-only

use serde::{Deserialize, Serialize};

use crate::types::{Arrows, CardType, hex_digit};

pub const CARD_COUNT: usize = 100;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardSpecies {
    pub id: u8,
    pub slug: String,
    pub tier: u8,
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
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardCatalog {
    pub schema_version: u8,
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
