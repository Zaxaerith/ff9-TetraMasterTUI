// SPDX-License-Identifier: GPL-3.0-only

use serde::{Deserialize, Serialize};

use crate::state::{
    BOARD_SIZE, Cell, Hand, MatchPhase, MatchState, MoveAction, PlacedCard, legal_moves,
};
use crate::tmpos::TMPos;
use crate::types::{Arrows, CardOrigin, CardType, Owner, StatReveals};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VisibleStat {
    pub high_nibble: u8,
    /// Observed start value when this stat explicitly participated in a battle.
    pub battle_value: Option<u8>,
    pub revealed: Option<u8>,
}

impl VisibleStat {
    pub fn hex_digit(self) -> char {
        crate::types::hex_digit(self.high_nibble << 4)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VisibleCard {
    pub species_id: u8,
    pub arrows: Arrows,
    pub card_type: CardType,
    pub atk: VisibleStat,
    pub pdef: VisibleStat,
    pub mdef: VisibleStat,
    pub min_defense: Option<u8>,
    pub min_stat: Option<u8>,
    pub max_stat: Option<u8>,
}

impl VisibleCard {
    fn project(placed: PlacedCard, side: Owner) -> Self {
        let card = placed.card;
        let high = [card.atk >> 4, card.pdef >> 4, card.mdef >> 4];
        let StatReveals {
            atk,
            pdef,
            mdef,
            min_defense,
            min_stat,
            max_stat,
        } = placed.reveals;
        let observed = [atk, pdef, mdef];
        let known = if placed.origin.owner == side {
            [Some(card.atk), Some(card.pdef), Some(card.mdef)]
        } else {
            infer_reveals(high, observed, placed.reveals)
        };
        let [atk, pdef, mdef] = std::array::from_fn(|i| VisibleStat {
            high_nibble: high[i],
            battle_value: observed[i],
            revealed: known[i],
        });
        Self {
            species_id: card.species_id,
            arrows: card.arrows,
            card_type: card.card_type,
            atk,
            pdef,
            mdef,
            min_defense,
            min_stat,
            max_stat,
        }
    }
}

/// Infer uniquely determined values using only displayed nibbles and battle
/// observations. Equal-nibble extrema may remain ambiguous.
fn infer_reveals(
    high: [u8; 3],
    observed: [Option<u8>; 3],
    reveals: StatReveals,
) -> [Option<u8>; 3] {
    let mut ranges: [(u8, u8); 3] = std::array::from_fn(|i| {
        let start = high[i] << 4;
        observed[i].map_or((start, start | 15), |value| (raw_minimum(value), value))
    });
    let extrema = [
        (reveals.min_defense, &[1usize, 2][..], true),
        (reveals.min_stat, &[0usize, 1, 2][..], true),
        (reveals.max_stat, &[0usize, 1, 2][..], false),
    ];
    loop {
        let before = ranges;
        for (value, indices, minimum) in extrema {
            if let Some(value) = value {
                let lower = raw_minimum(value);
                for &i in indices {
                    if minimum {
                        ranges[i].0 = ranges[i].0.max(lower);
                    } else {
                        ranges[i].1 = ranges[i].1.min(value);
                    }
                }
                let mut candidates = indices.iter().copied().filter(|&i| {
                    let (low, high) = ranges[i];
                    low <= value && high >= lower
                });
                if let Some(i) = candidates.next()
                    && candidates.next().is_none()
                {
                    let (low, high) = ranges[i];
                    ranges[i] = (low.max(lower), high.min(value));
                }
            }
        }
        if ranges == before {
            return ranges.map(|(low, high)| (low == high).then_some(low));
        }
    }
}

fn raw_minimum(battle_value: u8) -> u8 {
    if battle_value == 1 { 0 } else { battle_value }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VisiblePlacedCard {
    pub card: VisibleCard,
    pub origin: CardOrigin,
    pub owner: Owner,
    pub battle_won: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum VisibleCell {
    Empty,
    Blocked,
    Occupied(VisiblePlacedCard),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotView {
    pub side: Owner,
    pub board: [VisibleCell; BOARD_SIZE],
    pub turn: Owner,
    pub phase: MatchPhase,
    pub move_index: u8,
    pub my_hand: Hand,
    pub opp_hand_count: u8,
}

impl BotView {
    pub fn from_match_state(state: &MatchState, side: Owner) -> Self {
        Self {
            side,
            board: state.board().map(|cell| match cell {
                Cell::Empty => VisibleCell::Empty,
                Cell::Blocked => VisibleCell::Blocked,
                Cell::Occupied(placed) => VisibleCell::Occupied(VisiblePlacedCard {
                    card: VisibleCard::project(placed, side),
                    origin: placed.origin,
                    owner: placed.owner,
                    battle_won: placed.battle_won,
                }),
            }),
            turn: state.turn(),
            phase: state.phase().clone(),
            move_index: state.move_index(),
            my_hand: *state.hand(side),
            opp_hand_count: state.hand(side.flip()).iter().flatten().count() as u8,
        }
    }

    pub fn legal_moves(&self) -> Vec<MoveAction> {
        if self.side != self.turn {
            return Vec::new();
        }
        legal_moves(&self.phase, &self.my_hand, |pos| {
            self.board[pos] == VisibleCell::Empty
        })
    }

    pub fn score(&self) -> [u8; 2] {
        let mut score = [0; 2];
        for cell in &self.board {
            if let VisibleCell::Occupied(placed) = cell {
                score[placed.owner.index()] += 1;
            }
        }
        score
    }

    pub fn to_tmpos(&self) -> TMPos {
        TMPos::from_bot_view(self)
    }
}

impl MatchState {
    pub fn bot_view(&self, side: Owner) -> BotView {
        BotView::from_match_state(self, side)
    }
}
