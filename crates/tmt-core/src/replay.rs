// SPDX-License-Identifier: GPL-3.0-only
//! Versioned, deterministic match recording and playback.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::cards::CardInstance;
use crate::state::{Cell, HAND_SIZE, MatchError, MatchEvent, MatchState, MoveAction};
use crate::types::Owner;

pub const REPLAY_SCHEMA_VERSION: u8 = 1;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayMetadata {
    pub label: String,
    pub opponent_id: Option<String>,
    pub date: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplaySetupKind {
    Random,
    Fixed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplaySetup {
    pub kind: ReplaySetupKind,
    pub seed: u32,
    pub hands: [[CardInstance; HAND_SIZE]; 2],
    pub blocked: Vec<u8>,
    pub first: Owner,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReplayAction {
    Move(MoveAction),
    Rematch,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayStep {
    pub action: ReplayAction,
    pub events: Vec<MatchEvent>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayRecord {
    pub schema_version: u8,
    pub metadata: ReplayMetadata,
    pub setup: ReplaySetup,
    pub steps: Vec<ReplayStep>,
}

#[derive(Debug, Error)]
pub enum ReplayError {
    #[error("unsupported replay schema version {0}")]
    Version(u8),
    #[error("initial replay snapshot differs from the seeded layout")]
    SetupMismatch,
    #[error("recorded events differ at step {0}")]
    EventMismatch(usize),
    #[error("replay action {index} is invalid: {error}")]
    InvalidAction { index: usize, error: MatchError },
    #[error("replay step {0} is out of range")]
    InvalidCursor(usize),
    #[error(transparent)]
    Match(#[from] MatchError),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

impl ReplayRecord {
    pub fn new(seed: u32, hands: [[CardInstance; HAND_SIZE]; 2], metadata: ReplayMetadata) -> Self {
        let state = MatchState::new(seed, hands);
        Self {
            schema_version: REPLAY_SCHEMA_VERSION,
            metadata,
            setup: ReplaySetup {
                kind: ReplaySetupKind::Random,
                seed,
                hands,
                blocked: blocked_positions(&state),
                first: state.turn(),
            },
            steps: Vec::new(),
        }
    }

    pub fn with_layout(
        seed: u32,
        hands: [[CardInstance; HAND_SIZE]; 2],
        blocked: &[u8],
        first: Owner,
        metadata: ReplayMetadata,
    ) -> Result<Self, ReplayError> {
        let state = MatchState::with_layout(seed, hands, blocked, first)?;
        Ok(Self {
            schema_version: REPLAY_SCHEMA_VERSION,
            metadata,
            setup: ReplaySetup {
                kind: ReplaySetupKind::Fixed,
                seed,
                hands,
                blocked: blocked_positions(&state),
                first,
            },
            steps: Vec::new(),
        })
    }

    pub fn from_json(json: &str) -> Result<Self, ReplayError> {
        let record: Self = serde_json::from_str(json)?;
        record.frames()?;
        Ok(record)
    }

    pub fn to_json(&self) -> Result<String, ReplayError> {
        Ok(serde_json::to_string(self)?)
    }

    pub fn initial_state(&self) -> Result<MatchState, ReplayError> {
        if self.schema_version != REPLAY_SCHEMA_VERSION {
            return Err(ReplayError::Version(self.schema_version));
        }
        let setup = &self.setup;
        let state = match setup.kind {
            ReplaySetupKind::Random => MatchState::new(setup.seed, setup.hands),
            ReplaySetupKind::Fixed => {
                MatchState::with_layout(setup.seed, setup.hands, &setup.blocked, setup.first)?
            }
        };
        state.validate()?;
        if blocked_positions(&state) != setup.blocked || state.turn() != setup.first {
            return Err(ReplayError::SetupMismatch);
        }
        Ok(state)
    }

    fn frames(&self) -> Result<Vec<MatchState>, ReplayError> {
        let mut state = self.initial_state()?;
        let mut frames = vec![state.clone()];
        for (index, step) in self.steps.iter().enumerate() {
            let events = apply_replay_action(&mut state, step.action)
                .map_err(|error| ReplayError::InvalidAction { index, error })?;
            if events != step.events {
                return Err(ReplayError::EventMismatch(index));
            }
            frames.push(state.clone());
        }
        Ok(frames)
    }
}

fn blocked_positions(state: &MatchState) -> Vec<u8> {
    state
        .board()
        .iter()
        .enumerate()
        .filter_map(|(pos, cell)| (*cell == Cell::Blocked).then_some(pos as u8))
        .collect()
}

fn apply_replay_action(
    state: &mut MatchState,
    action: ReplayAction,
) -> Result<Vec<MatchEvent>, MatchError> {
    match action {
        ReplayAction::Move(action) => state.apply_action(action),
        ReplayAction::Rematch => {
            state.rematch()?;
            Ok(Vec::new())
        }
    }
}

#[derive(Clone, Debug)]
pub struct ReplayRecorder {
    record: ReplayRecord,
    state: MatchState,
}

impl ReplayRecorder {
    pub fn new(record: ReplayRecord) -> Result<Self, ReplayError> {
        let state = record.frames()?.pop().expect("initial replay frame");
        Ok(Self { record, state })
    }

    pub fn state(&self) -> &MatchState {
        &self.state
    }

    pub fn record(&self) -> &ReplayRecord {
        &self.record
    }

    pub fn apply_action(&mut self, action: ReplayAction) -> Result<&ReplayStep, ReplayError> {
        let events = apply_replay_action(&mut self.state, action)?;
        self.record.steps.push(ReplayStep { action, events });
        Ok(self.record.steps.last().expect("recorded step"))
    }

    pub fn into_record(self) -> ReplayRecord {
        self.record
    }
}

#[derive(Clone, Debug)]
pub struct ReplayPlayer {
    record: ReplayRecord,
    frames: Vec<MatchState>,
    cursor: usize,
}

impl ReplayPlayer {
    pub fn new(record: ReplayRecord) -> Result<Self, ReplayError> {
        let frames = record.frames()?;
        Ok(Self {
            record,
            frames,
            cursor: 0,
        })
    }

    pub fn state(&self) -> &MatchState {
        &self.frames[self.cursor]
    }

    pub fn record(&self) -> &ReplayRecord {
        &self.record
    }

    pub const fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn seek(&mut self, cursor: usize) -> Result<&MatchState, ReplayError> {
        if cursor >= self.frames.len() {
            return Err(ReplayError::InvalidCursor(cursor));
        }
        self.cursor = cursor;
        Ok(self.state())
    }

    pub fn step_forward(&mut self) -> Option<&ReplayStep> {
        let step = self.record.steps.get(self.cursor)?;
        self.cursor += 1;
        Some(step)
    }

    pub fn step_back(&mut self) -> Option<&MatchState> {
        self.cursor = self.cursor.checked_sub(1)?;
        Some(self.state())
    }
}
