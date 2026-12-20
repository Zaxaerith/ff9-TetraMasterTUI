// SPDX-License-Identifier: GPL-3.0-only
//! In-memory puzzle editing and portable workshop codes.

use thiserror::Error;

use crate::cards::CardInstance;
use crate::puzzles::{
    PuzzleDef, PuzzleError, PuzzleGoal, PuzzlePlacement, PuzzleVerification, verify_puzzle_solvable,
};
use crate::state::{BOARD_SIZE, HAND_SIZE, MAX_BLOCKED};
use crate::types::{CardOrigin, Owner};

pub const WORKSHOP_CODE_PREFIX: &str = "TMT-PUZZLE-1:";

#[derive(Debug, Error)]
pub enum WorkshopError {
    #[error("invalid workshop code")]
    InvalidCode,
    #[error("invalid or occupied board position {0}")]
    Position(u8),
    #[error("invalid original card slot")]
    Origin,
    #[error("the board cannot contain more than six blocked cells")]
    TooManyBlocks,
    #[error(transparent)]
    Puzzle(#[from] PuzzleError),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkshopDraft {
    puzzle: PuzzleDef,
}

impl WorkshopDraft {
    pub fn new(puzzle: PuzzleDef) -> Self {
        Self { puzzle }
    }

    pub fn puzzle(&self) -> &PuzzleDef {
        &self.puzzle
    }

    pub fn into_puzzle(self) -> PuzzleDef {
        self.puzzle
    }

    pub fn set_goal(&mut self, goal: PuzzleGoal) {
        self.puzzle.goal = goal;
    }

    pub fn set_seed(&mut self, seed: u32) {
        self.puzzle.position.seed = seed;
    }

    pub fn set_first(&mut self, first: Owner) {
        self.puzzle.position.first = first;
    }

    pub fn set_identity(&mut self, id: String, name_key: String) {
        self.puzzle.id = id;
        self.puzzle.name_key = name_key;
    }

    pub fn set_blocked(&mut self, pos: u8, blocked: bool) -> Result<(), WorkshopError> {
        let position = &mut self.puzzle.position;
        if usize::from(pos) >= BOARD_SIZE || position.placed.iter().any(|card| card.pos == pos) {
            return Err(WorkshopError::Position(pos));
        }
        if blocked {
            if !position.blocked.contains(&pos) {
                if position.blocked.len() == MAX_BLOCKED {
                    return Err(WorkshopError::TooManyBlocks);
                }
                position.blocked.push(pos);
                position.blocked.sort_unstable();
            }
        } else {
            position.blocked.retain(|&existing| existing != pos);
        }
        Ok(())
    }

    /// Move a card out of its original hand slot, or reposition an existing card.
    pub fn place_card(
        &mut self,
        origin: CardOrigin,
        pos: u8,
        owner: Owner,
    ) -> Result<(), WorkshopError> {
        if usize::from(origin.hand_slot) >= HAND_SIZE {
            return Err(WorkshopError::Origin);
        }
        let position = &mut self.puzzle.position;
        if usize::from(pos) >= BOARD_SIZE
            || position.blocked.contains(&pos)
            || position
                .placed
                .iter()
                .any(|card| card.pos == pos && card.origin != origin)
        {
            return Err(WorkshopError::Position(pos));
        }
        if let Some(card) = position
            .placed
            .iter_mut()
            .find(|card| card.origin == origin)
        {
            card.pos = pos;
            card.owner = owner;
        } else {
            let card = position.hands[origin.owner.index()][usize::from(origin.hand_slot)]
                .take()
                .ok_or(WorkshopError::Origin)?;
            position.placed.push(PuzzlePlacement {
                pos,
                origin,
                owner,
                card,
            });
        }
        position.placed.sort_by_key(|card| card.pos);
        Ok(())
    }

    pub fn return_card(&mut self, origin: CardOrigin) -> Result<(), WorkshopError> {
        let position = &mut self.puzzle.position;
        let index = position
            .placed
            .iter()
            .position(|card| card.origin == origin)
            .ok_or(WorkshopError::Origin)?;
        let slot = position.hands[origin.owner.index()]
            .get_mut(usize::from(origin.hand_slot))
            .ok_or(WorkshopError::Origin)?;
        if slot.is_some() {
            return Err(WorkshopError::Origin);
        }
        *slot = Some(position.placed.remove(index).card);
        Ok(())
    }

    pub fn set_card(
        &mut self,
        origin: CardOrigin,
        card: CardInstance,
    ) -> Result<(), WorkshopError> {
        let position = &mut self.puzzle.position;
        if let Some(placed) = position
            .placed
            .iter_mut()
            .find(|placed| placed.origin == origin)
        {
            placed.card = card;
        } else {
            let slot = position.hands[origin.owner.index()]
                .get_mut(usize::from(origin.hand_slot))
                .and_then(Option::as_mut)
                .ok_or(WorkshopError::Origin)?;
            *slot = card;
        }
        Ok(())
    }

    pub fn validate(&self) -> Result<PuzzleVerification, WorkshopError> {
        Ok(verify_puzzle_solvable(&self.puzzle)?)
    }

    /// Versioned, single-line ASCII encoding of the puzzle's JSON bytes.
    pub fn export_code(&self) -> Result<String, WorkshopError> {
        self.puzzle.start()?;
        let bytes = serde_json::to_vec(&self.puzzle)?;
        let digits = b"0123456789ABCDEF";
        let mut code = String::from(WORKSHOP_CODE_PREFIX);
        for byte in bytes {
            code.push(digits[usize::from(byte >> 4)] as char);
            code.push(digits[usize::from(byte & 15)] as char);
        }
        Ok(code)
    }

    pub fn import_code(code: &str) -> Result<Self, WorkshopError> {
        let hex = code
            .strip_prefix(WORKSHOP_CODE_PREFIX)
            .ok_or(WorkshopError::InvalidCode)?;
        if !hex.len().is_multiple_of(2) || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(WorkshopError::InvalidCode);
        }
        let bytes = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| WorkshopError::InvalidCode)?;
        let puzzle: PuzzleDef = serde_json::from_slice(&bytes)?;
        puzzle.start()?;
        Ok(Self::new(puzzle))
    }
}
