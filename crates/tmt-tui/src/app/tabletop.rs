// SPDX-License-Identifier: GPL-3.0-only
//! 4×4 Tetra Master Tabletop Match Session (`app/tabletop.rs`):
//! - Ultra-crisp 1-row royal HUD + 1-row clickable footer pill bar (reclaims 6 rows for HD 4×4 board!)
//! - Supports Quick Match, Local 2P Hotseat (with anti-peek curtain), External TMI v1,
//!   Gaia Career / Treno Tournament, Official 16 Puzzles & Workshop Playtest (`PuzzleSession`),
//!   5-Lesson Interactive Tutorial (`TutorialSession`), and Daily Challenge (`DailySession`)
//! - Live `ReplayRecorder` recording for Quick / Career / Tournament / Daily / Local 2P matches
//! - Pending `MatchEvent` queue for real-time `AchievementProgress::record_events` evaluation

use crate::app::career::CareerMatchContext;
use crate::app::modes::{OpponentKind, QuickPoolTier};
use crate::data::{Data, Locale, pick4};
use crate::input::{AnimSpeed, PromptGlyphs};
use crate::presenter::Presenter;
use crate::renderer::halfblock::GraphicsMode;
use crate::renderer::sprite_loader::Sprites;
use crate::theme::ThemePalette;
use crate::tmi_client::AiMoveJob;
use crate::widgets::board::{BoardRenderParams, LayoutTier, TabletopLayout, render_board};
use crate::widgets::button_bar::{ButtonOrientation, ButtonSpec, HitRect, render_button_bar};
use crate::widgets::card_detail::{InspectedCard, render_card_inspector};
use crate::widgets::hand::{render_left_column, render_player_hand};
use crate::widgets::prize::{PrizeOption, PrizeRenderResult, render_prize_overlay};
use crate::widgets::{centered_rect, draw_centered_text, draw_text_clipped, render_ff9_panel};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Modifier, Style},
};
use std::time::Duration;
use tmt_core::{
    CardInstance, Cell, CoachingFeedback, DailyChallenge, DailyDate, DailySession, HAND_SIZE,
    MatchEvent, MatchOutcome, MatchPhase, MatchState, MoveAction, Mulberry32, Owner, PuzzleDef,
    PuzzleGoal, PuzzleSession, PuzzleStatus, ReplayAction, ReplayMetadata, ReplayRecord,
    ReplayRecorder, TutorialLesson, TutorialSession, TutorialStatus, VisibleCell,
};
use unicode_width::UnicodeWidthStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabletopFocus {
    Hand,
    Board,
    InspectBoard,
}

#[derive(Debug, Clone)]
pub struct PuzzlePlayState {
    pub puzzle_idx: Option<usize>,
    pub puzzle: PuzzleDef,
    pub session: PuzzleSession,
    pub show_hint: bool,
    pub from_workshop: bool,
    pub result_cursor: usize,
    pub recorded: bool,
}

#[derive(Debug, Clone)]
pub struct TutorialPlayState {
    pub lesson: TutorialLesson,
    pub session: TutorialSession,
    pub last_feedback: Option<(CoachingFeedback, String)>,
    pub result_cursor: usize,
    pub recorded: bool,
}

#[derive(Debug, Clone)]
pub struct DailyPlayState {
    pub date: DailyDate,
    pub challenge: DailyChallenge,
    pub session: DailySession,
    pub npc_name: String,
    pub settled: bool,
}

#[derive(Debug, Clone)]
pub enum TabletopMode {
    Standard,
    Puzzle(Box<PuzzlePlayState>),
    Tutorial(Box<TutorialPlayState>),
    Daily(Box<DailyPlayState>),
}

pub struct MatchSession {
    pub state: MatchState,
    pub seed: u32,
    pub opponent: OpponentKind,
    pub pool_tier: QuickPoolTier,
    pub engine_p2: Option<String>,
    pub career_ctx: Option<CareerMatchContext>,
    pub career_settled: bool,
    pub mode: TabletopMode,
    pub recorder: Option<ReplayRecorder>,
    pub replay_saved: bool,
    pub match_achievements_recorded: bool,
    pub pending_achievement_events: Vec<MatchEvent>,
    pub focus: TabletopFocus,
    pub hand_cursor: usize,
    pub locked_slot: Option<usize>,
    pub board_cursor: u8,
    pub presenter: Presenter,
    pub battle_log: Vec<String>,
    pub ai_job: Option<AiMoveJob>,
    pub prize_cursor: usize,
    pub prize_button_cursor: usize,
    pub prize_claimed: bool,
    pub pending_curtain: Option<Owner>,
}

