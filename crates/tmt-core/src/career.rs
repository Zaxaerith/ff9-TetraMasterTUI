// SPDX-License-Identifier: GPL-3.0-only

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::cards::{CARD_COUNT, CardInstance, CardSpecies};
use crate::rng::Mulberry32;
pub use crate::rules::upgrade_card_type;
use crate::state::{HAND_SIZE, MatchError, MatchPhase, MatchState};
use crate::types::{CardOrigin, CardType, Owner};

pub const INVENTORY_CAP: usize = 100;
pub const COLLECTOR_MAX: u16 = 1700;

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum CareerError {
    #[error("discard at least {required} cards before continuing")]
    DiscardRequired { required: usize },
    #[error("invalid or repeated inventory index {0}")]
    InvalidIndex(usize),
    #[error("inventory card at index {0} differs from the original played card")]
    HandMismatch(usize),
    #[error("missing species {0}")]
    MissingSpecies(u8),
    #[error("a drawn match must be replayed before settlement")]
    DrawRematch,
    #[error(transparent)]
    Match(#[from] MatchError),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Vec<CardInstance>", into = "Vec<CardInstance>")]
pub struct Inventory {
    cards: Vec<CardInstance>,
}

impl Inventory {
    pub fn new(cards: Vec<CardInstance>) -> Result<Self, CareerError> {
        let mut inventory = Self { cards: Vec::new() };
        inventory.acquire(&cards, &[])?;
        Ok(inventory)
    }

    pub fn cards(&self) -> &[CardInstance] {
        &self.cards
    }

    pub fn collector_level(&self) -> CollectorLevel {
        collector_level(&self.cards)
    }

    /// Discard indices refer to the concatenation of current and incoming cards.
    /// The inventory is replaced only after the entire selection is valid.
    pub fn acquire(
        &mut self,
        incoming: &[CardInstance],
        discard: &[usize],
    ) -> Result<(), CareerError> {
        let mut cards = self.cards.clone();
        cards.extend_from_slice(incoming);
        self.replace_after_discards(cards, discard)
    }

    /// Settle both growth and ownership changes in one inventory transaction.
    /// Discard indices refer to the retained cards followed by acquired prizes.
    pub fn settle(
        &mut self,
        side: Owner,
        played_indices: [usize; HAND_SIZE],
        settlement: &MatchSettlement,
        discard: &[usize],
    ) -> Result<(), CareerError> {
        let mut cards = self.cards.clone();
        let mut lost = Vec::new();
        for (slot, index) in played_indices.into_iter().enumerate() {
            if played_indices[..slot].contains(&index) || index >= cards.len() {
                return Err(CareerError::InvalidIndex(index));
            }
            if cards[index] != settlement.before[side.index()][slot] {
                return Err(CareerError::HandMismatch(index));
            }
            cards[index] = settlement.after[side.index()][slot];
            if settlement.prizes.contains(&CardOrigin {
                owner: side,
                hand_slot: slot as u8,
            }) {
                lost.push(index);
            }
        }
        lost.sort_unstable_by(|a, b| b.cmp(a));
        for index in lost {
            cards.remove(index);
        }
        if side == settlement.winner {
            cards.extend(settlement.prizes.iter().map(|origin| {
                settlement.after[origin.owner.index()][usize::from(origin.hand_slot)]
            }));
        }
        self.replace_after_discards(cards, discard)
    }

    fn replace_after_discards(
        &mut self,
        mut cards: Vec<CardInstance>,
        discard: &[usize],
    ) -> Result<(), CareerError> {
        let mut indices = discard.to_vec();
        indices.sort_unstable();
        for (i, &index) in indices.iter().enumerate() {
            if index >= cards.len() || (i > 0 && index == indices[i - 1]) {
                return Err(CareerError::InvalidIndex(index));
            }
        }
        let required = cards.len().saturating_sub(INVENTORY_CAP);
        if indices.len() < required {
            return Err(CareerError::DiscardRequired { required });
        }
        for index in indices.into_iter().rev() {
            cards.remove(index);
        }
        self.cards = cards;
        Ok(())
    }
}

impl TryFrom<Vec<CardInstance>> for Inventory {
    type Error = CareerError;

    fn try_from(cards: Vec<CardInstance>) -> Result<Self, Self::Error> {
        Self::new(cards)
    }
}

impl From<Inventory> for Vec<CardInstance> {
    fn from(inventory: Inventory) -> Self {
        inventory.cards
    }
}

pub fn grow_card(card: &mut CardInstance, species: &CardSpecies, rng: &mut Mulberry32) {
    let (stat, max) = match rng.next_u32_bound(3) {
        0 => (&mut card.atk, species.max_atk),
        1 => (&mut card.pdef, species.max_pdef),
        _ => (&mut card.mdef, species.max_mdef),
    };
    *stat = stat.saturating_add(1).min(max);
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchSettlement {
    winner: Owner,
    before: [[CardInstance; HAND_SIZE]; 2],
    after: [[CardInstance; HAND_SIZE]; 2],
    prizes: Vec<CardOrigin>,
}

impl MatchSettlement {
    /// Roll post-match progression once, then reuse the settlement if the
    /// winner has to select cards to discard before accepting the prizes.
    pub fn new(
        state: &MatchState,
        prize_selection: Option<u8>,
        species: &[CardSpecies],
        rng: &mut Mulberry32,
    ) -> Result<Self, CareerError> {
        let MatchPhase::Finished(outcome) = state.phase() else {
            return Err(MatchError::MatchNotFinished.into());
        };
        let winner = outcome.winner().ok_or(CareerError::DrawRematch)?;
        let prizes = state
            .prizes(prize_selection)?
            .into_iter()
            .map(|card| card.origin)
            .collect();
        let before = Owner::ALL.map(|owner| state.original_hand(owner));
        let mut after = Owner::ALL.map(|owner| state.current_hand(owner));
        let mut next_rng = *rng;
        for card in &mut after[winner.index()] {
            let definition = species
                .iter()
                .find(|definition| definition.id == card.species_id)
                .ok_or(CareerError::MissingSpecies(card.species_id))?;
            grow_card(card, definition, &mut next_rng);
        }
        *rng = next_rng;
        Ok(Self {
            winner,
            before,
            after,
            prizes,
        })
    }

    pub const fn winner(&self) -> Owner {
        self.winner
    }

    pub fn grown_hand(&self, side: Owner) -> &[CardInstance; HAND_SIZE] {
        &self.after[side.index()]
    }

    pub fn prizes(&self) -> &[CardOrigin] {
        &self.prizes
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct CollectorLevel {
    pub points: u16,
    pub rank_number: u8,
    pub rank: &'static str,
}

impl CollectorLevel {
    pub fn from_points(points: u16) -> Self {
        assert!(points <= COLLECTOR_MAX);
        let (index, &(_, rank)) = COLLECTOR_RANKS
            .iter()
            .enumerate()
            .rev()
            .find(|(_, (threshold, _))| points >= *threshold)
            .expect("rank starting at zero");
        Self {
            points,
            rank_number: index as u8 + 1,
            rank,
        }
    }

    /// The PS1 menu passes index 32 to its text table at exactly 1700 points.
    /// The intended title has index 31.
    pub const fn ps1_text_index(self) -> u8 {
        if self.points == COLLECTOR_MAX {
            32
        } else {
            self.rank_number - 1
        }
    }
}

const COLLECTOR_RANKS: [(u16, &str); 32] = [
    (0, "Beginner"),
    (300, "Novice"),
    (400, "Player"),
    (500, "Senior"),
    (600, "Fan"),
    (700, "Leader"),
    (800, "Coach"),
    (900, "Advisor"),
    (1000, "Director"),
    (1100, "Dealer"),
    (1200, "Trader"),
    (1250, "Commander"),
    (1300, "Doctor"),
    (1320, "Professor"),
    (1330, "Veteran"),
    (1340, "Freak"),
    (1350, "Champion"),
    (1360, "Analyst"),
    (1370, "General"),
    (1380, "Expert"),
    (1390, "Shark"),
    (1400, "Specialist"),
    (1420, "Elder"),
    (1470, "Dominator"),
    (1510, "Maestro"),
    (1550, "King"),
    (1600, "Wizard"),
    (1650, "Authority"),
    (1680, "Emperor"),
    (1690, "Pro"),
    (1698, "Master"),
    (1700, "The Collector"),
];

pub fn collector_level(cards: &[CardInstance]) -> CollectorLevel {
    assert!(cards.len() <= INVENTORY_CAP);
    let mut species = [false; CARD_COUNT];
    let mut arrows = [false; 256];
    let mut points = 0;
    for card in cards {
        species[usize::from(card.species_id)] = true;
        arrows[usize::from(card.arrows.0)] = true;
        points += match card.card_type {
            CardType::P | CardType::M => 0,
            CardType::X => 1,
            CardType::A => 2,
        };
    }
    points += 10 * species.iter().filter(|&&seen| seen).count() as u16;
    points += 5 * arrows.iter().filter(|&&seen| seen).count() as u16;
    CollectorLevel::from_points(points)
}
