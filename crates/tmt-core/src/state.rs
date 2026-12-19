// SPDX-License-Identifier: GPL-3.0-only

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::cards::{CARD_COUNT, CardInstance};
use crate::rng::Mulberry32;
use crate::rules::{BattleEvent, CaptureCause, CaptureEvent, roll_battle, upgrade_card_type};
use crate::types::{CardOrigin, CardType, Owner, StatReveals};

pub const BOARD_SIZE: usize = 16;
pub const HAND_SIZE: usize = 5;
pub const MAX_BLOCKED: usize = 6;
/// Number of outcomes per 100 rolls for each count of blocked cells.
pub const BLOCK_COUNT_WEIGHTS: [u8; 7] = [3, 4, 5, 5, 10, 70, 3];
pub type Board = [Cell; BOARD_SIZE];
pub type Hand = [Option<CardInstance>; HAND_SIZE];

pub fn blocked_count(roll: u8) -> usize {
    assert!(roll < 100);
    let mut cumulative = 0;
    BLOCK_COUNT_WEIGHTS
        .iter()
        .position(|weight| {
            cumulative += *weight;
            roll < cumulative
        })
        .expect("block weights sum to 100")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlacedCard {
    pub card: CardInstance,
    pub origin: CardOrigin,
    pub owner: Owner,
    pub battle_won: bool,
    pub reveals: StatReveals,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Cell {
    Empty,
    Blocked,
    Occupied(PlacedCard),
}

impl Cell {
    pub const fn occupied(self) -> Option<PlacedCard> {
        match self {
            Self::Occupied(card) => Some(card),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MatchOutcome {
    PrizePick {
        winner: Owner,
        score: [u8; 2],
        eligible_positions: Vec<u8>,
    },
    PerfectSweep {
        winner: Owner,
    },
    DrawRematch,
}

impl MatchOutcome {
    pub const fn winner(&self) -> Option<Owner> {
        match self {
            Self::PrizePick { winner, .. } | Self::PerfectSweep { winner } => Some(*winner),
            Self::DrawRematch => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MatchPhase {
    PlaceCard,
    SelectBattleTarget {
        attacker_pos: u8,
        pending_targets: Vec<u8>,
    },
    Finished(MatchOutcome),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MoveAction {
    PlaceCard { hand_slot: u8, pos: u8 },
    SelectBattleTarget { defender_pos: u8 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MatchEvent {
    Battle(BattleEvent),
    TypeUpgrade {
        pos: u8,
        from: CardType,
        to: CardType,
    },
    Capture(CaptureEvent),
}

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum MatchError {
    #[error("action is invalid during the current phase")]
    WrongPhase,
    #[error("invalid or unavailable board position {0}")]
    InvalidPosition(u8),
    #[error("invalid or empty hand slot {0}")]
    InvalidHandSlot(u8),
    #[error("position {0} is not a pending battle target")]
    InvalidBattleTarget(u8),
    #[error("invalid blocked layout")]
    InvalidLayout,
    #[error("match has not finished")]
    MatchNotFinished,
    #[error("invalid prize selection")]
    InvalidPrize,
    #[error("position violates match invariants")]
    InvalidState,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchState {
    board: Board,
    hands: [Hand; 2],
    original_types: [[CardType; HAND_SIZE]; 2],
    turn: Owner,
    phase: MatchPhase,
    move_index: u8,
    rng: Mulberry32,
}

impl MatchState {
    pub fn new(seed: u32, hands: [[CardInstance; HAND_SIZE]; 2]) -> Self {
        Self::setup(Mulberry32::new(seed), hands)
    }

    fn setup(mut rng: Mulberry32, hands: [[CardInstance; HAND_SIZE]; 2]) -> Self {
        let mut board = [Cell::Empty; BOARD_SIZE];
        let count = blocked_count(rng.next_u32_bound(100) as u8);
        for _ in 0..count {
            loop {
                let x = (rng.next_u32() & 3) as usize;
                let y = (rng.next_u32() & 3) as usize;
                let pos = y * 4 + x;
                if board[pos] == Cell::Empty {
                    board[pos] = Cell::Blocked;
                    // The original setup also draws a stone style after placement.
                    let _ = rng.next_bool();
                    break;
                }
            }
        }
        let turn = if rng.next_bool() {
            Owner::Player
        } else {
            Owner::Opponent
        };
        Self::from_setup(board, hands, turn, rng)
    }

    /// Fixed setup for offline probes, replays and authored positions.
    pub fn with_layout(
        seed: u32,
        hands: [[CardInstance; HAND_SIZE]; 2],
        blocked: &[u8],
        first: Owner,
    ) -> Result<Self, MatchError> {
        let mut board = [Cell::Empty; BOARD_SIZE];
        if blocked.len() > MAX_BLOCKED {
            return Err(MatchError::InvalidLayout);
        }
        for &pos in blocked {
            let cell = board
                .get_mut(usize::from(pos))
                .ok_or(MatchError::InvalidLayout)?;
            if *cell != Cell::Empty {
                return Err(MatchError::InvalidLayout);
            }
            *cell = Cell::Blocked;
        }
        Ok(Self::from_setup(board, hands, first, Mulberry32::new(seed)))
    }

    fn from_setup(
        board: Board,
        hands: [[CardInstance; HAND_SIZE]; 2],
        turn: Owner,
        rng: Mulberry32,
    ) -> Self {
        Self {
            board,
            hands: hands.map(|hand| hand.map(Some)),
            original_types: hands.map(|hand| hand.map(|card| card.card_type)),
            turn,
            phase: MatchPhase::PlaceCard,
            move_index: 0,
            rng,
        }
    }

    pub const fn board(&self) -> &Board {
        &self.board
    }

    pub const fn hand(&self, owner: Owner) -> &Hand {
        &self.hands[owner.index()]
    }

    pub const fn turn(&self) -> Owner {
        self.turn
    }

    pub const fn phase(&self) -> &MatchPhase {
        &self.phase
    }

    pub const fn move_index(&self) -> u8 {
        self.move_index
    }

    pub fn score(&self) -> [u8; 2] {
        let mut score = [0; 2];
        for placed in self.board.iter().filter_map(|cell| cell.occupied()) {
            score[placed.owner.index()] += 1;
        }
        score
    }

    pub fn legal_moves(&self) -> Vec<MoveAction> {
        legal_moves(&self.phase, self.hand(self.turn), |pos| {
            self.board[pos] == Cell::Empty
        })
    }

    pub fn apply_action(&mut self, action: MoveAction) -> Result<Vec<MatchEvent>, MatchError> {
        match action {
            MoveAction::PlaceCard { hand_slot, pos } => self.place_card(hand_slot, pos),
            MoveAction::SelectBattleTarget { defender_pos } => {
                self.select_battle_target(defender_pos)
            }
        }
    }

    pub fn place_card(&mut self, hand_slot: u8, pos: u8) -> Result<Vec<MatchEvent>, MatchError> {
        if self.phase != MatchPhase::PlaceCard {
            return Err(MatchError::WrongPhase);
        }
        if self.board.get(usize::from(pos)) != Some(&Cell::Empty) {
            return Err(MatchError::InvalidPosition(pos));
        }
        let card = self.hands[self.turn.index()]
            .get_mut(usize::from(hand_slot))
            .and_then(Option::take)
            .ok_or(MatchError::InvalidHandSlot(hand_slot))?;
        self.board[usize::from(pos)] = Cell::Occupied(PlacedCard {
            card,
            owner: self.turn,
            origin: CardOrigin {
                owner: self.turn,
                hand_slot,
            },
            battle_won: false,
            reveals: StatReveals::default(),
        });
        self.move_index += 1;
        let mut events = Vec::new();
        self.continue_attacks(pos, &mut events);
        Ok(events)
    }

    pub fn select_battle_target(
        &mut self,
        defender_pos: u8,
    ) -> Result<Vec<MatchEvent>, MatchError> {
        let MatchPhase::SelectBattleTarget {
            attacker_pos,
            pending_targets,
        } = &self.phase
        else {
            return Err(MatchError::WrongPhase);
        };
        if !pending_targets.contains(&defender_pos) {
            return Err(MatchError::InvalidBattleTarget(defender_pos));
        }
        let attacker_pos = *attacker_pos;
        let mut events = Vec::new();
        if self.resolve_battle(attacker_pos, defender_pos, &mut events) {
            self.continue_attacks(attacker_pos, &mut events);
        } else {
            self.finish_turn();
        }
        Ok(events)
    }

    fn targets(&self, attacker_pos: u8) -> (Vec<u8>, Vec<u8>) {
        let attacker = self.placed(attacker_pos);
        let mut contested = Vec::new();
        let mut uncontested = Vec::new();
        for dir in attacker.card.arrows.directions() {
            if let Some(pos) = dir.neighbor(attacker_pos)
                && let Some(other) = self.board[usize::from(pos)].occupied()
                && other.owner != attacker.owner
            {
                if other.card.arrows.contains(dir.opposite()) {
                    contested.push(pos);
                } else {
                    uncontested.push(pos);
                }
            }
        }
        (contested, uncontested)
    }

    fn continue_attacks(&mut self, attacker_pos: u8, events: &mut Vec<MatchEvent>) {
        loop {
            let (contested, uncontested) = self.targets(attacker_pos);
            if contested.is_empty() {
                for pos in uncontested {
                    self.capture(pos, CaptureCause::ArrowCapture, events);
                }
                self.finish_turn();
                return;
            }
            if contested.len() > 1 && self.turn == Owner::Player {
                self.phase = MatchPhase::SelectBattleTarget {
                    attacker_pos,
                    pending_targets: contested,
                };
                return;
            }
            // The original opponent selects the last eligible arrow in scan order.
            let defender_pos = *contested.last().expect("at least one battle target");
            if !self.resolve_battle(attacker_pos, defender_pos, events) {
                self.finish_turn();
                return;
            }
        }
    }

    fn resolve_battle(
        &mut self,
        attacker_pos: u8,
        defender_pos: u8,
        events: &mut Vec<MatchEvent>,
    ) -> bool {
        let attacker = self.placed(attacker_pos);
        let defender = self.placed(defender_pos);
        let event = roll_battle(
            &mut self.rng,
            attacker_pos,
            defender_pos,
            attacker.card,
            defender.card,
        );
        self.record_reveals(attacker_pos, defender_pos, attacker.card.card_type, event);
        events.push(MatchEvent::Battle(event));
        let (winner_pos, loser_pos) = if event.attacker_won {
            (attacker_pos, defender_pos)
        } else {
            (defender_pos, attacker_pos)
        };
        let mut winner_card = self.placed(winner_pos).card;
        let from = winner_card.card_type;
        upgrade_card_type(&mut winner_card, &mut self.rng);
        let winner = self.placed_mut(winner_pos);
        winner.battle_won = true;
        winner.card = winner_card;
        if from != winner_card.card_type {
            events.push(MatchEvent::TypeUpgrade {
                pos: winner_pos,
                from,
                to: winner_card.card_type,
            });
        }
        let loser = self.placed(loser_pos);
        self.capture(loser_pos, CaptureCause::Battle, events);
        for dir in loser.card.arrows.directions() {
            if let Some(pos) = dir.neighbor(loser_pos)
                && self.board[usize::from(pos)]
                    .occupied()
                    .is_some_and(|card| card.owner == loser.owner)
            {
                self.capture(pos, CaptureCause::Combo, events);
            }
        }
        event.attacker_won
    }

    fn record_reveals(
        &mut self,
        attacker_pos: u8,
        defender_pos: u8,
        card_type: CardType,
        event: BattleEvent,
    ) {
        let attacker = &mut self.placed_mut(attacker_pos).reveals;
        if card_type == CardType::A {
            attacker.max_stat = Some(event.atk_stat);
        } else {
            attacker.atk = Some(event.atk_stat);
        }
        let defender = &mut self.placed_mut(defender_pos).reveals;
        match card_type {
            CardType::P => defender.pdef = Some(event.def_stat),
            CardType::M => defender.mdef = Some(event.def_stat),
            CardType::X => defender.min_defense = Some(event.def_stat),
            CardType::A => defender.min_stat = Some(event.def_stat),
        }
    }

    fn placed(&self, pos: u8) -> PlacedCard {
        self.board[usize::from(pos)]
            .occupied()
            .expect("occupied position")
    }

    fn placed_mut(&mut self, pos: u8) -> &mut PlacedCard {
        let Cell::Occupied(card) = &mut self.board[usize::from(pos)] else {
            unreachable!("occupied position")
        };
        card
    }

    fn capture(&mut self, pos: u8, cause: CaptureCause, events: &mut Vec<MatchEvent>) {
        let card = self.placed_mut(pos);
        let from = card.owner;
        card.owner = from.flip();
        events.push(MatchEvent::Capture(CaptureEvent {
            pos,
            from,
            to: card.owner,
            cause,
        }));
    }

    fn finish_turn(&mut self) {
        if self.move_index == (HAND_SIZE * 2) as u8 {
            self.phase = MatchPhase::Finished(self.outcome());
        } else {
            self.turn = self.turn.flip();
            self.phase = MatchPhase::PlaceCard;
        }
    }

    fn outcome(&self) -> MatchOutcome {
        let score = self.score();
        if score[0] == score[1] {
            return MatchOutcome::DrawRematch;
        }
        let winner = if score[0] > score[1] {
            Owner::Player
        } else {
            Owner::Opponent
        };
        if score[winner.index()] == (HAND_SIZE * 2) as u8 {
            MatchOutcome::PerfectSweep { winner }
        } else {
            MatchOutcome::PrizePick {
                winner,
                score,
                eligible_positions: self.prize_positions(winner),
            }
        }
    }

    fn prize_positions(&self, winner: Owner) -> Vec<u8> {
        self.board
            .iter()
            .enumerate()
            .filter_map(|(pos, cell)| {
                let card = cell.occupied()?;
                (card.owner == winner && card.origin.owner != winner).then_some(pos as u8)
            })
            .collect()
    }

    pub fn prizes(&self, selection: Option<u8>) -> Result<Vec<PlacedCard>, MatchError> {
        let MatchPhase::Finished(outcome) = &self.phase else {
            return Err(MatchError::MatchNotFinished);
        };
        let positions = match outcome {
            MatchOutcome::PrizePick {
                eligible_positions, ..
            } => {
                vec![
                    selection
                        .filter(|pos| eligible_positions.contains(pos))
                        .ok_or(MatchError::InvalidPrize)?,
                ]
            }
            MatchOutcome::PerfectSweep { winner } if selection.is_none() => {
                self.prize_positions(*winner)
            }
            MatchOutcome::DrawRematch if selection.is_none() => Vec::new(),
            _ => return Err(MatchError::InvalidPrize),
        };
        Ok(positions.into_iter().map(|pos| self.placed(pos)).collect())
    }

    pub fn rematch(&mut self) -> Result<(), MatchError> {
        if self.phase != MatchPhase::Finished(MatchOutcome::DrawRematch) {
            return Err(MatchError::WrongPhase);
        }
        let hands = Owner::ALL.map(|owner| self.current_hand(owner));
        let original_types = self.original_types;
        *self = Self::setup(self.rng, hands);
        self.original_types = original_types;
        Ok(())
    }

    /// Cards as originally selected from the inventory, before any promotions.
    pub fn original_hand(&self, owner: Owner) -> [CardInstance; HAND_SIZE] {
        let mut hand = self.current_hand(owner);
        for (card, original_type) in hand.iter_mut().zip(self.original_types[owner.index()]) {
            card.card_type = original_type;
        }
        hand
    }

    /// The same physical cards with all promotions from battles applied.
    pub fn current_hand(&self, owner: Owner) -> [CardInstance; HAND_SIZE] {
        let mut hand = *self.hand(owner);
        for card in self.board.iter().filter_map(|cell| cell.occupied()) {
            if card.origin.owner == owner {
                hand[usize::from(card.origin.hand_slot)] = Some(card.card);
            }
        }
        hand.map(|card| card.expect("original hand slot"))
    }

    pub(crate) fn validate(&self) -> Result<(), MatchError> {
        let mut seen = self.hands.map(|hand| hand.map(|card| card.is_some()));
        let mut placed = [0u8; 2];
        let mut blocked = 0;
        for cell in self.board {
            match cell {
                Cell::Empty => {}
                Cell::Blocked => blocked += 1,
                Cell::Occupied(card) => {
                    let slot = seen[card.origin.owner.index()]
                        .get_mut(usize::from(card.origin.hand_slot))
                        .ok_or(MatchError::InvalidState)?;
                    if *slot || usize::from(card.card.species_id) >= CARD_COUNT {
                        return Err(MatchError::InvalidState);
                    }
                    *slot = true;
                    placed[card.origin.owner.index()] += 1;
                }
            }
        }
        if !seen.into_iter().flatten().all(|slot| slot)
            || self
                .hands
                .iter()
                .flatten()
                .flatten()
                .any(|card| usize::from(card.species_id) >= CARD_COUNT)
            || blocked > MAX_BLOCKED
            || placed.iter().sum::<u8>() != self.move_index
            || placed[0].abs_diff(placed[1]) > 1
        {
            return Err(MatchError::InvalidState);
        }
        match &self.phase {
            MatchPhase::PlaceCard
                if self.move_index < 10
                    && placed[self.turn.index()] <= placed[self.turn.flip().index()] =>
            {
                Ok(())
            }
            MatchPhase::Finished(outcome)
                if self.move_index == 10 && *outcome == self.outcome() =>
            {
                Ok(())
            }
            MatchPhase::SelectBattleTarget {
                attacker_pos,
                pending_targets,
            } if self.turn == Owner::Player
                && self
                    .board
                    .get(usize::from(*attacker_pos))
                    .and_then(|cell| cell.occupied())
                    .is_some_and(|card| {
                        card.owner == self.turn && card.origin.owner == self.turn
                    })
                && placed[self.turn.index()] >= placed[self.turn.flip().index()]
                && pending_targets.len() >= 2
                && self.targets(*attacker_pos).0 == *pending_targets =>
            {
                Ok(())
            }
            _ => Err(MatchError::InvalidState),
        }
    }
}

pub(crate) fn legal_moves(
    phase: &MatchPhase,
    hand: &Hand,
    is_empty: impl Fn(usize) -> bool,
) -> Vec<MoveAction> {
    match phase {
        MatchPhase::PlaceCard => {
            let mut actions = Vec::new();
            for (slot, card) in hand.iter().enumerate() {
                if card.is_some() {
                    for pos in 0..BOARD_SIZE {
                        if is_empty(pos) {
                            actions.push(MoveAction::PlaceCard {
                                hand_slot: slot as u8,
                                pos: pos as u8,
                            });
                        }
                    }
                }
            }
            actions
        }
        MatchPhase::SelectBattleTarget {
            pending_targets, ..
        } => pending_targets
            .iter()
            .map(|&defender_pos| MoveAction::SelectBattleTarget { defender_pos })
            .collect(),
        MatchPhase::Finished(_) => Vec::new(),
    }
}
