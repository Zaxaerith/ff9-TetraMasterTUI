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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PlacedCard {
    pub card: CardInstance,
    pub origin: CardOrigin,
    pub owner: Owner,
    pub battle_won: bool,
    pub reveals: StatReveals,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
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

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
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

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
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

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MatchState {
    board: Board,
    hands: [Hand; 2],
    original_types: [[CardType; HAND_SIZE]; 2],
    turn: Owner,
    phase: MatchPhase,
    move_index: u8,
    rng: Mulberry32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    symmetric_target_selection: bool,
}

pub(crate) type BattleResolver<'a> =
    dyn FnMut(&mut Mulberry32, u8, u8, CardInstance, CardInstance) -> (BattleEvent, CardType) + 'a;

fn random_battle(
    rng: &mut Mulberry32,
    attacker_pos: u8,
    defender_pos: u8,
    attacker: CardInstance,
    defender: CardInstance,
) -> (BattleEvent, CardType) {
    let event = roll_battle(rng, attacker_pos, defender_pos, attacker, defender);
    let mut winner = if event.attacker_won {
        attacker
    } else {
        defender
    };
    upgrade_card_type(&mut winner, rng);
    (event, winner.card_type)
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

    /// Start at an authored position after any earlier placement has resolved.
    pub fn from_position(
        seed: u32,
        board: Board,
        hands: [Hand; 2],
        turn: Owner,
    ) -> Result<Self, MatchError> {
        let mut original_types = hands.map(|hand| hand.map(|card| card.map(|card| card.card_type)));
        let mut move_index = 0;
        for placed in board.iter().filter_map(|cell| cell.occupied()) {
            let original = original_types[placed.origin.owner.index()]
                .get_mut(usize::from(placed.origin.hand_slot))
                .ok_or(MatchError::InvalidState)?;
            if original.replace(placed.card.card_type).is_some() {
                return Err(MatchError::InvalidState);
            }
            move_index += 1;
        }
        if original_types.iter().flatten().any(Option::is_none) {
            return Err(MatchError::InvalidState);
        }
        let mut state = Self {
            board,
            hands,
            original_types: original_types
                .map(|hand| hand.map(|card_type| card_type.expect("complete original hand"))),
            turn,
            phase: MatchPhase::PlaceCard,
            move_index,
            rng: Mulberry32::new(seed),
            symmetric_target_selection: false,
        };
        if move_index == (HAND_SIZE * 2) as u8 {
            state.phase = MatchPhase::Finished(state.outcome());
        }
        state.validate()?;
        Ok(state)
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
            symmetric_target_selection: false,
        }
    }

    pub const fn symmetric_target_selection(&self) -> bool {
        self.symmetric_target_selection
    }

    pub fn set_symmetric_target_selection(&mut self, enabled: bool) {
        self.symmetric_target_selection = enabled;
    }

    pub const fn with_symmetric_target_selection(mut self, enabled: bool) -> Self {
        self.symmetric_target_selection = enabled;
        self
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
        self.apply_action_with(action, &mut random_battle)
    }

    pub(crate) fn apply_action_with(
        &mut self,
        action: MoveAction,
        resolver: &mut BattleResolver<'_>,
    ) -> Result<Vec<MatchEvent>, MatchError> {
        match action {
            MoveAction::PlaceCard { hand_slot, pos } => {
                self.place_card_with(hand_slot, pos, resolver)
            }
            MoveAction::SelectBattleTarget { defender_pos } => {
                self.select_battle_target_with(defender_pos, resolver)
            }
        }
    }

    pub fn place_card(&mut self, hand_slot: u8, pos: u8) -> Result<Vec<MatchEvent>, MatchError> {
        self.place_card_with(hand_slot, pos, &mut random_battle)
    }

    fn place_card_with(
        &mut self,
        hand_slot: u8,
        pos: u8,
        resolver: &mut BattleResolver<'_>,
    ) -> Result<Vec<MatchEvent>, MatchError> {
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
        self.continue_attacks(pos, &mut events, resolver);
        Ok(events)
    }

    pub fn select_battle_target(
        &mut self,
        defender_pos: u8,
    ) -> Result<Vec<MatchEvent>, MatchError> {
        self.select_battle_target_with(defender_pos, &mut random_battle)
    }

    fn select_battle_target_with(
        &mut self,
        defender_pos: u8,
        resolver: &mut BattleResolver<'_>,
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
        if self.resolve_battle(attacker_pos, defender_pos, &mut events, resolver) {
            self.continue_attacks(attacker_pos, &mut events, resolver);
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

    fn continue_attacks(
        &mut self,
        attacker_pos: u8,
        events: &mut Vec<MatchEvent>,
        resolver: &mut BattleResolver<'_>,
    ) {
        loop {
            let (contested, uncontested) = self.targets(attacker_pos);
            if contested.is_empty() {
                for pos in uncontested {
                    self.capture(pos, CaptureCause::ArrowCapture, events);
                }
                self.finish_turn();
                return;
            }
            if contested.len() > 1
                && (self.symmetric_target_selection || self.turn == Owner::Player)
            {
                self.phase = MatchPhase::SelectBattleTarget {
                    attacker_pos,
                    pending_targets: contested,
                };
                return;
            }
            // The original opponent selects the last eligible arrow in scan order.
            let defender_pos = *contested.last().expect("at least one battle target");
            if !self.resolve_battle(attacker_pos, defender_pos, events, resolver) {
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
        resolver: &mut BattleResolver<'_>,
    ) -> bool {
        let attacker = self.placed(attacker_pos);
        let defender = self.placed(defender_pos);
        let (event, winning_type) = resolver(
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
        let winner = self.placed_mut(winner_pos);
        let from = winner.card.card_type;
        winner.battle_won = true;
        winner.card.card_type = winning_type;
        if from != winning_type {
            events.push(MatchEvent::TypeUpgrade {
                pos: winner_pos,
                from,
                to: winning_type,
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
        let symmetric_target_selection = self.symmetric_target_selection;
        *self = Self::setup(self.rng, hands);
        self.original_types = original_types;
        self.symmetric_target_selection = symmetric_target_selection;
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
            } if (self.symmetric_target_selection || self.turn == Owner::Player)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tmpos::TMPos;
    use crate::types::Arrows;

    fn test_card(species_id: u8, arrows: u8, atk: u8, pdef: u8, mdef: u8) -> CardInstance {
        CardInstance {
            species_id,
            arrows: Arrows(arrows),
            card_type: CardType::P,
            atk,
            pdef,
            mdef,
        }
    }

    fn opponent_two_target_hands() -> [[CardInstance; HAND_SIZE]; 2] {
        // Player cards at pos 1 (South arrow = bit 4 -> 0x10) and pos 4 (East arrow = bit 2 -> 0x04).
        // Opponent card at pos 5 has N (bit 0 = 0x01) + W (bit 6 = 0x40) = 0x41.
        let filler = test_card(0, 0, 1, 1, 1);
        let mut player = [filler; HAND_SIZE];
        player[0] = test_card(1, 0x10, 1, 1, 1);
        player[1] = test_card(2, 0x04, 1, 1, 1);
        let mut opponent = [filler; HAND_SIZE];
        opponent[0] = test_card(3, 0, 1, 1, 1);
        opponent[1] = test_card(4, 0x41, 255, 255, 255);
        [player, opponent]
    }

    #[test]
    fn default_ps1_mode_auto_resolves_opponent_multi_targets() {
        let mut state =
            MatchState::with_layout(7, opponent_two_target_hands(), &[], Owner::Player).unwrap();
        assert!(!state.symmetric_target_selection());
        state.place_card(0, 1).unwrap();
        state.place_card(0, 15).unwrap();
        state.place_card(1, 4).unwrap();
        let events = state.place_card(1, 5).unwrap();
        assert_eq!(state.phase(), &MatchPhase::PlaceCard);
        assert_eq!(state.turn(), Owner::Player);
        // PS1 scan order for N(0x01) then W(0x40) gives contested = [1, 4]; opponent auto-picks last (4) first.
        let first_battle = events
            .iter()
            .find_map(|event| match event {
                MatchEvent::Battle(battle) => Some(battle),
                _ => None,
            })
            .expect("opponent battle");
        assert_eq!(first_battle.defender_pos, 4);

        let encoded = TMPos::from_match_state(&state).to_string();
        assert!(!encoded.contains("symmetric_target_selection"));
        assert_eq!(
            TMPos::parse(&encoded).unwrap().into_match_state().unwrap(),
            state
        );
    }

    #[test]
    fn symmetric_mode_allows_opponent_target_selection_and_round_trips() {
        let mut state = MatchState::with_layout(7, opponent_two_target_hands(), &[], Owner::Player)
            .unwrap()
            .with_symmetric_target_selection(true);
        assert!(state.symmetric_target_selection());
        state.place_card(0, 1).unwrap();
        state.place_card(0, 15).unwrap();
        state.place_card(1, 4).unwrap();
        let events = state.place_card(1, 5).unwrap();
        assert!(events.is_empty());
        assert_eq!(state.turn(), Owner::Opponent);
        assert_eq!(
            state.phase(),
            &MatchPhase::SelectBattleTarget {
                attacker_pos: 5,
                pending_targets: vec![1, 4],
            }
        );
        assert_eq!(
            state.legal_moves(),
            vec![
                MoveAction::SelectBattleTarget { defender_pos: 1 },
                MoveAction::SelectBattleTarget { defender_pos: 4 },
            ]
        );
        assert_eq!(
            state.bot_view(Owner::Opponent).legal_moves(),
            state.legal_moves()
        );
        assert!(state.bot_view(Owner::Player).legal_moves().is_empty());

        let encoded = TMPos::from_match_state(&state).to_string();
        assert!(encoded.contains("\"symmetric_target_selection\":true"));
        let decoded = TMPos::parse(&encoded).unwrap().into_match_state().unwrap();
        assert_eq!(decoded, state);

        // Opponent chooses the first target (pos 1) instead of PS1's default last target (pos 4).
        let events = state.select_battle_target(1).unwrap();
        let first_battle = events
            .iter()
            .find_map(|event| match event {
                MatchEvent::Battle(battle) => Some(battle),
                _ => None,
            })
            .expect("selected battle");
        assert_eq!(first_battle.defender_pos, 1);
        assert_eq!(state.phase(), &MatchPhase::PlaceCard);
        assert_eq!(state.turn(), Owner::Player);
    }

    #[test]
    fn symmetric_setting_persists_across_rematch() {
        let filler = test_card(0, 0, 1, 1, 1);
        let hands = [[filler; HAND_SIZE]; 2];
        let mut state = MatchState::with_layout(11, hands, &[], Owner::Player).unwrap();
        state.set_symmetric_target_selection(true);
        assert!(state.symmetric_target_selection());
        for i in 0..HAND_SIZE {
            state.place_card(i as u8, (i * 2) as u8).unwrap();
            state.place_card(i as u8, (i * 2 + 1) as u8).unwrap();
        }
        assert_eq!(
            state.phase(),
            &MatchPhase::Finished(MatchOutcome::DrawRematch)
        );
        state.rematch().unwrap();
        assert!(state.symmetric_target_selection());
    }
}
