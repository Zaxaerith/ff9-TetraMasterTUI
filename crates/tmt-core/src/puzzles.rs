// SPDX-License-Identifier: GPL-3.0-only
//! Authored endgames and offline solvability evaluation.

use std::collections::{BTreeSet, HashMap, hash_map::DefaultHasher};
use std::hash::BuildHasherDefault;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::cards::CardInstance;
use crate::rules::{BattleEvent, attacker_win_probability, effective_stats};
use crate::state::{
    BOARD_SIZE, Cell, HAND_SIZE, Hand, MAX_BLOCKED, MatchError, MatchEvent, MatchPhase, MatchState,
    MoveAction, PlacedCard,
};
use crate::types::{CardOrigin, CardType, Owner, StatReveals};

pub const PUZZLE_SCHEMA_VERSION: u8 = 1;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PuzzleCatalog {
    pub schema_version: u8,
    pub puzzles: Vec<PuzzleDef>,
}

impl PuzzleCatalog {
    pub fn from_json(json: &str) -> Result<Self, PuzzleError> {
        let catalog: Self = serde_json::from_str(json)?;
        if catalog.schema_version != PUZZLE_SCHEMA_VERSION {
            return Err(PuzzleError::Version(catalog.schema_version));
        }
        let mut ids = BTreeSet::new();
        for puzzle in &catalog.puzzles {
            if !ids.insert(&puzzle.id) {
                return Err(PuzzleError::DuplicateId(puzzle.id.clone()));
            }
            puzzle.start()?;
        }
        Ok(catalog)
    }