impl MatchSession {
    pub fn start(
        data: &Data,
        opponent: OpponentKind,
        pool_tier: QuickPoolTier,
        seed: u32,
        engine_p2: Option<String>,
        anim_speed: AnimSpeed,
        locale: Locale,
    ) -> Self {
        let mut rng = Mulberry32::new(seed);
        let max_id = pool_tier.max_species_id();
        let p1_hand = data.deal_quick_hand(max_id, &mut rng);
        let p2_hand = data.deal_quick_hand(max_id, &mut rng);
        let match_seed = seed.wrapping_add(1);
        let mut state = MatchState::new(match_seed, [p1_hand, p2_hand]);
        if matches!(opponent, OpponentKind::Local2P | OpponentKind::ExternalTmi) {
            state.set_symmetric_target_selection(true);
        }
        let label = match opponent {
            OpponentKind::Local2P => "Local 2P".to_string(),
            OpponentKind::ExternalTmi => "External TMI".to_string(),
            _ => format!("Quick ({})", opponent.label(Locale::En)),
        };
        let record = ReplayRecord::new(
            match_seed,
            [p1_hand, p2_hand],
            ReplayMetadata {
                label,
                opponent_id: None,
                date: Some(crate::app::daily::today_daily_date().to_string()),
            },
        );
        let recorder = ReplayRecorder::new(record).ok();
        Self::from_state(
            state,
            seed,
            opponent,
            pool_tier,
            engine_p2,
            None,
            TabletopMode::Standard,
            recorder,
            anim_speed,
            locale,
            true,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn start_career(
        p1_hand: [CardInstance; HAND_SIZE],
        p2_hand: [CardInstance; HAND_SIZE],
        opponent: OpponentKind,
        seed: u32,
        career_ctx: CareerMatchContext,
        anim_speed: AnimSpeed,
        locale: Locale,
    ) -> Self {
        let match_seed = seed.wrapping_add(1);
        let state = MatchState::new(match_seed, [p1_hand, p2_hand]);
        let label = if let Some(round) = career_ctx.tournament_round {
            format!("Treno Cup R{round} vs {}", career_ctx.npc_name)
        } else {
            format!("Career vs {}", career_ctx.npc_name)
        };
        let record = ReplayRecord::new(
            match_seed,
            [p1_hand, p2_hand],
            ReplayMetadata {
                label,
                opponent_id: Some(career_ctx.npc_id.clone()),
                date: Some(crate::app::daily::today_daily_date().to_string()),
            },
        );
        let recorder = ReplayRecorder::new(record).ok();
        Self::from_state(
            state,
            seed,
            opponent,
            QuickPoolTier::AllGaia,
            None,
            Some(career_ctx),
            TabletopMode::Standard,
            recorder,
            anim_speed,
            locale,
            true,
        )
    }

    pub fn start_puzzle(
        puzzle: PuzzleDef,
        puzzle_idx: Option<usize>,
        from_workshop: bool,
        anim_speed: AnimSpeed,
        locale: Locale,
    ) -> Result<Self, String> {
        let ps = PuzzleSession::new(&puzzle).map_err(|e| e.to_string())?;
        let state = ps.state().clone();
        let seed = puzzle.position.seed;
        Ok(Self::from_state(
            state,
            seed,
            OpponentKind::AiVeteran,
            QuickPoolTier::AllGaia,
            None,
            None,
            TabletopMode::Puzzle(Box::new(PuzzlePlayState {
                puzzle_idx,
                puzzle,
                session: ps,
                show_hint: false,
                from_workshop,
                result_cursor: 0,
                recorded: false,
            })),
            None,
            anim_speed,
            locale,
            false,
        ))
    }

    pub fn start_tutorial(
        data: &Data,
        lesson: TutorialLesson,
        anim_speed: AnimSpeed,
        locale: Locale,
    ) -> Result<Self, String> {
        let ts = data.tutorials.session(lesson).map_err(|e| e.to_string())?;
        let state = ts.state().clone();
        let mut session = Self::from_state(
            state,
            0,
            OpponentKind::AiNovice,
            QuickPoolTier::AllGaia,
            None,
            None,
            TabletopMode::Tutorial(Box::new(TutorialPlayState {
                lesson,
                session: ts,
                last_feedback: None,
                result_cursor: 0,
                recorded: false,
            })),
            None,
            anim_speed,
            locale,
            false,
        );
        session.sync_tutorial_cursors();
        Ok(session)
    }

    pub fn start_daily(
        data: &Data,
        date: DailyDate,
        challenge: DailyChallenge,
        anim_speed: AnimSpeed,
        locale: Locale,
    ) -> Result<Self, String> {
        let ds = challenge.start().map_err(|e| e.to_string())?;
        let state = ds.state().clone();
        let npc = data.world.npc(&challenge.opponent_id);
        let npc_name = npc
            .map(|n| data.text(locale, &n.name_key).to_string())
            .unwrap_or_else(|| challenge.opponent_id.clone());
        let opp_kind = match npc.map_or(2, |n| n.ai_level) {
            0 => OpponentKind::AiNovice,
            1 => OpponentKind::AiAdept,
            2 => OpponentKind::AiVeteran,
            _ => OpponentKind::AiMaster,
        };
        let seed = challenge.setup.seed;
        Ok(Self::from_state(
            state,
            seed,
            opp_kind,
            QuickPoolTier::AllGaia,
            None,
            None,
            TabletopMode::Daily(Box::new(DailyPlayState {
                date,
                challenge,
                session: ds,
                npc_name,
                settled: false,
            })),
            None,
            anim_speed,
            locale,
            true,
        ))
    }

    #[allow(clippy::too_many_arguments)]
    fn from_state(
        state: MatchState,
        seed: u32,
        opponent: OpponentKind,
        pool_tier: QuickPoolTier,
        engine_p2: Option<String>,
        career_ctx: Option<CareerMatchContext>,
        mode: TabletopMode,
        recorder: Option<ReplayRecorder>,
        anim_speed: AnimSpeed,
        locale: Locale,
        play_coin_toss: bool,
    ) -> Self {
        let first = state.turn();
        let mut presenter = Presenter::new();
        if play_coin_toss {
            presenter.push_coin_toss(first, anim_speed);
        }

        let first_msg = match first {
            Owner::Player => pick4(
                locale,
                "• 先手：■ 蓝方",
                "• 先手：■ 藍方",
                "• First: ■ Blue",
                "• 先攻：■ 青",
            ),
            Owner::Opponent => pick4(
                locale,
                "• 先手：◆ 红方",
                "• 先手：◆ 紅方",
                "• First: ◆ Red",
                "• 先攻：◆ 赤",
            ),
        };

        let pending_curtain = if opponent == OpponentKind::Local2P {
            Some(first)
        } else {
            None
        };

        let mut session = Self {
            state,
            seed,
            opponent,
            pool_tier,
            engine_p2,
            career_ctx,
            career_settled: false,
            mode,
            recorder,
            replay_saved: false,
            match_achievements_recorded: false,
            pending_achievement_events: Vec::new(),
            focus: TabletopFocus::Hand,
            hand_cursor: 0,
            locked_slot: None,
            board_cursor: 5,
            presenter,
            battle_log: vec![first_msg.to_string()],
            ai_job: None,
            prize_cursor: 0,
            prize_button_cursor: 0,
            prize_claimed: false,
            pending_curtain,
        };
        session.snap_hand_cursor_to_available();
        session.snap_board_cursor_to_empty();
        session
    }

    pub fn sync_tutorial_cursors(&mut self) {
        if let TabletopMode::Tutorial(ref t) = self.mode
            && let Some(expected) = t.session.expected_action()
        {
            match expected {
                MoveAction::PlaceCard { hand_slot, pos } => {
                    self.hand_cursor = usize::from(hand_slot);
                    self.board_cursor = pos;
                }
                MoveAction::SelectBattleTarget { defender_pos } => {
                    self.board_cursor = defender_pos;
                    self.focus = TabletopFocus::Board;
                }
            }
        }
    }

    pub fn active_viewer(&self) -> Owner {
        if self.opponent == OpponentKind::Local2P {
            self.state.turn()
        } else {
            Owner::Player
        }
    }

    pub fn is_human_turn(&self) -> bool {
        if self.is_finished() {
            return false;
        }
        match &self.mode {
            TabletopMode::Tutorial(t) => t.session.status() == TutorialStatus::Practicing,
            TabletopMode::Puzzle(p) => {
                p.session.status() == PuzzleStatus::InProgress && self.state.turn() == Owner::Player
            }
            _ => self.opponent == OpponentKind::Local2P || self.state.turn() == Owner::Player,
        }
    }

    pub fn is_finished(&self) -> bool {
        match &self.mode {
            TabletopMode::Puzzle(p) => p.session.status() != PuzzleStatus::InProgress,
            TabletopMode::Tutorial(t) => t.session.status() != TutorialStatus::Practicing,
            _ => matches!(self.state.phase(), MatchPhase::Finished(_)),
        }
    }

    pub fn is_puzzle(&self) -> bool {
        matches!(self.mode, TabletopMode::Puzzle(_))
    }

    pub fn is_tutorial(&self) -> bool {
        matches!(self.mode, TabletopMode::Tutorial(_))
    }

    /// Eligible prize options for the winning human (Player in standard/career/daily, or Red in Local 2P).
    pub fn prize_options(&self) -> Vec<PrizeOption> {
        if matches!(
            self.mode,
            TabletopMode::Puzzle(_) | TabletopMode::Tutorial(_)
        ) {
            return Vec::new();
        }
        let MatchPhase::Finished(MatchOutcome::PrizePick {
            winner,
            eligible_positions,
            ..
        }) = self.state.phase()
        else {
            return Vec::new();
        };
        if *winner != Owner::Player && self.opponent != OpponentKind::Local2P {
            return Vec::new();
        }
        eligible_positions
            .iter()
            .filter_map(|&pos| {
                self.state.board()[pos as usize]
                    .occupied()
                    .map(|p| PrizeOption {
                        board_pos: pos,
                        card: p.card,
                    })
            })
            .collect()
    }

    pub fn snap_hand_cursor_to_available(&mut self) {
        let viewer = self.active_viewer();
        let hand = self.state.hand(viewer);
        if hand[self.hand_cursor].is_some() {
            return;
        }
        if let Some(slot) = hand.iter().position(Option::is_some) {
            self.hand_cursor = slot;
        }
    }

    pub fn snap_board_cursor_to_empty(&mut self) {
        if self.state.board()[self.board_cursor as usize] == Cell::Empty {
            return;
        }
        if let Some(pos) = self.state.board().iter().position(|&c| c == Cell::Empty) {
            self.board_cursor = pos as u8;
        }
    }

    pub fn move_hand_cursor(&mut self, delta: isize) {
        let viewer = self.active_viewer();
        let hand = self.state.hand(viewer);
        for step in 1..=5 {
            let next = (self.hand_cursor as isize + delta * step).rem_euclid(5) as usize;
            if hand[next].is_some() {
                self.hand_cursor = next;
                return;
            }
        }
    }

    pub fn move_board_cursor(&mut self, dr: i8, dc: i8) {
        let r = ((self.board_cursor / 4) as i8 + dr).rem_euclid(4) as u8;
        let c = ((self.board_cursor % 4) as i8 + dc).rem_euclid(4) as u8;
        self.board_cursor = r * 4 + c;
    }

    /// Build final `ReplayRecord` for Quick / Career / Tournament / Daily / Local 2P matches.
    pub fn snapshot_replay(&self) -> Option<ReplayRecord> {
        match &self.mode {
            TabletopMode::Daily(d) => Some(d.session.replay().clone()),
            TabletopMode::Standard => self.recorder.as_ref().map(|r| r.record().clone()),
            _ => None,
        }
    }

    pub fn apply_action(
        &mut self,
        action: MoveAction,
        data: &Data,
        anim_speed: AnimSpeed,
        locale: Locale,
    ) {
        let actor = self.state.turn();
        let placed_species = match action {
            MoveAction::PlaceCard { hand_slot, .. } => {
                self.state.hand(actor)[hand_slot as usize].map(|c| c.species_id)
            }
            MoveAction::SelectBattleTarget { .. } => None,
        };

        let events = match &mut self.mode {
            TabletopMode::Puzzle(p) => {
                let Ok(ev) = p.session.apply_action(action) else {
                    return;
                };
                self.state = p.session.state().clone();
                ev
            }
            TabletopMode::Tutorial(t) => {
                let res = t.session.apply_action(action);
                self.state = t.session.state().clone();
                let fb_text = localized_coaching_feedback(data, locale, &t.session, res.feedback);
                t.last_feedback = Some((res.feedback, fb_text.clone()));
                if !matches!(
                    res.feedback,
                    CoachingFeedback::Correct
                        | CoachingFeedback::ExerciseComplete
                        | CoachingFeedback::LessonComplete
                ) {
                    self.battle_log.push(format!("! {fb_text}"));
                    self.locked_slot = None;
                    return;
                }
                self.battle_log.push(format!("★ {fb_text}"));
                res.events
            }
            TabletopMode::Daily(d) => {
                let Ok(step) = d.session.apply_action(action) else {
                    return;
                };
                let ev = step.events.clone();
                self.state = d.session.state().clone();
                ev
            }
            TabletopMode::Standard => {
                let Ok(ev) = self.state.apply_action(action) else {
                    return;
                };
                if let Some(rec) = &mut self.recorder {
                    let _ = rec.apply_action(ReplayAction::Move(action));
                }
                ev
            }
        };

        if !matches!(self.mode, TabletopMode::Tutorial(_)) {
            self.pending_achievement_events
                .extend(events.iter().cloned());
        }

        match action {
            MoveAction::PlaceCard { pos, .. } => {
                self.presenter.push_card_place(pos, anim_speed);
                let coord = format!("{}{}", (b'A' + (pos % 4)) as char, (pos / 4) + 1);
                let who = match actor {
                    Owner::Player => "■",
                    Owner::Opponent => "◆",
                };
                let cname = placed_species
                    .map(|id| data.card_name(locale, id))
                    .unwrap_or("Card");
                self.battle_log.push(format!("• {who} {cname} → {coord}"));
            }
            MoveAction::SelectBattleTarget { defender_pos } => {
                let coord = format!(
                    "{}{}",
                    (b'A' + (defender_pos % 4)) as char,
                    (defender_pos / 4) + 1
                );
                self.battle_log.push(format!("• ⚔ Target → {coord}"));
            }
        }

        for ev in &events {
            match ev {
                MatchEvent::Battle(b) => {
                    let winner = if b.attacker_won { "ATK" } else { "DEF" };
                    self.battle_log.push(format!(
                        "  ⚔ {:02}→{:02} vs {:02}→{:02} ({winner})",
                        b.atk_stat, b.atk_rem, b.def_stat, b.def_rem
                    ));
                }
                MatchEvent::TypeUpgrade { from, to, .. } => {
                    self.battle_log.push(format!(
                        "  ★ TYPE UP! {}→{}",
                        from.as_char(),
                        to.as_char()
                    ));
                }
                MatchEvent::Capture(c) => {
                    if c.cause == tmt_core::CaptureCause::Combo {
                        let coord = format!("{}{}", (b'A' + (c.pos % 4)) as char, (c.pos / 4) + 1);
                        self.battle_log.push(format!("  ★ COMBO! {coord}"));
                    }
                }
            }
        }

        self.presenter.push_match_events(&events, anim_speed);
        self.locked_slot = None;

        match self.state.phase().clone() {
            MatchPhase::SelectBattleTarget {
                pending_targets, ..
            } => {
                if let Some(&first_target) = pending_targets.first() {
                    self.board_cursor = first_target;
                }
                self.focus = TabletopFocus::Board;
            }
            MatchPhase::PlaceCard => {
                self.focus = TabletopFocus::Hand;
                self.snap_hand_cursor_to_available();
                self.snap_board_cursor_to_empty();
                if self.opponent == OpponentKind::Local2P && self.state.turn() != actor {
                    self.pending_curtain = Some(self.state.turn());
                }
            }
            MatchPhase::Finished(outcome) => {
                if !matches!(
                    self.mode,
                    TabletopMode::Puzzle(_) | TabletopMode::Tutorial(_)
                ) {
                    self.presenter.push_match_banner(outcome, anim_speed);
                }
                self.prize_cursor = 0;
                self.prize_button_cursor = 0;
                self.prize_claimed = false;
            }
        }

        self.sync_tutorial_cursors();
    }

    pub fn tick(&mut self, dt: Duration, data: &Data, anim_speed: AnimSpeed, locale: Locale) {
        self.presenter.tick(dt);
        if self.presenter.is_busy() || self.is_finished() {
            return;
        }

        if let Some(job) = &self.ai_job {
            if let Some(outcome) = job.try_poll() {
                if let Some(warn) = outcome.warning {
                    self.battle_log.push(format!("! {warn}"));
                } else {
                    self.battle_log
                        .push(format!("  [{}]", outcome.source_label));
                }
                self.ai_job = None;
                self.apply_action(outcome.action, data, anim_speed, locale);
            }
            return;
        }

        if !self.is_human_turn() && !self.is_tutorial() {
            let view = self.state.bot_view(self.state.turn());
            if !view.legal_moves().is_empty() {
                let job_seed = u64::from(self.seed)
                    .wrapping_mul(31)
                    .wrapping_add(u64::from(self.state.move_index()));
                if self.opponent == OpponentKind::ExternalTmi
                    && let Some(cmd) = &self.engine_p2
                {
                    self.ai_job = Some(AiMoveJob::spawn_external(cmd.clone(), view, job_seed));
                } else {
                    let diff = self
                        .opponent
                        .ai_difficulty()
                        .unwrap_or(tmt_ai::AiDifficulty::Adept);
                    self.ai_job = Some(AiMoveJob::spawn_builtin(view, diff, job_seed));
                }
            }
        }
    }
}

pub fn localized_coaching_feedback(
    data: &Data,
    locale: Locale,
    session: &TutorialSession,
    fb: CoachingFeedback,
) -> String {
    match fb {
        CoachingFeedback::Correct => data.text(locale, "tutorial.feedback.correct").to_string(),
        CoachingFeedback::ExerciseComplete => {
            let key = &session.current_exercise().success_key;
            let txt = data.text(locale, key);
            if txt != key {
                txt.to_string()
            } else {
                data.text(locale, "tutorial.feedback.exercise_complete")
                    .to_string()
            }
        }
        CoachingFeedback::LessonComplete => {
            let key = &session.current_exercise().success_key;
            let txt = data.text(locale, key);
            if txt != key {
                txt.to_string()
            } else {
                data.text(locale, "tutorial.feedback.lesson_complete")
                    .to_string()
            }
        }
        CoachingFeedback::IllegalAction => data
            .text(locale, &session.current_exercise().illegal_action_key)
            .to_string(),
        CoachingFeedback::TryAgain(instr) => {
            if let Some(allowed) = session.current_allowed_action() {
                let txt = data.text(locale, &allowed.feedback_key);
                if txt != allowed.feedback_key {
                    return txt.to_string();
                }
            }
            let key = match instr {
                tmt_core::TutorialInstruction::CaptureWithoutBattle => {
                    "tutorial.instruction.capture_without_battle"
                }
                tmt_core::TutorialInstruction::ReadBattleStats => {
                    "tutorial.instruction.read_battle_stats"
                }
                tmt_core::TutorialInstruction::UseType(tmt_core::CardType::P) => {
                    "tutorial.instruction.use_type_p"
                }
                tmt_core::TutorialInstruction::UseType(tmt_core::CardType::M) => {
                    "tutorial.instruction.use_type_m"
                }
                tmt_core::TutorialInstruction::UseType(tmt_core::CardType::X) => {
                    "tutorial.instruction.use_type_x"
                }
                tmt_core::TutorialInstruction::UseType(tmt_core::CardType::A) => {
                    "tutorial.instruction.use_type_a"
                }
                tmt_core::TutorialInstruction::PlaceForMultipleTargets => {
                    "tutorial.instruction.place_for_multiple_targets"
                }
                tmt_core::TutorialInstruction::SelectComboTarget => {
                    "tutorial.instruction.select_combo_target"
                }
                tmt_core::TutorialInstruction::FlipViaCombo => {
                    "tutorial.instruction.flip_via_combo"
                }
                tmt_core::TutorialInstruction::ObserveBacklash => {
                    "tutorial.instruction.observe_backlash"
                }
                tmt_core::TutorialInstruction::AvoidBacklash => {
                    "tutorial.instruction.avoid_backlash"
                }
            };
            data.text(locale, key).to_string()
        }
        CoachingFeedback::AdvanceExercise => data
            .text(locale, "tutorial.feedback.advance_exercise")
            .to_string(),
        CoachingFeedback::AlreadyComplete => data
            .text(locale, "tutorial.feedback.already_complete")
            .to_string(),
    }
}

pub struct TabletopHitRects {
    pub board_cells: [HitRect; 16],
    pub hand_slots: [HitRect; 5],
    pub footer_buttons: Vec<HitRect>,
    pub prize_options: Vec<HitRect>,
    pub prize_buttons: Vec<HitRect>,
}

#[allow(clippy::too_many_arguments)]
pub fn render_tabletop(
    frame: &mut Frame,
    area: Rect,
    session: &MatchSession,
    data: &Data,
    sprites: &Sprites,
    locale: Locale,
    theme_id: crate::theme::ThemeId,
    theme: &ThemePalette,
    glyphs: &PromptGlyphs,
    graphics_mode: GraphicsMode,
    hide_hand_for_curtain: bool,
) -> TabletopHitRects {
    let layout = TabletopLayout::compute(area);
    let buf = frame.buffer_mut();

    for y in area.y..(area.y + area.height) {
        for x in area.x..(area.x + area.width) {
            buf[(x, y)]
                .set_symbol(" ")
                .set_style(Style::default().bg(theme.bg));
        }
    }

    if layout.tier == LayoutTier::TooSmall {
        draw_centered_text(
            buf,
            area,
            area.y + area.height / 2,
            pick4(
                locale,
                "窗口尺寸过小（需至少 80×24），请放大终端窗口或按 [Esc] 退出",
                "視窗尺寸過小（需至少 80×24），請放大終端視窗或按 [Esc] 退出",
                "Terminal too small (minimum 80×24). Resize window or press [Esc].",
                "画面が小さすぎます（最小 80×24）。拡大するか [Esc] で戻ってください。",
            ),
            Style::default()
                .fg(theme.warn)
                .bg(theme.bg)
                .add_modifier(Modifier::BOLD),
        );
        return TabletopHitRects {
            board_cells: [Rect::default(); 16],
            hand_slots: [Rect::default(); 5],
            footer_buttons: Vec::new(),
            prize_options: Vec::new(),
            prize_buttons: Vec::new(),
        };
    }

    let viewer = session.active_viewer();
    let view = session.state.bot_view(viewer);
    let score = session.state.score();

    let phase_txt = match session.state.phase() {
        MatchPhase::SelectBattleTarget { .. } => pick4(
            locale,
            "[选先攻目标]",
            "[選先攻目標]",
            "[Select Target]",
            "[攻撃対象選択]",
        ),
        MatchPhase::Finished(_) => pick4(locale, "[终局]", "[終局]", "[Finished]", "[終了]"),
        MatchPhase::PlaceCard => match session.state.turn() {
            Owner::Player => pick4(locale, "[■蓝方]", "[■藍方]", "[■Blue]", "[■青]"),
            Owner::Opponent => pick4(locale, "[◆红方]", "[◆紅方]", "[◆Red]", "[◆赤]"),
        },
    };

    let opp_owner = viewer.flip();
    let opp_score = match opp_owner {
        Owner::Player => score[0],
        Owner::Opponent => score[1],
    };

    let opp_label: String = match &session.mode {
        TabletopMode::Puzzle(p) => data.text(locale, &p.puzzle.name_key).to_string(),
        TabletopMode::Tutorial(t) => data
            .text(locale, &t.session.definition().name_key)
            .to_string(),
        TabletopMode::Daily(d) => format!("{} ({})", d.npc_name, d.date),
        TabletopMode::Standard => {
            if let Some(ctx) = &session.career_ctx {
                ctx.npc_name.clone()
            } else if session.opponent == OpponentKind::Local2P {
                match opp_owner {
                    Owner::Player => "Player 1".into(),
                    Owner::Opponent => "Player 2".into(),
                }
            } else {
                session.opponent.label(locale).into()
            }
        }
    };

    // 1. Ultra-crisp 1-Row High-Contrast Royal HUD (reclaims 2 rows for 4×4 board!)
    for x in layout.header.x..(layout.header.x + layout.header.width) {
        buf[(x, layout.header.y)]
            .set_symbol(" ")
            .set_style(Style::default().bg(theme.panel_bg_alt));
    }
    let left_hud = format!(" ◆ {opp_label} ({})", view.opp_hand_count);
    draw_text_clipped(
        buf,
        layout.header,
        layout.header.x,
        layout.header.y,
        &left_hud,
        Style::default()
            .fg(theme.red_accent)
            .bg(theme.panel_bg_alt)
            .add_modifier(Modifier::BOLD),
    );

    let center_hud = match &session.mode {
        TabletopMode::Puzzle(p) => {
            let goal_txt = match p.puzzle.goal {
                PuzzleGoal::WinWithin { moves } => {
                    format!("{}/{}", moves.saturating_sub(p.session.moves_used()), moves)
                }
                PuzzleGoal::WinRate { min_basis_points } => {
                    format!("≥{}%", min_basis_points / 100)
                }
            };
            format!(
                "■ {} {} ∶ {} {} ◆  [{} {goal_txt}]",
                pick4(locale, "蓝", "藍", "B", "青"),
                score[0],
                score[1],
                pick4(locale, "红", "紅", "R", "赤"),
                pick4(locale, "残局", "殘局", "PUZZLE", "パズル"),
            )
        }
        TabletopMode::Tutorial(t) => {
            let (cur, tot) = t.session.exercise_number();
            format!(
                "★ {} {cur}/{tot}  │  ■ {} ∶ {} ◆",
                data.text(locale, "tutorial.lesson"),
                score[0],
                score[1],
            )
        }
        TabletopMode::Daily(d) => format!(
            "★ {} {}  │  ■ {} ∶ {} ◆  [R{}/10]",
            data.text(locale, "daily.title"),
            d.date,
            score[0],
            score[1],
            session.state.move_index(),
        ),
        TabletopMode::Standard => format!(
            "■ {} {}  ∶  {} {} ◆   [R{}/10]",
            pick4(locale, "蓝方", "藍方", "BLUE", "青"),
            score[0],
            score[1],
            pick4(locale, "红方", "紅方", "RED", "赤"),
            session.state.move_index(),
        ),
    };
    draw_centered_text(
        buf,
        layout.header,
        layout.header.y,
        &center_hud,
        Style::default()
            .fg(theme.arrow_gold)
            .bg(theme.panel_bg_alt)
            .add_modifier(Modifier::BOLD),
    );
    let right_hud = format!("{phase_txt} · {} ", theme_id.label(locale));
    let rw = right_hud.width() as u16;
    if rw + 2 < layout.header.width {
        let rx = (layout.header.x + layout.header.width).saturating_sub(rw);
        draw_text_clipped(
            buf,
            layout.header,
            rx,
            layout.header.y,
            &right_hud,
            Style::default().fg(theme.text).bg(theme.panel_bg_alt),
        );
    }

    // Build optional Puzzle/Tutorial guidance banner for left column
    let mut banner_lines: Vec<String> = Vec::new();
    let banner_title: Option<String> = match &session.mode {
        TabletopMode::Puzzle(p) => {
            let goal_desc = match p.puzzle.goal {
                PuzzleGoal::WinWithin { moves } => format!(
                    "▸ {}: {}/{}",
                    pick4(locale, "剩余步数", "剩餘步數", "Moves Left", "残り手数"),
                    moves.saturating_sub(p.session.moves_used()),
                    moves
                ),
                PuzzleGoal::WinRate { min_basis_points } => format!(
                    "▸ {}: ≥{:.0}%",
                    pick4(locale, "目标胜率", "目標勝率", "Target Win%", "目標勝率"),
                    f64::from(min_basis_points) / 100.0
                ),
            };
            banner_lines.push(goal_desc);
            if p.show_hint {
                if let Some(hk) = &p.puzzle.hint_key {
                    let hint = data.text(locale, hk);
                    for l in crate::widgets::wrap_text_width(
                        hint,
                        layout.left_col.width.saturating_sub(3) as usize,
                        4,
                    ) {
                        banner_lines.push(format!("★ {l}"));
                    }
                }
            } else {
                banner_lines.push(
                    pick4(
                        locale,
                        "按 [H] 查看战术提示 · [R] 重开",
                        "按 [H] 查看戰術提示 · [R] 重開",
                        "[H] Toggle Hint · [R] Restart",
                        "[H] ヒント表示 · [R] リセット",
                    )
                    .to_string(),
                );
            }
            Some(pick4(locale, "残局目标", "殘局目標", "Puzzle Goal", "パズル目標").to_string())
        }
        TabletopMode::Tutorial(t) => {
            let prompt = data.text(locale, &t.session.current_exercise().prompt_key);
            for l in crate::widgets::wrap_text_width(
                prompt,
                layout.left_col.width.saturating_sub(3) as usize,
                4,
            ) {
                banner_lines.push(format!("★ {l}"));
            }
            if let Some((_, msg)) = &t.last_feedback {
                for l in crate::widgets::wrap_text_width(
                    msg,
                    layout.left_col.width.saturating_sub(3) as usize,
                    3,
                ) {
                    banner_lines.push(format!("! {l}"));
                }
            }
            let (cur, tot) = t.session.exercise_number();
            Some(format!(
                "{} {cur}/{tot}",
                data.text(locale, "tutorial.step")
            ))
        }
        _ => None,
    };

    let thinking_msg = session.ai_job.as_ref().map(|job| {
        let dots = match (job.elapsed_ms() / 220) % 4 {
            0 => ".",
            1 => "..",
            2 => "...",
            _ => "",
        };
        format!(
            "{}{dots}",
            pick4(
                locale,
                "对手思考中",
                "對手思考中",
                "Opponent thinking",
                "相手が思考中",
            )
        )
    });

    render_left_column(
        buf,
        layout.left_col,
        opp_owner,
        opp_score,
        view.opp_hand_count,
        &opp_label,
        banner_title
            .as_deref()
            .map(|t| (t, banner_lines.as_slice())),
        &session.battle_log,
        thinking_msg.as_deref(),
        sprites,
        graphics_mode,
        locale,
        theme,
    );

    // Tutorial golden guidance highlights (both hand slot and board target!)
    let (guide_slot, guide_pos) = match &session.mode {
        TabletopMode::Tutorial(t) => match t.session.expected_action() {
            Some(MoveAction::PlaceCard { hand_slot, pos }) => {
                (Some(usize::from(hand_slot)), Some(pos))
            }
            Some(MoveAction::SelectBattleTarget { defender_pos }) => (None, Some(defender_pos)),
            None => (None, None),
        },
        _ => (None, None),
    };

    let board_cells = render_board(
        buf,
        &BoardRenderParams {
            view: &view,
            data,
            sprites,
            locale,
            theme,
            graphics_mode,
            cursor_pos: session.board_cursor,
            board_focused: session.focus == TabletopFocus::Board,
            inspect_mode: session.focus == TabletopFocus::InspectBoard,
            presenter: &session.presenter,
            layout,
            guide_pos,
            coach_played_pos: None,
            coach_best_pos: None,
        },
    );

    let hand_h = (layout.right_col.height / 2).clamp(7, 17);
    let hand_rect = Rect::new(
        layout.right_col.x,
        layout.right_col.y,
        layout.right_col.width,
        hand_h,
    );
    let insp_rect = Rect::new(
        layout.right_col.x,
        layout.right_col.y + hand_h,
        layout.right_col.width,
        layout.right_col.height.saturating_sub(hand_h),
    );

    let shown_hand = if hide_hand_for_curtain {
        [None; 5]
    } else {
        view.my_hand
    };
    let hand_slots = render_player_hand(
        buf,
        hand_rect,
        viewer,
        &shown_hand,
        session.hand_cursor,
        session.focus == TabletopFocus::Hand && session.is_human_turn(),
        session.locked_slot,
        guide_slot,
        data,
        locale,
        theme,
    );

    let inspected = if hide_hand_for_curtain {
        None
    } else if session.focus == TabletopFocus::InspectBoard
        || matches!(session.state.phase(), MatchPhase::SelectBattleTarget { .. })
    {
        match view.board[session.board_cursor as usize] {
            VisibleCell::Occupied(placed) => Some(InspectedCard::BoardCard(placed)),
            _ => shown_hand[session.hand_cursor].map(|c| InspectedCard::OwnHand(c, viewer)),
        }
    } else if session.focus == TabletopFocus::Board {
        match view.board[session.board_cursor as usize] {
            VisibleCell::Occupied(placed) => Some(InspectedCard::BoardCard(placed)),
            _ => {
                let slot = session.locked_slot.unwrap_or(session.hand_cursor);
                shown_hand[slot].map(|c| InspectedCard::OwnHand(c, viewer))
            }
        }
    } else {
        shown_hand[session.hand_cursor].map(|c| InspectedCard::OwnHand(c, viewer))
    };

    render_card_inspector(
        buf,
        insp_rect,
        inspected,
        data,
        sprites,
        locale,
        theme,
        graphics_mode,
    );

    // 2. Ultra-compact 1-Row Clickable Action Pill Bar (every pill registered in UiHitMap!)
    let mut footer_buttons = Vec::new();
    {
        let fy = layout.footer.y;
        for x in layout.footer.x..(layout.footer.x + layout.footer.width) {
            buf[(x, fy)]
                .set_symbol(" ")
                .set_style(Style::default().bg(theme.panel_bg_alt));
        }

        let mut pills: Vec<(String, Color)> = vec![
            (
                format!(
                    " {} {} ",
                    glyphs.inspect(),
                    pick4(locale, "检视", "檢視", "Inspect", "確認")
                ),
                theme.accent,
            ),
            (
                format!(
                    " {} {} ",
                    glyphs.render_mode(),
                    pick4(locale, "像素/字符", "像素/字元", "Px/Txt", "表示")
                ),
                theme.blue_accent,
            ),
            (
                format!(
                    " {} {} ",
                    glyphs.theme(),
                    pick4(locale, "主题", "主題", "Theme", "テーマ")
                ),
                theme.border_focus,
            ),
            (
                format!(" [?] {} ", pick4(locale, "帮助", "說明", "Help", "ヘルプ")),
                theme.ok,
            ),
            (
                format!(
                    " {} {} ",
                    glyphs.cancel(),
                    pick4(locale, "暂停", "暫停", "Pause", "ポーズ")
                ),
                theme.border,
            ),
        ];

        if session.is_puzzle() {
            pills.push((
                format!(
                    " [R] {} ",
                    pick4(locale, "重开", "重開", "Restart", "やり直し")
                ),
                theme.warn,
            ));
            pills.push((
                format!(" [H] {} ", pick4(locale, "提示", "提示", "Hint", "ヒント")),
                theme.arrow_gold,
            ));
        } else if session.is_tutorial() {
            pills.push((
                format!(
                    " [R] {} ",
                    pick4(locale, "重开本课", "重開本課", "Restart", "最初から")
                ),
                theme.warn,
            ));
        }

        let mut cx = layout.footer.x + 1;
        let max_x = layout.footer.x + layout.footer.width;
        for (label, col) in pills {
            let pw = label.width() as u16;
            if cx + pw > max_x {
                break;
            }
            let r = Rect::new(cx, fy, pw, 1);
            footer_buttons.push(r);
            let st = Style::default()
                .fg(col)
                .bg(theme.panel_bg)
                .add_modifier(Modifier::BOLD);
            for x in r.x..(r.x + r.width) {
                buf[(x, fy)].set_symbol(" ").set_style(st);
            }
            buf.set_string(r.x, fy, &label, st);
            cx += pw + 1;
        }
    }

    // 3. Mode-specific completion overlays (Puzzle Solved/Failed, Tutorial Exercise/Lesson Complete, or PrizePick)
    let mut prize_options = Vec::new();
    let mut prize_buttons = Vec::new();

    if !session.presenter.is_busy() {
        match &session.mode {
            TabletopMode::Puzzle(p) if p.session.status() != PuzzleStatus::InProgress => {
                let solved = p.session.status() == PuzzleStatus::Solved;
                let modal = centered_rect(area, area.width.min(58), 12);
                let title = if solved {
                    pick4(
                        locale,
                        "★ 残局破解成功！PUZZLE SOLVED ★",
                        "★ 殘局破解成功！PUZZLE SOLVED ★",
                        "★ PUZZLE SOLVED! ★",
                        "★ パズルクリア！ ★",
                    )
                } else {
                    pick4(
                        locale,
                        "残局未达成目标 — PUZZLE FAILED",
                        "殘局未達成目標 — PUZZLE FAILED",
                        "PUZZLE FAILED — TRY AGAIN",
                        "パズル失敗 — 再挑戦",
                    )
                };
                let inner = render_ff9_panel(frame.buffer_mut(), modal, Some(title), true, theme);
                let summary = format!(
                    "{}  │  ■ {} ∶ {} ◆  │  {}: {}",
                    data.text(locale, &p.puzzle.name_key),
                    score[0],
                    score[1],
                    pick4(locale, "已用步数", "已用步數", "Moves", "手数"),
                    p.session.moves_used(),
                );
                draw_centered_text(
                    frame.buffer_mut(),
                    inner,
                    inner.y + 2,
                    &summary,
                    Style::default()
                        .fg(if solved { theme.ok } else { theme.danger })
                        .bg(theme.panel_bg)
                        .add_modifier(Modifier::BOLD),
                );
                let btn_area = Rect::new(
                    inner.x,
                    inner.y + inner.height.saturating_sub(3),
                    inner.width,
                    3,
                );
                let has_next = solved
                    && p.puzzle_idx
                        .is_some_and(|i| i + 1 < data.puzzles.puzzles.len());
                let btns = if has_next {
                    vec![
                        ButtonSpec::new(
                            pick4(
                                locale,
                                "★ 下一关",
                                "★ 下一關",
                                "★ Next Puzzle",
                                "★ 次の問題",
                            ),
                            theme.ok,
                        ),
                        ButtonSpec::new(
                            pick4(locale, "重试本关", "重試本關", "Retry", "再挑戦"),
                            theme.accent,
                        ),
                        ButtonSpec::new(
                            pick4(locale, "返回大厅", "返回大廳", "Back", "戻る"),
                            theme.border,
                        ),
                    ]
                } else {
                    vec![
                        ButtonSpec::new(
                            pick4(locale, "重试本关", "重試本關", "Retry", "再挑戦"),
                            theme.ok,
                        ),
                        ButtonSpec::new(
                            if p.from_workshop {
                                pick4(
                                    locale,
                                    "返回工坊",
                                    "返回工坊",
                                    "Back to Workshop",
                                    "工房へ戻る",
                                )
                            } else {
                                pick4(locale, "返回大厅", "返回大廳", "Back", "戻る")
                            },
                            theme.border,
                        ),
                    ]
                };
                prize_buttons = render_button_bar(
                    frame,
                    btn_area,
                    &btns,
                    p.result_cursor.min(btns.len().saturating_sub(1)),
                    true,
                    ButtonOrientation::Horizontal,
                    1,
                    theme,
                    glyphs,
                );
            }
            TabletopMode::Tutorial(t) if t.session.status() != TutorialStatus::Practicing => {
                let is_lesson_done = t.session.status() == TutorialStatus::LessonComplete;
                let modal = centered_rect(area, area.width.min(62), 12);
                let title = if is_lesson_done {
                    data.text(locale, "tutorial.completed")
                } else {
                    data.text(locale, "tutorial.feedback.exercise_complete")
                };
                let inner = render_ff9_panel(frame.buffer_mut(), modal, Some(title), true, theme);
                let body = t
                    .last_feedback
                    .as_ref()
                    .map(|(_, s)| s.as_str())
                    .unwrap_or(title);
                let wrapped = crate::widgets::wrap_text_width(
                    body,
                    inner.width.saturating_sub(2) as usize,
                    3,
                );
                for (i, line) in wrapped.iter().enumerate() {
                    draw_centered_text(
                        frame.buffer_mut(),
                        inner,
                        inner.y + 1 + i as u16,
                        line,
                        Style::default()
                            .fg(theme.arrow_gold)
                            .bg(theme.panel_bg)
                            .add_modifier(Modifier::BOLD),
                    );
                }
                let btn_area = Rect::new(
                    inner.x,
                    inner.y + inner.height.saturating_sub(3),
                    inner.width,
                    3,
                );
                let btns = if is_lesson_done {
                    vec![
                        ButtonSpec::new(
                            if t.lesson.number() < 5 {
                                data.text(locale, "tutorial.next_lesson")
                            } else {
                                pick4(
                                    locale,
                                    "★ 直通盖亚生涯",
                                    "★ 直通蓋亞生涯",
                                    "★ Start Gaia Career",
                                    "★ ガイア生涯へ",
                                )
                            },
                            theme.ok,
                        ),
                        ButtonSpec::new(
                            pick4(locale, "返回课程", "返回課程", "Lessons", "講座一覧"),
                            theme.border,
                        ),
                    ]
                } else {
                    vec![ButtonSpec::new(
                        data.text(locale, "tutorial.feedback.advance_exercise"),
                        theme.ok,
                    )]
                };
                prize_buttons = render_button_bar(
                    frame,
                    btn_area,
                    &btns,
                    t.result_cursor.min(btns.len().saturating_sub(1)),
                    true,
                    ButtonOrientation::Horizontal,
                    1,
                    theme,
                    glyphs,
                );
            }
            _ => {
                if let MatchPhase::Finished(outcome) = session.state.phase() {
                    let opts = session.prize_options();
                    let res: PrizeRenderResult = render_prize_overlay(
                        frame,
                        area,
                        outcome,
                        score,
                        &opts,
                        session.prize_cursor,
                        session.prize_button_cursor,
                        session.prize_claimed,
                        session.opponent == OpponentKind::Local2P,
                        session.career_ctx.is_some(),
                        data,
                        sprites,
                        locale,
                        theme,
                        glyphs,
                        graphics_mode,
                    );
                    prize_options = res.option_rects;
                    prize_buttons = res.button_rects;
                }
            }
        }
    }

    TabletopHitRects {
        board_cells,
        hand_slots,
        footer_buttons,
        prize_options,
        prize_buttons,
    }
}
