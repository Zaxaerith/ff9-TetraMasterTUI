// SPDX-License-Identifier: GPL-3.0-only
//! Date-seeded daily challenges using ordinary match rules.

use std::{fmt, str::FromStr};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::cards::{CardCatalog, CardInstance};
use crate::replay::{
    ReplayAction, ReplayError, ReplayMetadata, ReplayRecord, ReplayRecorder, ReplaySetup,
};
use crate::rng::Mulberry32;
use crate::state::{HAND_SIZE, MatchOutcome, MatchPhase, MatchState, MoveAction};
use crate::world::{WorldCatalog, WorldNpc};

pub const DAILY_SCHEMA_VERSION: u8 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DailyDate {
    pub year: u16,
    pub month: u8,
    pub day: u8,
}

impl DailyDate {
    pub fn new(year: u16, month: u8, day: u8) -> Result<Self, DailyError> {
        let date = Self { year, month, day };
        date.validate()?;
        Ok(date)
    }

    fn validate(self) -> Result<(), DailyError> {
        let leap = self.year.is_multiple_of(4)
            && (!self.year.is_multiple_of(100) || self.year.is_multiple_of(400));
        let days = match self.month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 if leap => 29,
            2 => 28,
            _ => return Err(DailyError::InvalidDate),
        };
        if self.year == 0 || self.year > 9999 || self.day == 0 || self.day > days {
            return Err(DailyError::InvalidDate);
        }
        Ok(())
    }

    pub const fn seed(self) -> u32 {
        self.year as u32 * 10_000 + self.month as u32 * 100 + self.day as u32
    }
}

impl fmt::Display for DailyDate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

impl FromStr for DailyDate {
    type Err = DailyError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        let mut parts = input.split('-');
        let year = parts.next().ok_or(DailyError::InvalidDate)?;
        let month = parts.next().ok_or(DailyError::InvalidDate)?;
        let day = parts.next().ok_or(DailyError::InvalidDate)?;
        if year.len() != 4
            || month.len() != 2
            || day.len() != 2
            || !input
                .bytes()
                .all(|byte| byte == b'-' || byte.is_ascii_digit())
            || parts.next().is_some()
        {
            return Err(DailyError::InvalidDate);
        }
        Self::new(
            year.parse().map_err(|_| DailyError::InvalidDate)?,
            month.parse().map_err(|_| DailyError::InvalidDate)?,
            day.parse().map_err(|_| DailyError::InvalidDate)?,
        )
    }
}

#[derive(Debug, Error)]
pub enum DailyError {
    #[error("invalid Gregorian date")]
    InvalidDate,
    #[error("unsupported daily schema version {0}")]
    Version(u8),
    #[error("the world has no opponents")]
    NoOpponents,
    #[error("card species {0} is missing")]
    MissingSpecies(u8),
    #[error(transparent)]
    Replay(#[from] ReplayError),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DailyChallenge {
    pub schema_version: u8,
    pub date: DailyDate,
    pub opponent_id: String,
    pub setup: ReplaySetup,
}

impl DailyChallenge {
    /// Deal both sides from the selected NPC's weighted deck so every attempt
    /// has the same cards, stones, first mover and initial battle RNG.
    pub fn generate(
        date: DailyDate,
        cards: &CardCatalog,
        world: &WorldCatalog,
    ) -> Result<Self, DailyError> {
        date.validate()?;
        let mut rng = Mulberry32::new(date.seed());
        let npcs: Vec<_> = world
            .regions
            .iter()
            .flat_map(|region| &region.npcs)
            .collect();
        if npcs.is_empty() {
            return Err(DailyError::NoOpponents);
        }
        let npc = npcs[rng.next_u32_bound(npcs.len() as u32) as usize];
        let hands = [
            deal_hand(cards, world, npc, &mut rng)?,
            deal_hand(cards, world, npc, &mut rng)?,
        ];
        let record = ReplayRecord::new(rng.next_u32(), hands, ReplayMetadata::default());
        Ok(Self {
            schema_version: DAILY_SCHEMA_VERSION,
            date,
            opponent_id: npc.id.clone(),
            setup: record.setup,
        })
    }

    pub fn start(&self) -> Result<DailySession, DailyError> {
        self.date.validate()?;
        if self.schema_version != DAILY_SCHEMA_VERSION {
            return Err(DailyError::Version(self.schema_version));
        }
        let record = ReplayRecord {
            schema_version: crate::replay::REPLAY_SCHEMA_VERSION,
            metadata: ReplayMetadata {
                label: "Daily Challenge".into(),
                opponent_id: Some(self.opponent_id.clone()),
                date: Some(self.date.to_string()),
            },
            setup: self.setup.clone(),
            steps: Vec::new(),
        };
        Ok(DailySession {
            recorder: ReplayRecorder::new(record)?,
        })
    }
}

fn deal_hand(
    cards: &CardCatalog,
    world: &WorldCatalog,
    npc: &WorldNpc,
    rng: &mut Mulberry32,
) -> Result<[CardInstance; HAND_SIZE], DailyError> {
    let mut hand = Vec::with_capacity(HAND_SIZE);
    for _ in 0..HAND_SIZE {
        let id = world.draw_species(npc, rng);
        let species = cards.get(id).ok_or(DailyError::MissingSpecies(id))?;
        hand.push(species.roll_instance(rng));
    }
    Ok(hand.try_into().expect("five daily cards"))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DailyScore {
    pub points: u8,
    pub opponent_points: u8,
    pub outcome: MatchOutcome,
}

#[derive(Clone, Debug)]
pub struct DailySession {
    recorder: ReplayRecorder,
}

impl DailySession {
    pub fn state(&self) -> &MatchState {
        self.recorder.state()
    }

    pub fn apply_action(
        &mut self,
        action: MoveAction,
    ) -> Result<&crate::replay::ReplayStep, DailyError> {
        Ok(self.recorder.apply_action(ReplayAction::Move(action))?)
    }

    pub fn score(&self) -> Option<DailyScore> {
        let MatchPhase::Finished(outcome) = self.state().phase() else {
            return None;
        };
        let [points, opponent_points] = self.state().score();
        Some(DailyScore {
            points,
            opponent_points,
            outcome: outcome.clone(),
        })
    }

    pub fn replay(&self) -> &ReplayRecord {
        self.recorder.record()
    }

    pub fn into_replay(self) -> ReplayRecord {
        self.recorder.into_record()
    }
}
