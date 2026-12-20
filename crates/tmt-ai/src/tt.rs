// SPDX-License-Identifier: GPL-3.0-only

use tmt_core::{CardInstance, MoveAction, Owner};

use crate::eval::Value;
use crate::fast_board::{Cell, FastBoard, Phase};

const TABLE_SIZE: usize = 1 << 16;
const TABLE_MASK: usize = TABLE_SIZE - 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Bound {
    Exact,
    Lower,
    Upper,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Entry {
    pub key: u64,
    pub depth: u8,
    pub bound: Bound,
    pub value: Value,
    pub best_action: Option<MoveAction>,
}

pub(crate) struct Table {
    entries: Box<[Option<Entry>]>,
}

impl Table {
    pub fn new() -> Self {
        Self {
            entries: vec![None; TABLE_SIZE].into_boxed_slice(),
        }
    }

    #[inline]
    pub fn probe(&self, key: u64) -> Option<Entry> {
        let entry = self.entries[(key as usize) & TABLE_MASK]?;
        (entry.key == key).then_some(entry)
    }

    #[inline]
    pub fn store(
        &mut self,
        key: u64,
        depth: u8,
        bound: Bound,
        value: Value,
        best_action: Option<MoveAction>,
    ) {
        let idx = (key as usize) & TABLE_MASK;
        let replace = match self.entries[idx] {
            None => true,
            Some(old) if old.key != key => depth >= old.depth || old.bound != Bound::Exact,
            Some(old) => {
                depth > old.depth
                    || (depth == old.depth && (bound == Bound::Exact || old.bound != Bound::Exact))
            }
        };
        if replace {
            let preserved_action = best_action.or_else(|| {
                self.entries[idx]
                    .filter(|old| old.key == key)
                    .and_then(|old| old.best_action)
            });
            self.entries[idx] = Some(Entry {
                key,
                depth,
                bound,
                value,
                best_action: preserved_action,
            });
        }
    }

    /// Reconstructs a principal variation starting from `first_action` by
    /// following TT best moves and highest-probability battle outcomes.
    pub fn extract_pv(
        &self,
        root: &FastBoard,
        first_action: MoveAction,
        max_len: usize,
    ) -> Vec<MoveAction> {
        let mut pv = Vec::with_capacity(max_len.min(16));
        pv.push(first_action);
        let mut board = root.apply(first_action);
        let mut steps = 0usize;
        while pv.len() < max_len && steps < 32 {
            steps += 1;
            match board.phase {
                Phase::Finished => break,
                Phase::Battle { .. } => {
                    let outcomes = board.battle_outcomes_stack();
                    if outcomes.len() == 0 {
                        break;
                    }
                    board = outcomes.get(0).1.clone();
                }
                Phase::Place | Phase::Select(_) => {
                    let Some(entry) = self.probe(zobrist(&board)) else {
                        break;
                    };
                    let Some(action) = entry.best_action else {
                        break;
                    };
                    let legal = board.legal_actions_stack();
                    if !legal.as_slice().contains(&action) {
                        break;
                    }
                    pv.push(action);
                    board = board.apply(action);
                }
            }
        }
        pv
    }
}

/// SplitMix64 generates a stable pseudorandom Zobrist key per feature.
pub(crate) fn mix(mut value: u64) -> u64 {
    value = value.wrapping_add(0x9e37_79b9_7f4a_7c15);
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}

fn feature(index: usize, value: u64) -> u64 {
    mix((value << 8) | index as u64)
}

fn card_key(card: CardInstance) -> u64 {
    u64::from(card.species_id)
        | (u64::from(card.arrows.0) << 8)
        | (u64::from(card.atk) << 16)
        | (u64::from(card.pdef) << 24)
        | (u64::from(card.mdef) << 32)
        | ((card.card_type as u64) << 40)
}

pub(crate) fn zobrist(board: &FastBoard) -> u64 {
    let mut hash = 0;
    for (index, cell) in board.cells.iter().enumerate() {
        let value = match cell {
            Cell::Empty => 0,
            Cell::Blocked => 1,
            Cell::Occupied(unit) => {
                (1 << 44)
                    | card_key(unit.card)
                    | ((unit.owner as u64) << 42)
                    | ((unit.origin as u64) << 43)
            }
        };
        hash ^= feature(index, value);
    }
    for owner in Owner::ALL {
        for (slot, card) in board.hands[owner.index()].iter().enumerate() {
            let value = card.map_or(0, |card| (1 << 44) | card_key(card));
            hash ^= feature(16 + owner.index() * 5 + slot, value);
        }
    }
    let phase = match board.phase {
        Phase::Place => 0,
        Phase::Select(attacker) => 1 | (u64::from(attacker) << 2),
        Phase::Battle { attacker, defender } => {
            2 | (u64::from(attacker) << 2) | (u64::from(defender) << 6)
        }
        Phase::Finished => 3,
    };
    hash ^ feature(26, phase)
        ^ feature(27, board.turn as u64)
        ^ feature(28, u64::from(board.move_index))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::belief::{Belief, seeded_rng};
    use crate::fixtures::selection_game;

    #[test]
    fn hash_includes_actor_phase_and_sampled_stats() {
        let (state, _) = selection_game();
        let view = state.bot_view(state.turn());
        let board = Belief::new(&view).sample(&mut seeded_rng(4));
        let hash = zobrist(&board);
        let mut changed = board.clone();
        changed.turn = changed.turn.flip();
        assert_ne!(zobrist(&changed), hash);
        changed = board.clone();
        changed.phase = Phase::Select(0);
        assert_ne!(zobrist(&changed), hash);
        changed = board.clone();
        changed.hands[0][0].as_mut().unwrap().atk ^= 1;
        assert_ne!(zobrist(&changed), hash);

        let mut table = Table::new();
        let val = Value { cp: 42.0, win: 0.6 };
        let mv = MoveAction::PlaceCard {
            hand_slot: 0,
            pos: 5,
        };
        table.store(hash, 3, Bound::Exact, val, Some(mv));
        let hit = table.probe(hash).expect("TT hit");
        assert_eq!(hit.depth, 3);
        assert_eq!(hit.bound, Bound::Exact);
        assert_eq!(hit.value.cp, 42.0);
        assert_eq!(hit.best_action, Some(mv));
        // Shallower entry should not overwrite deeper entry for same key.
        table.store(hash, 1, Bound::Lower, Value { cp: 10.0, win: 0.5 }, None);
        let hit2 = table.probe(hash).expect("TT hit preserved");
        assert_eq!(hit2.depth, 3);
        assert_eq!(hit2.bound, Bound::Exact);
        assert_eq!(hit2.best_action, Some(mv));
    }
}
