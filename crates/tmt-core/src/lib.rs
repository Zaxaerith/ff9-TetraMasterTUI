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

pub use achievements::{ACHIEVEMENT_COUNT, AchievementId, AchievementProgress};
pub use bot_view::{BotView, VisibleCard, VisibleCell, VisiblePlacedCard, VisibleStat};
pub use cards::{CARD_COUNT, CardCatalog, CardInstance, CardSpecies, CardStatProvenance};
pub use career::{
    COLLECTOR_MAX, CareerError, CollectorLevel, INVENTORY_CAP, Inventory, MatchSettlement,
    collector_level,
};
pub use daily::{
    DAILY_SCHEMA_VERSION, DailyChallenge, DailyDate, DailyError, DailyScore, DailySession,
};
pub use i18n::I18nCatalog;
pub use puzzles::{
    PUZZLE_SCHEMA_VERSION, PuzzleCatalog, PuzzleDef, PuzzleDifficulty, PuzzleError, PuzzleGoal,
    PuzzlePlacement, PuzzlePosition, PuzzleSession, PuzzleStatus, PuzzleVerification,
    verify_puzzle_solvable, verify_puzzle_solvable_with_budget,
};
pub use replay::{
    REPLAY_SCHEMA_VERSION, ReplayAction, ReplayError, ReplayMetadata, ReplayPlayer, ReplayRecord,
    ReplayRecorder, ReplaySetup, ReplaySetupKind, ReplayStep,
};
pub use rng::Mulberry32;
pub use rules::{
    BattleEvent, CaptureCause, CaptureEvent, attacker_win_probability, effective_stats, roll_battle,
};
pub use state::{
    BLOCK_COUNT_WEIGHTS, BOARD_SIZE, Board, Cell, HAND_SIZE, Hand, MAX_BLOCKED, MatchError,
    MatchEvent, MatchOutcome, MatchPhase, MatchState, MoveAction, PlacedCard, blocked_count,
};
pub use tmpos::{TMPos, TMPosError};
pub use tutorial::{
    CoachingFeedback, TUTORIAL_LESSON_COUNT, TUTORIAL_SCHEMA_VERSION, TutorialAllowedAction,
    TutorialCatalog, TutorialError, TutorialExerciseDef, TutorialInstruction, TutorialLesson,
    TutorialLessonDef, TutorialProgress, TutorialSession, TutorialStatus, TutorialStepResult,
};
pub use types::{Arrows, CardOrigin, CardType, Direction, Owner, StatReveals, hex_digit};
pub use workshop::{WORKSHOP_CODE_PREFIX, WorkshopDraft, WorkshopError};
pub use world::{
    AiLevelStatus, CardPoolStatus, NPC_POOL_SIZE, PS1_CARD_POOL_WEIGHTS, TournamentAdvance,
    WorldCatalog, WorldDialogueLine, WorldLocation, WorldMapAnchor, WorldNpc, WorldProgressNode,
    WorldProvenance, WorldRegion, WorldTournament, WorldTournamentRound,
};

pub const CRATE_NAME: &str = "tmt-core";
