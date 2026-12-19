// SPDX-License-Identifier: GPL-3.0-only

use std::{fmt, str::FromStr};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{BotView, MatchError, MatchState, Owner};

pub const TMPOS_VERSION: u8 = 1;
const PREFIX: &str = "v1:";

/// TMI positions use the masked form; full positions also preserve the
/// authoritative RNG and original card identities for deterministic restarts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "position", rename_all = "snake_case")]
pub enum TMPos {
    Full(Box<MatchState>),
    Masked(Box<BotView>),
}

#[derive(Debug, Error)]
pub enum TMPosError {
    #[error("unsupported TMPos version")]
    Version,
    #[error("invalid TMPos JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    State(#[from] MatchError),
    #[error("masked TMPos does not contain a complete match state")]
    Masked,
    #[error("masked TMPos belongs to the other side")]
    WrongSide,
}

impl TMPos {
    pub fn from_match_state(state: &MatchState) -> Self {
        Self::Full(Box::new(state.clone()))
    }

    pub fn from_bot_view(view: &BotView) -> Self {
        Self::Masked(Box::new(view.clone()))
    }

    pub fn parse(input: &str) -> Result<Self, TMPosError> {
        let payload = input.strip_prefix(PREFIX).ok_or(TMPosError::Version)?;
        let position: Self = serde_json::from_str(payload)?;
        if let Self::Full(state) = &position {
            state.validate()?;
        }
        Ok(position)
    }

    pub fn into_match_state(self) -> Result<MatchState, TMPosError> {
        match self {
            Self::Full(state) => Ok(*state),
            Self::Masked(_) => Err(TMPosError::Masked),
        }
    }

    pub fn to_bot_view(&self, side: Owner) -> Result<BotView, TMPosError> {
        match self {
            Self::Full(state) => Ok(state.bot_view(side)),
            Self::Masked(view) if view.side == side => Ok((**view).clone()),
            Self::Masked(_) => Err(TMPosError::WrongSide),
        }
    }
}

impl FromStr for TMPos {
    type Err = TMPosError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl fmt::Display for TMPos {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let payload = serde_json::to_string(self).map_err(|_| fmt::Error)?;
        write!(f, "{PREFIX}{payload}")
    }
}