    pub fn get(&self, id: &str) -> Option<&PuzzleDef> {
        self.puzzles.iter().find(|puzzle| puzzle.id == id)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PuzzleDef {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub difficulty: Option<PuzzleDifficulty>,
    pub name_key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint_key: Option<String>,
    pub position: PuzzlePosition,
    pub goal: PuzzleGoal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PuzzleDifficulty {
    Easy,
    Medium,
    Hard,
}

impl PuzzleDef {
    pub fn start(&self) -> Result<MatchState, PuzzleError> {
        if self.id.is_empty() || !self.goal.valid() {
            return Err(PuzzleError::InvalidGoal);
        }
        self.position.start()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PuzzlePosition {
    pub seed: u32,
    pub first: Owner,
    pub blocked: Vec<u8>,
    pub placed: Vec<PuzzlePlacement>,
    /// Index by original side, then original hand slot.
    pub hands: [Hand; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PuzzlePlacement {
    pub pos: u8,
    pub origin: CardOrigin,
    pub owner: Owner,
    pub card: CardInstance,
}

impl PuzzlePosition {
    pub fn start(&self) -> Result<MatchState, PuzzleError> {
        let mut board = [Cell::Empty; BOARD_SIZE];
        if self.blocked.len() > MAX_BLOCKED {
            return Err(MatchError::InvalidLayout.into());
        }
        for &pos in &self.blocked {
            insert_cell(&mut board, pos, Cell::Blocked)?;
        }
        let mut counts = [0; 2];
        for placement in &self.placed {
            insert_cell(
                &mut board,
                placement.pos,
                Cell::Occupied(PlacedCard {
                    card: placement.card,
                    origin: placement.origin,
                    owner: placement.owner,
                    battle_won: false,
                    reveals: StatReveals::default(),
                }),
            )?;
            counts[placement.origin.owner.index()] += 1;
        }
        let moves = self.placed.len();
        if counts[self.first.index()] != moves.div_ceil(2)
            || counts[self.first.flip().index()] != moves / 2
        {
            return Err(MatchError::InvalidState.into());
        }
        let turn = if moves == HAND_SIZE * 2 || !moves.is_multiple_of(2) {
            self.first.flip()
        } else {
            self.first
        };
        Ok(MatchState::from_position(
            self.seed, board, self.hands, turn,
        )?)
    }
}

fn insert_cell(board: &mut [Cell; BOARD_SIZE], pos: u8, value: Cell) -> Result<(), MatchError> {
    let cell = board
        .get_mut(usize::from(pos))
        .ok_or(MatchError::InvalidPosition(pos))?;
    if *cell != Cell::Empty {
        return Err(MatchError::InvalidPosition(pos));
    }
    *cell = value;
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PuzzleGoal {
    /// Count player placements; target selection belongs to the same move.
    WinWithin { moves: u8 },
    /// An exact offline win probability against optimal opposing placements.
    WinRate { min_basis_points: u16 },
}

impl PuzzleGoal {
    fn valid(self) -> bool {
        match self {
            Self::WinWithin { moves } => moves <= HAND_SIZE as u8,
            Self::WinRate { min_basis_points } => (1..=10_000).contains(&min_basis_points),
        }
    }

    fn move_limit(self, state: &MatchState) -> u8 {
        match self {
            Self::WinWithin { moves } => moves,
            Self::WinRate { .. } => state.hand(Owner::Player).iter().flatten().count() as u8,
        }
    }
}

#[derive(Debug, Error)]
pub enum PuzzleError {
    #[error("unsupported puzzle schema version {0}")]
    Version(u8),
    #[error("duplicate puzzle id {0}")]
    DuplicateId(String),
    #[error("invalid puzzle identifier or goal")]
    InvalidGoal,
    #[error("puzzle session has ended")]
    Finished,
    #[error("puzzle verification exhausted its search budget")]
    SearchLimit,
    #[error(transparent)]
    Match(#[from] MatchError),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PuzzleStatus {
    InProgress,
    Solved,
    Failed,
}

#[derive(Clone, Debug)]
pub struct PuzzleSession {
    state: MatchState,
    moves_left: u8,
    initial_moves: u8,
    status: PuzzleStatus,
}

impl PuzzleSession {
    pub fn new(puzzle: &PuzzleDef) -> Result<Self, PuzzleError> {
        let state = puzzle.start()?;
        let moves_left = puzzle.goal.move_limit(&state);
        let status = puzzle_status(&state, moves_left);
        Ok(Self {
            state,
            moves_left,
            initial_moves: moves_left,
            status,
        })
    }

    pub fn state(&self) -> &MatchState {
        &self.state
    }

    pub const fn status(&self) -> PuzzleStatus {
        self.status
    }

    pub const fn moves_used(&self) -> u8 {
        self.initial_moves - self.moves_left
    }

    pub fn apply_action(&mut self, action: MoveAction) -> Result<Vec<MatchEvent>, PuzzleError> {
        if self.status != PuzzleStatus::InProgress {
            return Err(PuzzleError::Finished);
        }
        let consumes_move =
            self.state.turn() == Owner::Player && matches!(action, MoveAction::PlaceCard { .. });
        let events = self.state.apply_action(action)?;
        if consumes_move {
            self.moves_left -= 1;
        }
        self.status = puzzle_status(&self.state, self.moves_left);
        Ok(events)
    }
}

fn remaining_after(state: &MatchState, action: MoveAction, remaining: u8) -> u8 {
    if state.turn() == Owner::Player && matches!(action, MoveAction::PlaceCard { .. }) {
        remaining - 1
    } else {
        remaining
    }
}

fn puzzle_status(state: &MatchState, remaining: u8) -> PuzzleStatus {
    if let MatchPhase::Finished(outcome) = state.phase() {
        return if outcome.winner() == Some(Owner::Player) {
            PuzzleStatus::Solved
        } else {
            PuzzleStatus::Failed
        };
    }
    if remaining == 0 && state.turn() == Owner::Player && *state.phase() == MatchPhase::PlaceCard {
        PuzzleStatus::Failed
    } else {
        PuzzleStatus::InProgress
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PuzzleVerification {
    pub solvable: bool,
    pub win_probability: f64,
    pub best_action: Option<MoveAction>,
    pub explored_positions: usize,
}

/// Fixed-seed goals use minimax on the ordinary match engine. Probability goals
/// additionally enumerate the exact battle and promotion chances.
pub fn verify_puzzle_solvable(puzzle: &PuzzleDef) -> Result<PuzzleVerification, PuzzleError> {
    verify_puzzle_solvable_with_budget(puzzle, usize::MAX)
}

pub fn verify_puzzle_solvable_with_budget(
    puzzle: &PuzzleDef,
    max_positions: usize,
) -> Result<PuzzleVerification, PuzzleError> {
    let state = puzzle.start()?;
    let (chance, threshold) = match puzzle.goal {
        PuzzleGoal::WinWithin { .. } => (false, 1.0),
        PuzzleGoal::WinRate { min_basis_points } => (true, f64::from(min_basis_points) / 10_000.0),
    };
    let mut search = PuzzleSearch {
        chance,
        max_positions,
        explored: 0,
        memo: HashMap::default(),
    };
    let result = search.visit(&state, puzzle.goal.move_limit(&state))?;
    Ok(PuzzleVerification {
        solvable: result.probability + 1e-12 >= threshold,
        win_probability: result.probability,
        best_action: result.action,
        explored_positions: search.explored,
    })
}

#[derive(Clone, Copy)]
struct SearchResult {
    probability: f64,
    action: Option<MoveAction>,
}

struct PuzzleSearch {
    chance: bool,
    max_positions: usize,
    explored: usize,
    memo: HashMap<(MatchState, u8), SearchResult, BuildHasherDefault<DefaultHasher>>,
}

impl PuzzleSearch {
    fn visit(&mut self, state: &MatchState, moves_left: u8) -> Result<SearchResult, PuzzleError> {
        let key = (state.clone(), moves_left);
        if let Some(&result) = self.memo.get(&key) {
            return Ok(result);
        }
        if self.explored == self.max_positions {
            return Err(PuzzleError::SearchLimit);
        }
        self.explored += 1;
        let status = puzzle_status(state, moves_left);
        if status != PuzzleStatus::InProgress {
            let result = SearchResult {
                probability: if status == PuzzleStatus::Solved {
                    1.0
                } else {
                    0.0
                },
                action: None,
            };
            self.memo.insert(key, result);
            return Ok(result);
        }
        let maximize = state.turn() == Owner::Player;
        let mut best = SearchResult {
            probability: if maximize { 0.0 } else { 1.0 },
            action: None,
        };
        for action in state.legal_moves() {
            let remaining = remaining_after(state, action, moves_left);
            let probability = self.action_probability(state, action, remaining)?;
            if best.action.is_none()
                || (maximize && probability > best.probability)
                || (!maximize && probability < best.probability)
            {
                best = SearchResult {
                    probability,
                    action: Some(action),
                };
            }
            if (maximize && best.probability >= 1.0) || (!maximize && best.probability <= 0.0) {
                break;
            }
        }
        self.memo.insert(key, best);
        Ok(best)
    }

    fn action_probability(
        &mut self,
        state: &MatchState,
        action: MoveAction,
        remaining: u8,
    ) -> Result<f64, PuzzleError> {
        if !self.chance {
            let mut next = state.clone();
            next.apply_action(action)?;
            return Ok(self.visit(&next, remaining)?.probability);
        }
        let mut outcomes = Vec::new();
        enumerate_outcomes(state, action, &mut Vec::new(), 1.0, &mut outcomes)?;
        let mut probability = 0.0;
        for (next, weight) in outcomes {
            probability += weight * self.visit(&next, remaining)?.probability;
        }
        Ok(probability.clamp(0.0, 1.0))
    }
}

#[derive(Clone, Copy)]
struct BattleChoice {
    attacker_won: bool,
    winner_type: CardType,
}

#[derive(Clone, Copy)]
struct BattleContext {
    attack: u8,
    defense: u8,
    attacker_type: CardType,
    defender_type: CardType,
}

/// Re-run one action with a prefix of battle outcomes, using the ordinary
/// placement, retargeting and combo machinery for every probability branch.
fn enumerate_outcomes(
    state: &MatchState,
    action: MoveAction,
    script: &mut Vec<BattleChoice>,
    weight: f64,
    outcomes: &mut Vec<(MatchState, f64)>,
) -> Result<(), MatchError> {
    let mut next = state.clone();
    let mut missing = None;
    let mut choices = script.iter().copied();
    next.apply_action_with(
        action,
        &mut |_, attacker_pos, defender_pos, attacker, defender| {
            let (attack, defense) = effective_stats(attacker, defender);
            let context = BattleContext {
                attack,
                defense,
                attacker_type: attacker.card_type,
                defender_type: defender.card_type,
            };
            let choice = choices.next().unwrap_or_else(|| {
                missing.get_or_insert(context);
                BattleChoice {
                    attacker_won: false,
                    winner_type: context.defender_type,
                }
            });
            let atk_rem = u8::from(choice.attacker_won);
            (
                BattleEvent {
                    attacker_pos,
                    defender_pos,
                    atk_stat: attack,
                    def_stat: defense,
                    atk_roll: attack - atk_rem,
                    def_roll: defense,
                    atk_rem,
                    def_rem: 0,
                    attacker_won: choice.attacker_won,
                },
                choice.winner_type,
            )
        },
    )?;
    let Some(context) = missing else {
        outcomes.push((next, weight));
        return Ok(());
    };
    let p = attacker_win_probability(context.attack, context.defense);
    for (attacker_won, battle_probability, winner_type) in [
        (true, p, context.attacker_type),
        (false, 1.0 - p, context.defender_type),
    ] {
        if battle_probability == 0.0 {
            continue;
        }
        let (promoted, promotion_probability) = match winner_type {
            CardType::P | CardType::M => (CardType::X, 1.0 / 64.0),
            CardType::X => (CardType::A, 1.0 / 128.0),
            CardType::A => (CardType::A, 0.0),
        };
        for (kind, type_probability) in [
            (winner_type, 1.0 - promotion_probability),
            (promoted, promotion_probability),
        ] {
            if type_probability == 0.0 {
                continue;
            }
            script.push(BattleChoice {
                attacker_won,
                winner_type: kind,
            });
            enumerate_outcomes(
                state,
                action,
                script,
                weight * battle_probability * type_probability,
                outcomes,
            )?;
            script.pop();
        }
    }
    Ok(())
}
