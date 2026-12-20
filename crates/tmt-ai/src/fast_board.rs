// SPDX-License-Identifier: GPL-3.0-only

use tmt_core::{BOARD_SIZE, CardInstance, CardType, Hand, MoveAction, Owner};

use crate::eval::battle_win_probability;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Unit {
    pub card: CardInstance,
    pub owner: Owner,
    pub origin: Owner,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Cell {
    Empty,
    Blocked,
    Occupied(Unit),
}

impl Cell {
    pub fn unit(self) -> Option<Unit> {
        match self {
            Self::Occupied(unit) => Some(unit),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Phase {
    Place,
    Select(u8),
    Battle { attacker: u8, defender: u8 },
    Finished,
}

/// A sampled position with no access to the authoritative match RNG.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FastBoard {
    pub cells: [Cell; BOARD_SIZE],
    pub hands: [Hand; 2],
    pub turn: Owner,
    pub phase: Phase,
    pub move_index: u8,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct SmallPosList {
    items: [u8; 8],
    len: usize,
}

impl SmallPosList {
    pub fn new() -> Self {
        Self {
            items: [0; 8],
            len: 0,
        }
    }

    #[inline]
    pub fn push(&mut self, pos: u8) {
        self.items[self.len] = pos;
        self.len += 1;
    }

    #[inline]
    pub fn as_slice(&self) -> &[u8] {
        &self.items[..self.len]
    }
}

pub(crate) struct SmallActionList {
    items: [MoveAction; 80],
    len: usize,
}

impl SmallActionList {
    pub fn new() -> Self {
        Self {
            items: [MoveAction::PlaceCard {
                hand_slot: 0,
                pos: 0,
            }; 80],
            len: 0,
        }
    }

    #[inline]
    pub fn push(&mut self, action: MoveAction) {
        self.items[self.len] = action;
        self.len += 1;
    }

    #[inline]
    pub fn as_slice(&self) -> &[MoveAction] {
        &self.items[..self.len]
    }

    #[inline]
    pub fn as_mut_slice(&mut self) -> &mut [MoveAction] {
        &mut self.items[..self.len]
    }
}

pub(crate) struct BattleOutcomes {
    items: [Option<(f64, FastBoard)>; 4],
    len: usize,
}

impl BattleOutcomes {
    #[inline]
    pub fn iter(&self) -> impl Iterator<Item = &(f64, FastBoard)> {
        self.items[..self.len].iter().filter_map(Option::as_ref)
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.len
    }

    #[inline]
    pub fn get(&self, idx: usize) -> &(f64, FastBoard) {
        self.items[idx].as_ref().expect("valid outcome index")
    }
}

impl FastBoard {
    pub fn unit(&self, pos: u8) -> Unit {
        self.cells[pos as usize].unit().expect("occupied cell")
    }

    fn unit_mut(&mut self, pos: u8) -> &mut Unit {
        let Cell::Occupied(unit) = &mut self.cells[pos as usize] else {
            unreachable!("occupied cell")
        };
        unit
    }

    pub fn targets_stack(&self, attacker: u8) -> (SmallPosList, SmallPosList) {
        let unit = self.unit(attacker);
        let mut contested = SmallPosList::new();
        let mut simple = SmallPosList::new();
        for dir in unit.card.arrows.directions() {
            if let Some(pos) = dir.neighbor(attacker)
                && let Some(other) = self.cells[pos as usize].unit()
                && other.owner != unit.owner
            {
                if other.card.arrows.contains(dir.opposite()) {
                    contested.push(pos);
                } else {
                    simple.push(pos);
                }
            }
        }
        (contested, simple)
    }

    pub fn legal_actions_stack(&self) -> SmallActionList {
        let mut actions = SmallActionList::new();
        match self.phase {
            Phase::Place => {
                for (slot, card) in self.hands[self.turn.index()].iter().enumerate() {
                    if card.is_some() {
                        for (pos, cell) in self.cells.iter().enumerate() {
                            if *cell == Cell::Empty {
                                actions.push(MoveAction::PlaceCard {
                                    hand_slot: slot as u8,
                                    pos: pos as u8,
                                });
                            }
                        }
                    }
                }
            }
            Phase::Select(attacker) => {
                let (contested, _) = self.targets_stack(attacker);
                for &defender_pos in contested.as_slice() {
                    actions.push(MoveAction::SelectBattleTarget { defender_pos });
                }
            }
            _ => {}
        }
        actions
    }

    pub fn apply(&self, action: MoveAction) -> Self {
        let mut next = self.clone();
        match action {
            MoveAction::PlaceCard { hand_slot, pos } => {
                let card = next.hands[next.turn.index()][hand_slot as usize]
                    .take()
                    .expect("available hand slot");
                next.cells[pos as usize] = Cell::Occupied(Unit {
                    card,
                    owner: next.turn,
                    origin: next.turn,
                });
                next.move_index += 1;
                next.advance(pos);
            }
            MoveAction::SelectBattleTarget { defender_pos } => {
                let Phase::Select(attacker) = next.phase else {
                    unreachable!("target selection phase")
                };
                next.phase = Phase::Battle {
                    attacker,
                    defender: defender_pos,
                };
            }
        }
        next
    }

    fn advance(&mut self, attacker: u8) {
        let (contested, simple) = self.targets_stack(attacker);
        match contested.as_slice() {
            [] => {
                for &pos in simple.as_slice() {
                    self.unit_mut(pos).owner = self.turn;
                }
                self.finish_turn();
            }
            [defender] => {
                self.phase = Phase::Battle {
                    attacker,
                    defender: *defender,
                };
            }
            _ if self.turn == Owner::Player => self.phase = Phase::Select(attacker),
            slice => {
                self.phase = Phase::Battle {
                    attacker,
                    defender: *slice.last().expect("contested target"),
                };
            }
        }
    }

    fn finish_turn(&mut self) {
        if self.move_index == 10 {
            self.phase = Phase::Finished;
        } else {
            self.turn = self.turn.flip();
            self.phase = Phase::Place;
        }
    }

    /// The loser's original arrows trigger exactly one hop for either winner.
    pub fn combo_count(&self, pos: u8, card: CardInstance, owner: Owner) -> u8 {
        card.arrows
            .directions()
            .filter_map(|dir| dir.neighbor(pos))
            .filter(|&neighbor| {
                self.cells[neighbor as usize]
                    .unit()
                    .is_some_and(|other| other.owner == owner)
            })
            .count() as u8
    }

    fn capture_loser(&mut self, pos: u8) {
        let loser = self.unit(pos);
        self.unit_mut(pos).owner = loser.owner.flip();
        for neighbor in loser
            .card
            .arrows
            .directions()
            .filter_map(|dir| dir.neighbor(pos))
        {
            if self.cells[neighbor as usize]
                .unit()
                .is_some_and(|other| other.owner == loser.owner)
            {
                self.unit_mut(neighbor).owner = loser.owner.flip();
            }
        }
    }

    fn resolved_battle(&self, attacker: u8, defender: u8, won: bool, upgrade: bool) -> Self {
        let mut next = self.clone();
        let (winner, loser) = if won {
            (attacker, defender)
        } else {
            (defender, attacker)
        };
        if upgrade {
            let winner = next.unit_mut(winner);
            winner.card.card_type = promotion(winner.card.card_type)
                .expect("promotable winner")
                .0;
        }
        next.capture_loser(loser);
        if won {
            next.advance(attacker);
        } else {
            next.finish_turn();
        }
        next
    }

    /// Exact battle and immediate promotion chance branches, sorted by
    /// descending probability for optimal Star1/Star2 pruning.
    pub fn battle_outcomes_stack(&self) -> BattleOutcomes {
        let Phase::Battle { attacker, defender } = self.phase else {
            unreachable!("battle phase")
        };
        let atk = self.unit(attacker).card;
        let def = self.unit(defender).card;
        let (a, d) = tmt_core::effective_stats(atk, def);
        let win = battle_win_probability(a, d);
        let mut items: [Option<(f64, FastBoard)>; 4] = [None, None, None, None];
        let mut len = 0usize;
        for (won, probability, kind) in [
            (true, win, atk.card_type),
            (false, 1.0 - win, def.card_type),
        ] {
            if probability == 0.0 {
                continue;
            }
            let upgrade = promotion(kind).map_or(0.0, |(_, chance)| chance);
            items[len] = Some((
                probability * (1.0 - upgrade),
                self.resolved_battle(attacker, defender, won, false),
            ));
            len += 1;
            if upgrade > 0.0 {
                items[len] = Some((
                    probability * upgrade,
                    self.resolved_battle(attacker, defender, won, true),
                ));
                len += 1;
            }
        }
        // Insertion sort descending by probability (len <= 4).
        for i in 1..len {
            let mut j = i;
            while j > 0 {
                let p_prev = items[j - 1].as_ref().unwrap().0;
                let p_curr = items[j].as_ref().unwrap().0;
                if p_curr > p_prev {
                    items.swap(j - 1, j);
                    j -= 1;
                } else {
                    break;
                }
            }
        }
        BattleOutcomes { items, len }
    }

    /// Exact battle and immediate promotion chance branches.
    #[cfg(test)]
    pub fn battle_outcomes(&self) -> Vec<(f64, Self)> {
        self.battle_outcomes_stack().iter().cloned().collect()
    }
}

pub(crate) fn promotion(kind: CardType) -> Option<(CardType, f64)> {
    match kind {
        CardType::P | CardType::M => Some((CardType::X, 1.0 / 64.0)),
        CardType::X => Some((CardType::A, 1.0 / 128.0)),
        CardType::A => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::card;

    fn unit(card: CardInstance, owner: Owner) -> Cell {
        Cell::Occupied(Unit {
            card,
            owner,
            origin: owner,
        })
    }

    fn battle_board() -> FastBoard {
        FastBoard {
            cells: [Cell::Empty; BOARD_SIZE],
            hands: [[None; 5]; 2],
            turn: Owner::Player,
            phase: Phase::Battle {
                attacker: 5,
                defender: 1,
            },
            move_index: 5,
        }
    }

    #[test]
    fn attacker_loss_combos_once_and_aborts_simple_captures() {
        let mut board = battle_board();
        board.cells[5] = unit(card(0, 0, 0b0100_0101), Owner::Player);
        let mut defender = card(0, 0, 0b0001_0000);
        defender.card_type = CardType::A;
        board.cells[1] = unit(defender, Owner::Opponent);
        board.cells[6] = unit(card(0, 0, 0b0000_0100), Owner::Player);
        board.cells[7] = unit(card(0, 0, 0), Owner::Player);
        board.cells[4] = unit(card(0, 0, 0), Owner::Opponent);
        let outcomes = board.battle_outcomes();
        assert_eq!(outcomes.len(), 1);
        let (p, after) = &outcomes[0];
        assert_eq!(*p, 1.0);
        assert_eq!(after.unit(5).owner, Owner::Opponent);
        assert_eq!(after.unit(6).owner, Owner::Opponent);
        assert_eq!(after.unit(7).owner, Owner::Player);
        assert_eq!(after.unit(4).owner, Owner::Opponent);
        assert_eq!(after.phase, Phase::Place);
        assert_eq!(after.turn, Owner::Opponent);
    }

    #[test]
    fn upgrade_branch_changes_the_following_battle() {
        let mut board = battle_board();
        board.cells[5] = unit(card(255, 0, 0b0000_0011), Owner::Player);
        board.cells[1] = unit(card(0, 1, 0b0001_0000), Owner::Opponent);
        let mut defender = card(0, 255, 0b0010_0000);
        defender.mdef = 0;
        board.cells[2] = unit(defender, Owner::Opponent);
        let outcomes = board.battle_outcomes();
        let (p, upgraded) = outcomes
            .iter()
            .find(|(_, after)| after.unit(5).card.card_type == CardType::X)
            .unwrap();
        assert!((*p - battle_win_probability(255, 1) / 64.0).abs() < 1e-12);
        assert_eq!(
            upgraded.phase,
            Phase::Battle {
                attacker: 5,
                defender: 2
            }
        );
        let (a, d) = tmt_core::effective_stats(upgraded.unit(5).card, upgraded.unit(2).card);
        assert_eq!((a, d), (255, 1));
    }

    #[test]
    fn opponent_uses_last_target_and_simple_capture_has_no_combo() {
        let mut board = battle_board();
        board.phase = Phase::Place;
        board.turn = Owner::Opponent;
        board.cells[1] = unit(card(0, 0, 0b0001_0000), Owner::Player);
        board.cells[2] = unit(card(0, 0, 0b0010_0000), Owner::Player);
        board.hands[1][0] = Some(card(255, 0, 0b0000_0011));
        let after = board.apply(MoveAction::PlaceCard {
            hand_slot: 0,
            pos: 5,
        });
        assert_eq!(
            after.phase,
            Phase::Battle {
                attacker: 5,
                defender: 2
            }
        );

        board.cells[1] = unit(card(0, 0, 0b0000_0100), Owner::Player);
        board.hands[1][0] = Some(card(0, 0, 0b0000_0001));
        let after = board.apply(MoveAction::PlaceCard {
            hand_slot: 0,
            pos: 5,
        });
        assert_eq!(after.unit(1).owner, Owner::Opponent);
        assert_eq!(after.unit(2).owner, Owner::Player);
        assert_eq!(after.phase, Phase::Place);
    }
}
