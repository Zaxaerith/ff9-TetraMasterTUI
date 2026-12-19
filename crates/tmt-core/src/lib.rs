// SPDX-License-Identifier: GPL-3.0-only

pub mod achievements;
pub mod bot_view;
pub mod cards;
pub mod career;
pub mod daily;
pub mod i18n;
pub mod puzzles;
pub mod replay;
pub mod rng;
pub mod rules;
pub mod state;
pub mod tmpos;
pub mod tutorial;
pub mod types;
pub mod workshop;
pub mod world;

pub use bot_view::{BotView, VisibleCard, VisibleCell, VisiblePlacedCard, VisibleStat};
pub use cards::{CARD_COUNT, CardCatalog, CardInstance, CardSpecies};
pub use career::{
    COLLECTOR_MAX, CareerError, CollectorLevel, INVENTORY_CAP, Inventory, MatchSettlement,
    collector_level,
};
pub use i18n::I18nCatalog;
pub use rng::Mulberry32;
pub use rules::{BattleEvent, CaptureCause, CaptureEvent, effective_stats, roll_battle};
pub use state::{
    BLOCK_COUNT_WEIGHTS, BOARD_SIZE, Board, Cell, HAND_SIZE, Hand, MAX_BLOCKED, MatchError,
    MatchEvent, MatchOutcome, MatchPhase, MatchState, MoveAction, PlacedCard, blocked_count,
};
pub use tmpos::{TMPos, TMPosError};
pub use types::{Arrows, CardOrigin, CardType, Direction, Owner, StatReveals, hex_digit};
pub use world::{WorldCatalog, WorldNpc, WorldRegion};

pub const CRATE_NAME: &str = "tmt-core";
