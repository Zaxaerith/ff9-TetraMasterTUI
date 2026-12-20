// SPDX-License-Identifier: GPL-3.0-only

pub mod arena;
pub mod belief;
pub mod coach;
pub mod eval;
mod fast_board;
pub mod meta_stats;
pub mod search;
pub mod tmi;
mod tt;

use tmt_core::{BotView, CardCatalog, MatchState, MoveAction};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AiDifficulty {
    Novice,
    Adept,
    Veteran,
    Master,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SearchConfig {
    pub difficulty: AiDifficulty,
    /// Zero requests a depth-limited search without a wall-clock deadline.
    pub time_budget_ms: u64,
    pub max_depth: u8,
    pub seed: u64,
}

impl Default for SearchConfig {
    fn default() -> Self {
        Self {
            difficulty: AiDifficulty::Adept,
            time_budget_ms: 250,
            max_depth: 4,
            seed: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SearchResult {
    pub best_action: MoveAction,
    pub eval_cp: i32,
    pub expected_win_prob: f32,
    pub nodes: u64,
    pub depth: u8,
    pub pv: Vec<MoveAction>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MultiPvLine {
    pub action: MoveAction,
    pub eval_cp: i32,
    pub expected_win_prob: f32,
    pub pv: Vec<MoveAction>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MultiPvReport {
    pub lines: Vec<MultiPvLine>,
    pub nodes: u64,
    pub depth: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoachTag {
    Best,
    Good,
    Inaccuracy,
    Mistake,
    Blunder,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoachMoveFeedback {
    pub ply: usize,
    pub played_action: MoveAction,
    pub best_action: MoveAction,
    pub played_cp: i32,
    pub best_cp: i32,
    pub delta_cp: i32,
    pub tag: CoachTag,
}

/// Select a legal action for the side to move.
pub fn choose_action(view: &BotView, cfg: SearchConfig) -> SearchResult {
    search::choose(view, cfg, None)
}

/// Select a legal action using an optional `CardCatalog` for belief sampling.
pub fn choose_action_with_catalog(
    view: &BotView,
    cfg: SearchConfig,
    catalog: Option<&CardCatalog>,
) -> SearchResult {
    search::choose_with_catalog(view, cfg, catalog, None)
}

/// Return the top-K candidate lines with centipoint scores, win probabilities, and PVs.
pub fn multi_pv(view: &BotView, cfg: SearchConfig, max_lines: usize) -> MultiPvReport {
    search::multi_pv(view, cfg, None, max_lines)
}

/// Return the top-K candidate lines using an optional `CardCatalog` for belief sampling.
pub fn multi_pv_with_catalog(
    view: &BotView,
    cfg: SearchConfig,
    catalog: Option<&CardCatalog>,
    max_lines: usize,
) -> MultiPvReport {
    search::multi_pv(view, cfg, catalog, max_lines)
}

/// Centipoint estimate from the viewing side's perspective.
pub fn evaluate_position(view: &BotView) -> i32 {
    search::evaluate(view)
}

pub fn scan_decisions_coach(
    initial_state: &MatchState,
    actions: &[MoveAction],
    cfg: SearchConfig,
) -> Vec<CoachMoveFeedback> {
    coach::scan(initial_state, actions, cfg)
}

pub fn core_crate_name() -> &'static str {
    tmt_core::CRATE_NAME
}

#[cfg(test)]
pub(crate) mod fixtures {
    use tmt_core::{Arrows, CardInstance, CardType, MatchState, MoveAction, Owner};

    pub fn card(atk: u8, defense: u8, arrows: u8) -> CardInstance {
        CardInstance {
            species_id: 0,
            arrows: Arrows(arrows),
            atk,
            pdef: defense,
            mdef: defense,
            card_type: CardType::P,
        }
    }

    pub fn selection_game() -> (MatchState, Vec<MoveAction>) {
        let filler = card(0, 0, 0);
        let mut hands = [[filler; 5]; 2];
        hands[0][2] = card(255, 0, 0b0000_0011);
        hands[1][0] = card(0, 0, 0b0001_0100);
        hands[1][1] = card(0, 255, 0b0010_0000);
        let initial = MatchState::with_layout(17, hands, &[], Owner::Player).unwrap();
        let placements = [(0, 15), (0, 1), (1, 14), (1, 2), (2, 5)]
            .map(|(hand_slot, pos)| MoveAction::PlaceCard { hand_slot, pos })
            .to_vec();
        (initial, placements)
    }
}
