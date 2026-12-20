// SPDX-License-Identifier: GPL-3.0-only
//! Top-level `App` state machine (`app/mod.rs`) routing Title Stage, 3-Category Play Hub,
//! Quick Match Setup, System Settings, 106-Asset Pixel Gallery, Gaia World Tour (14 Regions / 75 NPCs),
//! Dual-Column Deck Select, Treno 3-Round Tournament, 100-Card Multi-Copy Binder & 32-Rank Hall,
//! 100-Card Overflow Discard, and 4×4 Tabletop Matches.

pub mod achievements;
pub mod career;
pub mod daily;
pub mod modals;
pub mod modes;
pub mod mouse;
pub mod puzzles;
pub mod replays;
pub mod tabletop;
pub mod tutorial;
pub mod workshop;

use crate::app::achievements::{AchievementsUi, render_achievements_wall};
use crate::app::career::{
    BinderUi, CareerMatchContext, CareerProfile, DeckSelectUi, PendingDiscard, WorldFocus,
    WorldTourUi, finalize_career_records, settle_career_match,
};
use crate::app::daily::{DailyUi, record_daily_score, render_daily_hub};
use crate::app::modals::{ActiveModal, render_modal};
use crate::app::modes::{
    HubCategory, HubEntry, OpponentKind, QuickPoolTier, QuickSetupState, TitleMenuItem,
    render_play_hub, render_quick_setup, render_settings, render_title_stage,
};
use crate::app::mouse::UiHitMap;
use crate::app::puzzles::{PuzzlesUi, render_puzzles_lobby};
use crate::app::replays::{ReplayViewerState, ReplaysUi, render_replays_screen};
use crate::app::tabletop::{MatchSession, TabletopFocus, TabletopMode, render_tabletop};
use crate::app::tutorial::{TutorialMenuUi, render_tutorial_menu};
use crate::app::workshop::{WorkshopPane, WorkshopUi, render_workshop};
use crate::data::{Data, pick4, region_available};
use crate::input::{ActiveInputDevice, GamepadPromptStyle, InputAction, PromptGlyphs};
use crate::preview_stage::{GalleryState, GalleryTab, render_gallery};
use crate::renderer::sprite_loader::Sprites;
use crate::storage::{ProgressRecord, SettingsRecord, Storage, timestamp};
use crate::widgets::binder::render_binder;
use crate::widgets::button_bar::{hover_index, step_next, step_prev};
use crate::widgets::copy_to_clipboard;
use crate::widgets::world_map::{
    render_deck_select, render_discard_overflow, render_treno_tournament, render_world_tour,
};
use crossterm::event::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use ratatui::{Frame, layout::Position};
use std::time::Duration;
use tmt_ai::AiDifficulty;
use tmt_core::{
    Cell, DailyChallenge, MatchOutcome, MatchPhase, MoveAction, Mulberry32, Owner, PuzzleStatus,
    TutorialLesson, TutorialStatus, WorkshopDraft,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenMode {
    Title,
    PlayHub,
    QuickSetup,
    Settings,
    Gallery,
    WorldTour,
    DeckSelect,
    TrenoTournament,
    Binder,
    DiscardOverflow,
    Puzzles,
    TutorialMenu,
    DailyChallenge,
    Workshop,
    Achievements,
    Replays,
    Tabletop,
}

pub struct App {
    pub data: Data,
    pub sprites: Sprites,
    pub storage: Storage,
    pub settings: SettingsRecord,
    pub career: CareerProfile,
    pub progress: ProgressRecord,
    pub screen: ScreenMode,
    pub prev_screen: ScreenMode,
    pub modal: Option<ActiveModal>,
    pub should_quit: bool,

    pub active_device: ActiveInputDevice,
    pub detected_pad_style: GamepadPromptStyle,
    pub connected_gamepad: Option<String>,
    pub engine_p2: Option<String>,

    pub title_cursor: usize,
    pub hub_category: HubCategory,
    pub hub_cursor: usize,
    pub settings_cursor: usize,
    pub quick_setup: QuickSetupState,
    pub gallery: GalleryState,
    pub world_tour: WorldTourUi,
    pub deck_select: Option<DeckSelectUi>,
    pub binder: BinderUi,
    pub pending_discard: Option<PendingDiscard>,
    pub puzzles_ui: PuzzlesUi,
    pub tutorial_ui: TutorialMenuUi,
    pub daily_ui: DailyUi,
    pub workshop_ui: WorkshopUi,
    pub achievements_ui: AchievementsUi,
    pub replays_ui: ReplaysUi,
    pub session: Option<MatchSession>,
    pub hit_map: UiHitMap,
    pub pulse_clock_ms: u64,
}

impl App {
    pub fn new(
        data: Data,
        sprites: Sprites,
        storage: Storage,
        settings: SettingsRecord,
        engine_p2: Option<String>,
        start_preview: bool,
    ) -> Self {
        let has_external = engine_p2.is_some();
        let screen = if start_preview {
            ScreenMode::Gallery
        } else {
            ScreenMode::Title
        };
        let (loaded_career, _) = storage.load_career::<CareerProfile>();
        let mut career = loaded_career.unwrap_or_else(|| {
            CareerProfile::new_career(&data, (timestamp() & 0xFFFF_FFFF) as u32)
        });
        career.ensure_minimum_hand(&data);
        let (mut progress, _) = storage.load_progress();
        progress.achievements.record_inventory(&career.inventory);
        let init_region = career
            .selected_region_idx
            .min(data.world.regions.len().saturating_sub(1));
        let workshop_ui = WorkshopUi::new(&data, &progress);
        let mut replays_ui = ReplaysUi::default();
        replays_ui.reload(storage.load_all_replays());

        Self {
            data,
            sprites,
            storage,
            settings,
            career,
            progress,
            screen,
            prev_screen: ScreenMode::Title,
            modal: None,
            should_quit: false,
            active_device: ActiveInputDevice::KeyboardMouse,
            detected_pad_style: GamepadPromptStyle::Xbox,
            connected_gamepad: None,
            engine_p2,
            title_cursor: 0,
            hub_category: HubCategory::CareerWorld,
            hub_cursor: 0,
            settings_cursor: 0,
            quick_setup: QuickSetupState::new(has_external),
            gallery: GalleryState::new(start_preview),
            world_tour: WorldTourUi {
                region_idx: init_region,
                ..WorldTourUi::default()
            },
            deck_select: None,
            binder: BinderUi::default(),
            pending_discard: None,
            puzzles_ui: PuzzlesUi::default(),
            tutorial_ui: TutorialMenuUi::default(),
            daily_ui: DailyUi::default(),
            workshop_ui,
            achievements_ui: AchievementsUi::default(),
            replays_ui,
            session: None,
            hit_map: UiHitMap::default(),
            pulse_clock_ms: 0,
        }
    }

    pub fn glyphs(&self) -> PromptGlyphs {
        PromptGlyphs::resolve(
            self.active_device,
            &self.settings.controls,
            self.detected_pad_style,
            self.settings.locale,
        )
    }

    pub fn save_settings(&self) {
        let _ = self.storage.save_settings(&self.settings);
    }

    pub fn save_career(&self) {
        let _ = self.storage.save_career(&self.career);
    }

    pub fn save_progress(&self) {
        let _ = self.storage.save_progress(&self.progress);
    }

    pub fn reload_replays(&mut self) {
        self.replays_ui.reload(self.storage.load_all_replays());
    }

    /// Handle raw `KeyEvent` with text-input modal capture & screen-contextual shortcuts.
    pub fn handle_key_event(&mut self, key: KeyEvent) {
        self.active_device = ActiveInputDevice::KeyboardMouse;

        // Text input capture for ImportWorkshopCode modal
        if let Some(ActiveModal::ImportWorkshopCode { input, error }) = &mut self.modal {
            match key.code {
                KeyCode::Esc => {
                    self.modal = None;
                }
                KeyCode::Backspace => {
                    input.pop();
                    *error = None;
                }
                KeyCode::Enter => {
                    let raw = input.trim().to_string();
                    match WorkshopDraft::import_code(&raw) {
                        Ok(draft) => {
                            self.workshop_ui.draft = draft;
                            self.workshop_ui.invalidate_verification();
                            self.workshop_ui.status_msg = None;
                            self.modal = None;
                        }
                        Err(e) => {
                            *error = Some(e.to_string());
                        }
                    }
                }
                KeyCode::Char(ch) if ch.is_ascii() && !ch.is_control() => {
                    input.push(ch);
                    *error = None;
                }
                _ => {}
            }
            return;
        }

        // Contextual screen keys when no modal is open
        if self.modal.is_none() {
            match (self.screen, key.code) {
                (ScreenMode::Title, KeyCode::Char('l') | KeyCode::Char('L')) => {
                    self.handle_action(InputAction::NextLocale);
                    return;
                }
                (ScreenMode::WorldTour, KeyCode::Char('c') | KeyCode::Char('C')) => {
                    self.prev_screen = ScreenMode::WorldTour;
                    self.screen = ScreenMode::TrenoTournament;
                    return;
                }
                (ScreenMode::WorldTour, KeyCode::Char('b') | KeyCode::Char('B')) => {
                    self.prev_screen = ScreenMode::WorldTour;
                    self.binder.show_collector_hall = false;
                    self.screen = ScreenMode::Binder;
                    return;
                }
                (ScreenMode::DeckSelect, KeyCode::Char('a') | KeyCode::Char('A')) => {
                    self.handle_action(InputAction::AutoFill);
                    return;
                }
                (ScreenMode::DeckSelect, KeyCode::Char('f') | KeyCode::Char('F')) => {
                    if let Some(deck) = &mut self.deck_select {
                        deck.type_filter = deck.type_filter.next();
                        deck.cursor = 0;
                    }
                    return;
                }
                (ScreenMode::Binder, KeyCode::Char('q') | KeyCode::Char('Q')) => {
                    self.handle_action(InputAction::PagePrev);
                    return;
                }
                (ScreenMode::Binder, KeyCode::Char('e') | KeyCode::Char('E')) => {
                    self.handle_action(InputAction::PageNext);
                    return;
                }
                (ScreenMode::Puzzles, KeyCode::Char('h') | KeyCode::Char('H')) => {
                    self.puzzles_ui.show_hint_preview = !self.puzzles_ui.show_hint_preview;
                    return;
                }
                (ScreenMode::TutorialMenu, KeyCode::Char('c') | KeyCode::Char('C')) => {
                    self.prev_screen = ScreenMode::TutorialMenu;
                    self.screen = ScreenMode::WorldTour;
                    return;
                }
                (ScreenMode::DailyChallenge, KeyCode::Char('h') | KeyCode::Char('H')) => {
                    self.daily_ui.jump_today();
                    return;
                }
                (ScreenMode::Workshop, KeyCode::Tab) => {
                    self.workshop_ui.pane = self.workshop_ui.pane.next();
                    return;
                }
                (ScreenMode::Workshop, KeyCode::BackTab) => {
                    self.workshop_ui.pane = self.workshop_ui.pane.prev();
                    return;
                }
                (ScreenMode::Workshop, KeyCode::Char('b') | KeyCode::Char('B')) => {
                    self.workshop_ui.toggle_block_at_cursor();
                    return;
                }
                (
                    ScreenMode::Workshop,
                    KeyCode::Char('x') | KeyCode::Char('X') | KeyCode::Backspace | KeyCode::Delete,
                ) => {
                    self.workshop_ui.return_card_at_cursor();
                    return;
                }
                (ScreenMode::Workshop, KeyCode::Char('v') | KeyCode::Char('V')) => {
                    self.workshop_ui.start_verify();
                    return;
                }
                (ScreenMode::Workshop, KeyCode::Char('e') | KeyCode::Char('E')) => {
                    self.export_workshop_code();
                    return;
                }
                (ScreenMode::Workshop, KeyCode::Char('i') | KeyCode::Char('I')) => {
                    self.modal = Some(ActiveModal::ImportWorkshopCode {
                        input: String::new(),
                        error: None,
                    });
                    return;
                }
                (ScreenMode::Workshop, KeyCode::Char('s') | KeyCode::Char('S')) => {
                    self.save_workshop_draft();
                    return;
                }
                (ScreenMode::Workshop, KeyCode::Char(ch @ '1'..='8')) => {
                    self.workshop_ui
                        .toggle_arrow_bit((ch as u8 - b'1') as usize);
                    return;
                }
                (ScreenMode::Replays, KeyCode::Char('a') | KeyCode::Char('A')) => {
                    if let Some(viewer) = &mut self.replays_ui.viewer {
                        viewer.start_coach(&self.data);
                    } else {
                        self.open_selected_replay(true);
                    }
                    return;
                }
                (ScreenMode::Replays, KeyCode::Char('d') | KeyCode::Char('D'))
                    if self.replays_ui.viewer.is_none() =>
                {
                    self.delete_selected_replay();
                    return;
                }
                (ScreenMode::Replays, KeyCode::Home) => {
                    if let Some(viewer) = &mut self.replays_ui.viewer {
                        viewer.seek_first();
                        return;
                    }
                }
                (ScreenMode::Replays, KeyCode::End) => {
                    if let Some(viewer) = &mut self.replays_ui.viewer {
                        viewer.seek_last();
                        return;
                    }
                }
                (ScreenMode::Tabletop, KeyCode::Char('h') | KeyCode::Char('H')) => {
                    if let Some(session) = &mut self.session
                        && let TabletopMode::Puzzle(p) = &mut session.mode
                    {
                        p.show_hint = !p.show_hint;
                        return;
                    }
                }
                (ScreenMode::Tabletop, KeyCode::Char('r') | KeyCode::Char('R'))
                    if self
                        .session
                        .as_ref()
                        .is_some_and(|s| s.is_puzzle() || s.is_tutorial()) =>
                {
                    self.restart_active_puzzle_or_tutorial();
                    return;
                }
                _ => {}
            }
        }

        if let Some(action) = self.settings.controls.map_key_event(key) {
            self.handle_action(action);
        }
    }

    pub fn tick(&mut self, dt: Duration) {
        self.pulse_clock_ms = self.pulse_clock_ms.wrapping_add(dt.as_millis() as u64);

        if self.screen == ScreenMode::Workshop {
            self.workshop_ui.poll_verify();
        }
        if self.screen == ScreenMode::Replays
            && let Some(viewer) = &mut self.replays_ui.viewer
        {
            viewer.poll_coach();
        }

        let mut need_save_progress = false;
        let mut need_settle = false;
        if let Some(session) = &mut self.session
            && self.screen == ScreenMode::Tabletop
            && self.modal.is_none()
        {
            if let Some(next_owner) = session.pending_curtain.take() {
                self.modal = Some(ActiveModal::Local2PCurtain { next_owner });
                return;
            }
            session.tick(
                dt,
                &self.data,
                self.settings.anim_speed,
                self.settings.locale,
            );
            if let Some(next_owner) = session.pending_curtain.take() {
                self.modal = Some(ActiveModal::Local2PCurtain { next_owner });
                return;
            }

            // Drain real-time combat events into AchievementProgress
            if !session.pending_achievement_events.is_empty() {
                let events = std::mem::take(&mut session.pending_achievement_events);
                let unlocked = self
                    .progress
                    .achievements
                    .record_events(&session.state, &events);
                if !unlocked.is_empty() {
                    need_save_progress = true;
                }
            }

            if !session.presenter.is_busy() {
                need_settle = true;
            }
        }
        if need_save_progress {
            self.save_progress();
        }
        if need_settle {
            self.settle_finished_session_side_effects();
        }
    }

    fn settle_finished_session_side_effects(&mut self) {
        let mut need_save_progress = false;
        let mut need_reload_replays = false;
        let mut auto_settle_career = false;

        if let Some(session) = &mut self.session {
            // 1. Puzzle solved persistence
            if let TabletopMode::Puzzle(p) = &mut session.mode
                && p.session.status() == PuzzleStatus::Solved
                && !p.recorded
            {
                p.recorded = true;
                if !p.from_workshop {
                    self.progress.solved_puzzles.insert(p.puzzle.id.clone());
                    need_save_progress = true;
                }
            }

            // 2. Tutorial lesson completion persistence
            if let TabletopMode::Tutorial(t) = &mut session.mode
                && t.session.status() == TutorialStatus::LessonComplete
                && !t.recorded
            {
                t.recorded = true;
                if self.progress.tutorial_progress.complete(&t.session) {
                    need_save_progress = true;
                }
            }

            // 3. Daily Challenge completion persistence + replay archive + achievements
            if let TabletopMode::Daily(d) = &mut session.mode
                && !d.settled
                && let Some(score) = d.session.score()
            {
                d.settled = true;
                record_daily_score(&mut self.progress, d.date, &score);
                need_save_progress = true;
            }

            // 4. Auto-archive ReplayRecord for Quick / Career / Tournament / Daily / Local 2P
            if matches!(session.state.phase(), MatchPhase::Finished(_)) && !session.replay_saved {
                session.replay_saved = true;
                if let Some(record) = session.snapshot_replay()
                    && self.storage.save_replay(&record).is_ok()
                {
                    need_reload_replays = true;
                }
            }

            // 5. Record match-end achievements (FirstWin / FirstPerfect / PhantomMasters / TrenoChampion)
            if matches!(session.state.phase(), MatchPhase::Finished(_))
                && !session.match_achievements_recorded
                && !session.is_tutorial()
                && !session.is_puzzle()
            {
                session.match_achievements_recorded = true;
                let opp_id = session.career_ctx.as_ref().map(|c| c.npc_id.as_str()).or(
                    match &session.mode {
                        TabletopMode::Daily(d) => Some(d.challenge.opponent_id.as_str()),
                        _ => None,
                    },
                );
                if self
                    .progress
                    .achievements
                    .record_match(&session.state, opp_id, &self.data.world)
                    .is_ok()
                {
                    need_save_progress = true;
                }
            }

            // 6. Auto-settle Career matches that don't need player prize pick
            if !session.career_settled && session.career_ctx.is_some() {
                let needs_player_pick = matches!(
                    session.state.phase(),
                    MatchPhase::Finished(MatchOutcome::PrizePick {
                        winner: Owner::Player,
                        ..
                    })
                );
                if matches!(session.state.phase(), MatchPhase::Finished(_)) && !needs_player_pick {
                    auto_settle_career = true;
                }
            }
        }

        if auto_settle_career {
            self.settle_active_career_match(None);
        }
        if need_save_progress {
            self.save_progress();
        }
        if need_reload_replays {
            self.reload_replays();
        }
    }

    pub fn handle_action(&mut self, action: InputAction) {
        match action {
            InputAction::NextTheme => {
                self.settings.theme = self.settings.theme.next();
                self.save_settings();
                return;
            }
            InputAction::NextLocale => {
                self.settings.locale = self.settings.locale.next();
                self.save_settings();
                return;
            }
            InputAction::ToggleRenderMode => {
                self.settings.graphics_mode = self.settings.graphics_mode.toggle();
                self.save_settings();
                return;
            }
            InputAction::HotReloadAssets => {
                let locale = self.settings.locale;
                match self.sprites.reload() {
                    Ok(count) => {
                        self.modal = Some(ActiveModal::Notice {
                            title: pick4(
                                locale,
                                "精灵热重载完成",
                                "精靈熱重載完成",
                                "Sprites Reloaded",
                                "スプライト再読込",
                            )
                            .into(),
                            message: format!("Loaded {count} .px v3 sprites."),
                        });
                    }
                    Err(err) => {
                        self.modal = Some(ActiveModal::Notice {
                            title: "Reload Error".into(),
                            message: err.to_string(),
                        });
                    }
                }
                return;
            }
            InputAction::Help if self.modal.is_none() => {
                self.modal = Some(ActiveModal::Help);
                return;
            }
            _ => {}
        }

        if self.modal.is_some() {
            self.handle_modal_action(action);
            return;
        }

        if action == InputAction::Quit {
            if self.screen == ScreenMode::Tabletop {
                self.modal = Some(ActiveModal::ConfirmExitMatch { cursor: 0 });
            } else if self.screen == ScreenMode::Gallery && self.gallery.standalone {
                self.should_quit = true;
            } else {
                self.modal = Some(ActiveModal::ConfirmQuitApp { cursor: 0 });
            }
            return;
        }

        match self.screen {
            ScreenMode::Title => self.handle_title_action(action),
            ScreenMode::PlayHub => self.handle_hub_action(action),
            ScreenMode::QuickSetup => self.handle_setup_action(action),
            ScreenMode::Settings => self.handle_settings_action(action),
            ScreenMode::Gallery => self.handle_gallery_action(action),
            ScreenMode::WorldTour => self.handle_world_tour_action(action),
            ScreenMode::DeckSelect => self.handle_deck_select_action(action),
            ScreenMode::TrenoTournament => self.handle_treno_action(action),
            ScreenMode::Binder => self.handle_binder_action(action),
            ScreenMode::DiscardOverflow => self.handle_discard_action(action),
            ScreenMode::Puzzles => self.handle_puzzles_action(action),
            ScreenMode::TutorialMenu => self.handle_tutorial_menu_action(action),
            ScreenMode::DailyChallenge => self.handle_daily_action(action),
            ScreenMode::Workshop => self.handle_workshop_action(action),
            ScreenMode::Achievements => self.handle_achievements_action(action),
            ScreenMode::Replays => self.handle_replays_action(action),
            ScreenMode::Tabletop => self.handle_tabletop_action(action),
        }
    }

    fn handle_modal_action(&mut self, action: InputAction) {
        let Some(modal) = self.modal.clone() else {
            return;
        };
        match modal {
            ActiveModal::PauseMenu { cursor } => match action {
                InputAction::MoveUp => {
                    self.modal = Some(ActiveModal::PauseMenu {
                        cursor: step_prev(cursor, 3),
                    });
                }
                InputAction::MoveDown => {
                    self.modal = Some(ActiveModal::PauseMenu {
                        cursor: step_next(cursor, 3),
                    });
                }
                InputAction::Cancel => self.modal = None,
                InputAction::Confirm => match cursor {
                    0 => self.modal = None,
                    1 => self.modal = Some(ActiveModal::Help),
                    _ => self.modal = Some(ActiveModal::ConfirmExitMatch { cursor: 0 }),
                },
                _ => {}
            },
            ActiveModal::Help | ActiveModal::Notice { .. } => {
                if matches!(action, InputAction::Confirm | InputAction::Cancel) {
                    self.modal = None;
                }
            }
            ActiveModal::Local2PCurtain { .. } => {
                if action == InputAction::Confirm {
                    self.modal = None;
                } else if action == InputAction::Cancel {
                    self.modal = Some(ActiveModal::PauseMenu { cursor: 0 });
                }
            }
            ActiveModal::ConfirmExitMatch { cursor } => match action {
                InputAction::MoveLeft | InputAction::MoveRight => {
                    self.modal = Some(ActiveModal::ConfirmExitMatch { cursor: 1 - cursor });
                }
                InputAction::Cancel => self.modal = None,
                InputAction::Confirm => {
                    self.modal = None;
                    if cursor == 1 {
                        let back = self.tabletop_return_screen();
                        self.session = None;
                        self.screen = back;
                    }
                }
                _ => {}
            },
            ActiveModal::ConfirmQuitApp { cursor } => match action {
                InputAction::MoveLeft | InputAction::MoveRight => {
                    self.modal = Some(ActiveModal::ConfirmQuitApp { cursor: 1 - cursor });
                }
                InputAction::Cancel => self.modal = None,
                InputAction::Confirm => {
                    self.modal = None;
                    if cursor == 1 {
                        self.should_quit = true;
                    }
                }
                _ => {}
            },
            ActiveModal::ConfirmResetSave { cursor } => match action {
                InputAction::MoveLeft | InputAction::MoveRight => {
                    self.modal = Some(ActiveModal::ConfirmResetSave { cursor: 1 - cursor });
                }
                InputAction::Cancel => self.modal = None,
                InputAction::Confirm => {
                    self.modal = None;
                    if cursor == 1 {
                        let _ = self.storage.reset_all();
                        self.settings = SettingsRecord::default();
                        self.career = CareerProfile::new_career(
                            &self.data,
                            (timestamp() & 0xFFFF_FFFF) as u32,
                        );
                        self.progress = ProgressRecord::default();
                        self.replays_ui.items.clear();
                        self.replays_ui.viewer = None;
                        self.save_settings();
                        self.save_career();
                        self.save_progress();
                    }
                }
                _ => {}
            },
            ActiveModal::ConfirmResetCareer { cursor } => match action {
                InputAction::MoveLeft | InputAction::MoveRight => {
                    self.modal = Some(ActiveModal::ConfirmResetCareer { cursor: 1 - cursor });
                }
                InputAction::Cancel => self.modal = None,
                InputAction::Confirm => {
                    self.modal = None;
                    if cursor == 1 {
                        let _ = self.storage.reset_career();
                        self.career = CareerProfile::new_career(
                            &self.data,
                            (timestamp() & 0xFFFF_FFFF) as u32,
                        );
                        self.world_tour = WorldTourUi::default();
                        self.save_career();
                        self.screen = ScreenMode::WorldTour;
                    }
                }
                _ => {}
            },
            ActiveModal::ImportWorkshopCode { input, .. } => match action {
                InputAction::Cancel => self.modal = None,
                InputAction::Confirm => match WorkshopDraft::import_code(input.trim()) {
                    Ok(draft) => {
                        self.workshop_ui.draft = draft;
                        self.workshop_ui.invalidate_verification();
                        self.workshop_ui.status_msg = None;
                        self.modal = None;
                    }
                    Err(e) => {
                        self.modal = Some(ActiveModal::ImportWorkshopCode {
                            input,
                            error: Some(e.to_string()),
                        });
                    }
                },
                _ => {}
            },
        }
    }

    fn handle_title_action(&mut self, action: InputAction) {
        let count = TitleMenuItem::ALL.len();
        match action {
            InputAction::MoveUp => self.title_cursor = step_prev(self.title_cursor, count),
            InputAction::MoveDown => self.title_cursor = step_next(self.title_cursor, count),
            InputAction::Confirm => self.activate_title_item(self.title_cursor),
            InputAction::Cancel => {
                self.modal = Some(ActiveModal::ConfirmQuitApp { cursor: 0 });
            }
            _ => {}
        }
    }

    pub fn activate_title_item(&mut self, idx: usize) {
        let Some(&item) = TitleMenuItem::ALL.get(idx) else {
            return;
        };
        match item {
            TitleMenuItem::Career => {
                self.prev_screen = ScreenMode::Title;
                self.screen = ScreenMode::WorldTour;
            }
            TitleMenuItem::Tutorial => {
                self.prev_screen = ScreenMode::Title;
                self.screen = ScreenMode::TutorialMenu;
            }
            TitleMenuItem::Puzzles => {
                self.prev_screen = ScreenMode::Title;
                self.screen = ScreenMode::Puzzles;
            }
            TitleMenuItem::PlayHub => {
                self.screen = ScreenMode::PlayHub;
                self.hub_cursor = 0;
            }
            TitleMenuItem::QuickMatch => {
                self.prev_screen = ScreenMode::Title;
                self.quick_setup = QuickSetupState::new(self.engine_p2.is_some());
                self.screen = ScreenMode::QuickSetup;
            }
            TitleMenuItem::Local2P => {
                self.prev_screen = ScreenMode::Title;
                self.quick_setup = QuickSetupState::new(self.engine_p2.is_some());
                self.quick_setup.opponent = OpponentKind::Local2P;
                self.screen = ScreenMode::QuickSetup;
            }
            TitleMenuItem::Binder => {
                self.prev_screen = ScreenMode::Title;
                self.binder.show_collector_hall = false;
                self.screen = ScreenMode::Binder;
            }
            TitleMenuItem::Gallery => {
                self.prev_screen = ScreenMode::Title;
                self.gallery.standalone = false;
                self.screen = ScreenMode::Gallery;
            }
            TitleMenuItem::Settings => {
                self.prev_screen = ScreenMode::Title;
                self.screen = ScreenMode::Settings;
            }
            TitleMenuItem::Quit => {
                self.modal = Some(ActiveModal::ConfirmQuitApp { cursor: 0 });
            }
        }
    }

    pub fn handle_hub_action(&mut self, action: InputAction) {
        let entries = HubEntry::entries_for(self.hub_category);
        match action {
            InputAction::PrevTab | InputAction::MoveLeft => {
                self.hub_category = self.hub_category.prev();
                self.hub_cursor = 0;
            }
            InputAction::NextTab | InputAction::MoveRight => {
                self.hub_category = self.hub_category.next();
                self.hub_cursor = 0;
            }
            InputAction::MoveUp => self.hub_cursor = step_prev(self.hub_cursor, entries.len()),
            InputAction::MoveDown => self.hub_cursor = step_next(self.hub_cursor, entries.len()),
            InputAction::Confirm => self.activate_hub_entry(self.hub_cursor),
            InputAction::Cancel => self.screen = ScreenMode::Title,
            _ => {}
        }
    }

    pub fn activate_hub_entry(&mut self, idx: usize) {
        let entries = HubEntry::entries_for(self.hub_category);
        let Some(&entry) = entries.get(idx) else {
            return;
        };
        match entry {
            HubEntry::GaiaWorldTour => {
                self.prev_screen = ScreenMode::PlayHub;
                self.screen = ScreenMode::WorldTour;
            }
            HubEntry::TrenoTournament => {
                self.prev_screen = ScreenMode::PlayHub;
                self.screen = ScreenMode::TrenoTournament;
            }
            HubEntry::CardBinder => {
                self.prev_screen = ScreenMode::PlayHub;
                self.binder.show_collector_hall = false;
                self.screen = ScreenMode::Binder;
            }
            HubEntry::ResetCareer => {
                self.modal = Some(ActiveModal::ConfirmResetCareer { cursor: 0 });
            }
            HubEntry::QuickMatch => {
                self.prev_screen = ScreenMode::PlayHub;
                self.quick_setup = QuickSetupState::new(self.engine_p2.is_some());
                self.screen = ScreenMode::QuickSetup;
            }
            HubEntry::Local2P => {
                self.prev_screen = ScreenMode::PlayHub;
                self.quick_setup = QuickSetupState::new(self.engine_p2.is_some());
                self.quick_setup.opponent = OpponentKind::Local2P;
                self.screen = ScreenMode::QuickSetup;
            }
            HubEntry::Puzzles => {
                self.prev_screen = ScreenMode::PlayHub;
                self.screen = ScreenMode::Puzzles;
            }
            HubEntry::DailyChallenge => {
                self.prev_screen = ScreenMode::PlayHub;
                self.screen = ScreenMode::DailyChallenge;
            }
            HubEntry::Workshop => {
                self.prev_screen = ScreenMode::PlayHub;
                self.screen = ScreenMode::Workshop;
            }
            HubEntry::Tutorial => {
                self.prev_screen = ScreenMode::PlayHub;
                self.screen = ScreenMode::TutorialMenu;
            }
            HubEntry::ReplaysCoach => {
                self.prev_screen = ScreenMode::PlayHub;
                self.reload_replays();
                self.replays_ui.viewer = None;
                self.screen = ScreenMode::Replays;
            }
            HubEntry::Achievements => {
                self.prev_screen = ScreenMode::PlayHub;
                self.progress
                    .achievements
                    .record_inventory(&self.career.inventory);
                self.screen = ScreenMode::Achievements;
            }
            HubEntry::Gallery => {
                self.prev_screen = ScreenMode::PlayHub;
                self.gallery.standalone = false;
                self.screen = ScreenMode::Gallery;
            }
            HubEntry::Settings => {
                self.prev_screen = ScreenMode::PlayHub;
                self.screen = ScreenMode::Settings;
            }
        }
    }

    /// Quick Setup: `←/→` adjusts options; `Enter` or `F5` starts the match IMMEDIATELY from any row!
    pub fn handle_setup_action(&mut self, action: InputAction) {
        let has_ext = self.engine_p2.is_some();
        match action {
            InputAction::MoveUp => self.quick_setup.cursor = step_prev(self.quick_setup.cursor, 3),
            InputAction::MoveDown => {
                self.quick_setup.cursor = step_next(self.quick_setup.cursor, 3);
            }
            InputAction::MoveLeft => match self.quick_setup.cursor {
                0 => self.quick_setup.opponent = self.quick_setup.opponent.prev(has_ext),
                1 => self.quick_setup.pool_tier = self.quick_setup.pool_tier.prev(),
                2 => {
                    self.quick_setup.seed_override = match self.quick_setup.seed_override {
                        None => Some(2000),
                        Some(s) if s <= 1 => None,
                        Some(s) => Some(s - 1),
                    };
                }
                _ => {}
            },
            InputAction::MoveRight => match self.quick_setup.cursor {
                0 => self.quick_setup.opponent = self.quick_setup.opponent.next(has_ext),
                1 => self.quick_setup.pool_tier = self.quick_setup.pool_tier.next(),
                2 => {
                    self.quick_setup.seed_override = match self.quick_setup.seed_override {
                        None => Some(2000),
                        Some(s) => Some(s.wrapping_add(1)),
                    };
                }
                _ => {}
            },
            InputAction::Confirm | InputAction::QuickStart => {
                self.start_quick_match(
                    self.quick_setup.opponent,
                    self.quick_setup.pool_tier,
                    self.quick_setup.seed_override,
                );
            }
            InputAction::Cancel => self.screen = self.prev_screen,
            _ => {}
        }
    }

    pub fn start_quick_match(
        &mut self,
        opponent: OpponentKind,
        pool: QuickPoolTier,
        seed_opt: Option<u32>,
    ) {
        let seed = seed_opt.unwrap_or_else(|| (timestamp() & 0xFFFF_FFFF) as u32);
        let session = MatchSession::start(
            &self.data,
            opponent,
            pool,
            seed,
            self.engine_p2.clone(),
            self.settings.anim_speed,
            self.settings.locale,
        );
        self.session = Some(session);
        self.screen = ScreenMode::Tabletop;
    }

    fn handle_settings_action(&mut self, action: InputAction) {
        match action {
            InputAction::MoveUp => self.settings_cursor = step_prev(self.settings_cursor, 7),
            InputAction::MoveDown => self.settings_cursor = step_next(self.settings_cursor, 7),
            InputAction::MoveLeft => {
                self.adjust_setting(self.settings_cursor, false);
                self.save_settings();
            }
            InputAction::MoveRight => {
                self.adjust_setting(self.settings_cursor, true);
                self.save_settings();
            }
            InputAction::Confirm => {
                if self.settings_cursor == 6 {
                    self.modal = Some(ActiveModal::ConfirmResetSave { cursor: 0 });
                } else {
                    self.adjust_setting(self.settings_cursor, true);
                    self.save_settings();
                }
            }
            InputAction::Cancel => {
                self.save_settings();
                self.screen = self.prev_screen;
            }
            _ => {}
        }
    }

    fn adjust_setting(&mut self, row: usize, forward: bool) {
        match row {
            0 => {
                self.settings.locale = if forward {
                    self.settings.locale.next()
                } else {
                    self.settings.locale.prev()
                };
            }
            1 => {
                self.settings.theme = if forward {
                    self.settings.theme.next()
                } else {
                    self.settings.theme.prev()
                };
            }
            2 => self.settings.graphics_mode = self.settings.graphics_mode.toggle(),
            3 => {
                self.settings.anim_speed = if forward {
                    self.settings.anim_speed.next()
                } else {
                    self.settings.anim_speed.prev()
                };
            }
            4 => {
                self.settings.controls.prompt_style = if forward {
                    self.settings.controls.prompt_style.next()
                } else {
                    self.settings.controls.prompt_style.prev()
                };
            }
            5 => {
                self.settings.controls.swap_confirm_cancel =
                    !self.settings.controls.swap_confirm_cancel;
            }
            _ => {}
        }
    }

    fn handle_gallery_action(&mut self, action: InputAction) {
        match action {
            InputAction::MoveUp => self.gallery.move_up(),
            InputAction::MoveDown => self.gallery.move_down(),
            InputAction::PrevTab | InputAction::MoveLeft => {
                self.gallery.tab = self.gallery.tab.prev()
            }
            InputAction::NextTab | InputAction::MoveRight => {
                self.gallery.tab = self.gallery.tab.next()
            }
            InputAction::Confirm => self.gallery.cycle_backdrop(),
            InputAction::InspectBoard => self.gallery.cycle_arrows(),
            InputAction::Cancel => {
                if self.gallery.standalone {
                    self.should_quit = true;
                } else {
                    self.screen = self.prev_screen;
                }
            }
            _ => {}
        }
    }

    // -----------------------------------------------------------------------
    // Gaia World Tour, Deck Select, Treno Tournament, Binder, Overflow Discard
    // -----------------------------------------------------------------------

    fn handle_world_tour_action(&mut self, action: InputAction) {
        match action {
            InputAction::ToggleFilter => {
                self.world_tour.filter = self.world_tour.filter.next();
                self.world_tour.npc_idx = 0;
            }
            InputAction::QuickStart => {
                if self.career.can_advance_chapter(&self.data)
                    && let Some(id) = self.career.advance_next_chapter(&self.data)
                {
                    self.save_career();
                    let locale = self.settings.locale;
                    let key = format!("world.progress.{id}");
                    let chap_name = self.data.text(locale, &key).to_string();
                    self.modal = Some(ActiveModal::Notice {
                        title: pick4(
                            locale,
                            "★ 旅途章节已推进！",
                            "★ 旅途章節已推進！",
                            "★ New Chapter Unlocked!",
                            "★ 新チャプター解放！",
                        )
                        .into(),
                        message: chap_name,
                    });
                }
            }
            InputAction::PrevTab => {
                let len = self.world_tour.current_region(&self.data).locations.len();
                self.world_tour.location_idx = step_prev(self.world_tour.location_idx, len);
                self.world_tour.npc_idx = 0;
                self.world_tour.focus = WorldFocus::Npcs;
            }
            InputAction::NextTab => {
                let len = self.world_tour.current_region(&self.data).locations.len();
                self.world_tour.location_idx = step_next(self.world_tour.location_idx, len);
                self.world_tour.npc_idx = 0;
                self.world_tour.focus = WorldFocus::Npcs;
            }
            InputAction::MoveLeft => {
                self.world_tour.focus = match self.world_tour.focus {
                    WorldFocus::Npcs => WorldFocus::Locations,
                    WorldFocus::Locations => WorldFocus::Regions,
                    WorldFocus::Regions => WorldFocus::Regions,
                };
            }
            InputAction::MoveRight => {
                self.world_tour.focus = match self.world_tour.focus {
                    WorldFocus::Regions => WorldFocus::Locations,
                    WorldFocus::Locations => WorldFocus::Npcs,
                    WorldFocus::Npcs => WorldFocus::Npcs,
                };
            }
            InputAction::MoveUp => match self.world_tour.focus {
                WorldFocus::Regions => {
                    self.world_tour.region_idx =
                        step_prev(self.world_tour.region_idx, self.data.world.regions.len());
                    self.world_tour.location_idx = 0;
                    self.world_tour.npc_idx = 0;
                    self.career.selected_region_idx = self.world_tour.region_idx;
                }
                WorldFocus::Locations => {
                    let len = self.world_tour.current_region(&self.data).locations.len();
                    self.world_tour.location_idx = step_prev(self.world_tour.location_idx, len);
                    self.world_tour.npc_idx = 0;
                }
                WorldFocus::Npcs => {
                    let len = self
                        .world_tour
                        .filtered_npcs(&self.data, &self.career)
                        .len();
                    self.world_tour.npc_idx = step_prev(self.world_tour.npc_idx, len);
                }
            },
            InputAction::MoveDown => match self.world_tour.focus {
                WorldFocus::Regions => {
                    self.world_tour.region_idx =
                        step_next(self.world_tour.region_idx, self.data.world.regions.len());
                    self.world_tour.location_idx = 0;
                    self.world_tour.npc_idx = 0;
                    self.career.selected_region_idx = self.world_tour.region_idx;
                }
                WorldFocus::Locations => {
                    let len = self.world_tour.current_region(&self.data).locations.len();
                    self.world_tour.location_idx = step_next(self.world_tour.location_idx, len);
                    self.world_tour.npc_idx = 0;
                }
                WorldFocus::Npcs => {
                    let len = self
                        .world_tour
                        .filtered_npcs(&self.data, &self.career)
                        .len();
                    self.world_tour.npc_idx = step_next(self.world_tour.npc_idx, len);
                }
            },
            InputAction::Confirm => match self.world_tour.focus {
                WorldFocus::Regions => {
                    self.world_tour.focus = WorldFocus::Locations;
                    self.world_tour.location_idx = 0;
                }
                WorldFocus::Locations => {
                    self.world_tour.focus = WorldFocus::Npcs;
                    self.world_tour.npc_idx = 0;
                }
                WorldFocus::Npcs => self.challenge_selected_world_npc(),
            },
            InputAction::Cancel => match self.world_tour.focus {
                WorldFocus::Npcs => self.world_tour.focus = WorldFocus::Locations,
                WorldFocus::Locations => self.world_tour.focus = WorldFocus::Regions,
                WorldFocus::Regions => {
                    self.save_career();
                    self.screen = self.prev_screen;
                }
            },
            _ => {}
        }
    }

    fn challenge_selected_world_npc(&mut self) {
        let region = self.world_tour.current_region(&self.data);
        let locale = self.settings.locale;
        if !region_available(region, &self.career.progress_flags) {
            self.modal = Some(ActiveModal::Notice {
                title: self.data.text(locale, &region.name_key).to_string(),
                message: pick4(
                    locale,
                    "该地区尚未解锁！请在已解锁地区赢下对局后点击 [推进章节] 启程。",
                    "該地區尚未解鎖！請在已解鎖地區贏下對局後點擊 [推進章節] 啟程。",
                    "Region locked! Win a match and press [Next Chapter] to travel here.",
                    "この地域は未解放です！勝利して[章を進める]で解放してください。",
                )
                .to_string(),
            });
            return;
        }
        let npcs = self.world_tour.filtered_npcs(&self.data, &self.career);
        let Some(&npc) = npcs.get(self.world_tour.npc_idx.min(npcs.len().saturating_sub(1))) else {
            return;
        };
        let npc_id = npc.id.clone();
        let npc_name = self.data.text(locale, &npc.name_key).to_string();
        self.open_deck_select(npc_id, npc_name, self.world_tour.region_idx, None);
    }

    fn open_deck_select(
        &mut self,
        npc_id: String,
        npc_name: String,
        region_idx: usize,
        tournament_round: Option<u8>,
    ) {
        self.career.ensure_minimum_hand(&self.data);
        let mut deck = DeckSelectUi::new(npc_id, npc_name, region_idx, tournament_round);
        // Pre-fill top 5 if player has exactly 5 cards for zero friction
        if self.career.inventory.cards().len() == 5 {
            deck.auto_fill_top5(&self.career, &self.data);
        }
        self.deck_select = Some(deck);
        self.screen = ScreenMode::DeckSelect;
    }

    fn handle_deck_select_action(&mut self, action: InputAction) {
        let Some(deck) = &mut self.deck_select else {
            self.screen = ScreenMode::WorldTour;
            return;
        };
        let sorted = deck.sorted_inventory_indices(&self.career, &self.data);
        match action {
            InputAction::MoveUp => deck.cursor = step_prev(deck.cursor, sorted.len()),
            InputAction::MoveDown => deck.cursor = step_next(deck.cursor, sorted.len()),
            InputAction::SortCycle => {
                deck.sort = deck.sort.next();
                deck.cursor = 0;
            }
            InputAction::ToggleFilter => {
                deck.type_filter = deck.type_filter.next();
                deck.cursor = 0;
            }
            InputAction::AutoFill => {
                deck.auto_fill_top5(&self.career, &self.data);
            }
            InputAction::Confirm => {
                if let Some(&inv_idx) = sorted.get(deck.cursor) {
                    deck.toggle_card(inv_idx);
                }
            }
            InputAction::QuickStart => {
                if deck.ready_hand().is_some() {
                    self.launch_career_match_from_deck();
                }
            }
            InputAction::Cancel => {
                let back = if deck.tournament_round.is_some() {
                    ScreenMode::TrenoTournament
                } else {
                    ScreenMode::WorldTour
                };
                self.deck_select = None;
                self.screen = back;
            }
            _ => {}
        }
    }

    fn launch_career_match_from_deck(&mut self) {
        let Some(deck) = self.deck_select.take() else {
            return;
        };
        let Some(played_indices) = deck.ready_hand() else {
            self.deck_select = Some(deck);
            return;
        };
        let Some(npc) = self.data.world.npc(&deck.npc_id) else {
            return;
        };
        let p1_hand = played_indices.map(|i| self.career.inventory.cards()[i]);
        let seed = (timestamp() & 0xFFFF_FFFF) as u32;
        let mut rng = Mulberry32::new(seed.wrapping_add(7));
        let p2_hand = self.data.deal_npc(npc, &mut rng);
        let opp_kind = match CareerProfile::ai_difficulty_for_npc(npc) {
            AiDifficulty::Novice => OpponentKind::AiNovice,
            AiDifficulty::Adept => OpponentKind::AiAdept,
            AiDifficulty::Veteran => OpponentKind::AiVeteran,
            AiDifficulty::Master => OpponentKind::AiMaster,
        };
        let ctx = CareerMatchContext {
            npc_id: deck.npc_id,
            npc_name: deck.npc_name,
            region_idx: deck.region_idx,
            played_indices,
            tournament_round: deck.tournament_round,
        };
        let session = MatchSession::start_career(
            p1_hand,
            p2_hand,
            opp_kind,
            seed,
            ctx,
            self.settings.anim_speed,
            self.settings.locale,
        );
        self.session = Some(session);
        self.screen = ScreenMode::Tabletop;
    }

    fn handle_treno_action(&mut self, action: InputAction) {
        match action {
            InputAction::MoveLeft | InputAction::MoveRight => {
                self.career.treno_r2_branch = (self.career.treno_r2_branch + 1) % 2;
                self.save_career();
            }
            InputAction::QuickStart => {
                if !self.career.is_tournament_unlocked(&self.data) {
                    self.career
                        .progress_flags
                        .insert("treno_first_visit".to_string());
                    self.career
                        .progress_flags
                        .insert(self.data.world.tournament.unlock.clone());
                    self.save_career();
                } else {
                    self.launch_treno_round();
                }
            }
            InputAction::Confirm => {
                if self.career.is_tournament_unlocked(&self.data) {
                    self.launch_treno_round();
                } else {
                    self.career
                        .progress_flags
                        .insert("treno_first_visit".to_string());
                    self.career
                        .progress_flags
                        .insert(self.data.world.tournament.unlock.clone());
                    self.save_career();
                }
            }
            InputAction::Cancel => self.screen = self.prev_screen,
            _ => {}
        }
    }

    fn launch_treno_round(&mut self) {
        let round = self.career.current_tournament_round(&self.data);
        let Some(npc) = self.career.tournament_round_npc(&self.data, round) else {
            return;
        };
        let npc_id = npc.id.clone();
        let npc_name = format!(
            "[Treno R{round}] {}",
            self.data.text(self.settings.locale, &npc.name_key)
        );
        let treno_idx = self
            .data
            .world
            .regions
            .iter()
            .position(|r| r.id == "treno")
            .unwrap_or(5);
        self.open_deck_select(npc_id, npc_name, treno_idx, Some(round));
    }

    fn handle_binder_action(&mut self, action: InputAction) {
        if self.binder.show_collector_hall {
            match action {
                InputAction::InspectBoard | InputAction::Cancel => {
                    self.binder.show_collector_hall = false;
                }
                InputAction::MoveUp => {
                    self.binder.hall_scroll = self.binder.hall_scroll.saturating_sub(1);
                }
                InputAction::MoveDown => {
                    self.binder.hall_scroll = (self.binder.hall_scroll + 1).min(15);
                }
                _ => {}
            }
            return;
        }

        match action {
            InputAction::InspectBoard => {
                self.binder.show_collector_hall = true;
                self.binder.hall_scroll = 0;
            }
            InputAction::ToggleFilter => {
                self.binder.filter = self.binder.filter.next();
            }
            InputAction::MoveUp => {
                self.binder.species_cursor = (self.binder.species_cursor + 90) % 100;
                self.binder.copy_cursor = 0;
            }
            InputAction::MoveDown => {
                self.binder.species_cursor = (self.binder.species_cursor + 10) % 100;
                self.binder.copy_cursor = 0;
            }
            InputAction::MoveLeft => {
                self.binder.species_cursor = (self.binder.species_cursor + 99) % 100;
                self.binder.copy_cursor = 0;
            }
            InputAction::MoveRight => {
                self.binder.species_cursor = (self.binder.species_cursor + 1) % 100;
                self.binder.copy_cursor = 0;
            }
            InputAction::PagePrev | InputAction::PrevTab => {
                let len = self
                    .career
                    .copies_of_species(self.binder.species_cursor as u8)
                    .len();
                self.binder.step_copy(-1, len);
            }
            InputAction::PageNext | InputAction::NextTab => {
                let len = self
                    .career
                    .copies_of_species(self.binder.species_cursor as u8)
                    .len();
                self.binder.step_copy(1, len);
            }
            InputAction::Cancel => self.screen = self.prev_screen,
            _ => {}
        }
    }

    fn handle_discard_action(&mut self, action: InputAction) {
        let Some(pending) = &mut self.pending_discard else {
            self.screen = ScreenMode::WorldTour;
            return;
        };
        let len = pending.candidates.len();
        match action {
            InputAction::MoveUp => pending.cursor = step_prev(pending.cursor, len),
            InputAction::MoveDown => pending.cursor = step_next(pending.cursor, len),
            InputAction::Confirm => {
                let c = pending.cursor;
                pending.toggle_select(c);
            }
            InputAction::QuickStart if pending.can_confirm() => {
                let pending = self.pending_discard.take().unwrap();
                let ctx = pending.context.clone();
                let winner = pending.settlement.winner();
                if pending.commit(&mut self.career).is_ok() {
                    finalize_career_records(&mut self.career, &ctx, winner, &self.data);
                    self.progress
                        .achievements
                        .record_inventory(&self.career.inventory);
                    self.save_career();
                    self.save_progress();
                    self.screen = if ctx.tournament_round.is_some() {
                        ScreenMode::TrenoTournament
                    } else {
                        ScreenMode::WorldTour
                    };
                }
            }
            _ => {}
        }
    }

    /// Settle a finished Career match (updating inventory, NPC records, tournament state, dialogue).
    fn settle_active_career_match(&mut self, player_prize_pos: Option<u8>) {
        let Some(session) = &mut self.session else {
            return;
        };
        if session.career_settled {
            return;
        }
        let Some(ctx) = session.career_ctx.clone() else {
            return;
        };
        let outcome = match session.state.phase() {
            MatchPhase::Finished(o) => o.clone(),
            _ => return,
        };
        session.career_settled = true;

        let locale = self.settings.locale;
        if let Some(npc) = self.data.world.npc(&ctx.npc_id) {
            let state_key = match outcome.winner() {
                Some(Owner::Player) => "win",
                Some(Owner::Opponent) => "lose",
                None => "draw",
            };
            let line = CareerProfile::npc_dialogue(&self.data, npc, state_key, locale).to_string();
            self.world_tour.last_dialogue = Some((ctx.npc_id.clone(), line));
        }

        if matches!(outcome, MatchOutcome::DrawRematch) {
            self.career.draws += 1;
            self.save_career();
            return;
        }

        let prize_sel = match &outcome {
            MatchOutcome::PrizePick {
                winner: Owner::Player,
                ..
            } => player_prize_pos,
            MatchOutcome::PrizePick {
                winner: Owner::Opponent,
                eligible_positions,
                ..
            } => eligible_positions.first().copied(),
            _ => None,
        };

        match settle_career_match(&mut self.career, &session.state, prize_sel, ctx, &self.data) {
            Ok(None) => {
                session.prize_claimed = true;
                self.progress
                    .achievements
                    .record_inventory(&self.career.inventory);
                self.save_career();
                self.save_progress();
            }
            Ok(Some(pending)) => {
                session.prize_claimed = true;
                self.pending_discard = Some(pending);
                self.session = None;
                self.screen = ScreenMode::DiscardOverflow;
            }
            Err(_) => {
                session.prize_claimed = true;
            }
        }
    }

    // -----------------------------------------------------------------------
    // Wave R2B Handlers: Puzzles, Tutorial, Daily, Workshop, Achievements, Replays
    // -----------------------------------------------------------------------

    fn tabletop_return_screen(&self) -> ScreenMode {
        let Some(session) = &self.session else {
            return ScreenMode::PlayHub;
        };
        match &session.mode {
            TabletopMode::Puzzle(p) => {
                if p.from_workshop {
                    ScreenMode::Workshop
                } else {
                    ScreenMode::Puzzles
                }
            }
            TabletopMode::Tutorial(_) => ScreenMode::TutorialMenu,
            TabletopMode::Daily(_) => ScreenMode::DailyChallenge,
            TabletopMode::Standard => {
                if session
                    .career_ctx
                    .as_ref()
                    .and_then(|c| c.tournament_round)
                    .is_some()
                {
                    ScreenMode::TrenoTournament
                } else if session.career_ctx.is_some() {
                    ScreenMode::WorldTour
                } else {
                    ScreenMode::PlayHub
                }
            }
        }
    }

    fn restart_active_puzzle_or_tutorial(&mut self) {
        let Some(session) = &self.session else {
            return;
        };
        match &session.mode {
            TabletopMode::Puzzle(p) => {
                let puz = p.puzzle.clone();
                let idx = p.puzzle_idx;
                let from_ws = p.from_workshop;
                if let Ok(new_sess) = MatchSession::start_puzzle(
                    puz,
                    idx,
                    from_ws,
                    self.settings.anim_speed,
                    self.settings.locale,
                ) {
                    self.session = Some(new_sess);
                }
            }
            TabletopMode::Tutorial(t) => {
                let lesson = t.lesson;
                if let Ok(new_sess) = MatchSession::start_tutorial(
                    &self.data,
                    lesson,
                    self.settings.anim_speed,
                    self.settings.locale,
                ) {
                    self.session = Some(new_sess);
                }
            }
            _ => {}
        }
    }

    pub fn start_official_puzzle(&mut self, idx: usize) {
        let Some(puz) = self.data.puzzles.puzzles.get(idx).cloned() else {
            return;
        };
        match MatchSession::start_puzzle(
            puz,
            Some(idx),
            false,
            self.settings.anim_speed,
            self.settings.locale,
        ) {
            Ok(sess) => {
                self.session = Some(sess);
                self.screen = ScreenMode::Tabletop;
            }
            Err(err) => {
                self.modal = Some(ActiveModal::Notice {
                    title: "Puzzle Error".into(),
                    message: err,
                });
            }
        }
    }

    pub fn start_tutorial_lesson(&mut self, lesson: TutorialLesson) {
        match MatchSession::start_tutorial(
            &self.data,
            lesson,
            self.settings.anim_speed,
            self.settings.locale,
        ) {
            Ok(sess) => {
                self.session = Some(sess);
                self.screen = ScreenMode::Tabletop;
            }
            Err(err) => {
                self.modal = Some(ActiveModal::Notice {
                    title: "Tutorial Error".into(),
                    message: err,
                });
            }
        }
    }

    pub fn start_daily_challenge(&mut self) {
        let date = self.daily_ui.selected_date;
        match DailyChallenge::generate(date, &self.data.cards, &self.data.world) {
            Ok(ch) => match MatchSession::start_daily(
                &self.data,
                date,
                ch,
                self.settings.anim_speed,
                self.settings.locale,
            ) {
                Ok(sess) => {
                    self.session = Some(sess);
                    self.screen = ScreenMode::Tabletop;
                }
                Err(err) => {
                    self.modal = Some(ActiveModal::Notice {
                        title: "Daily Error".into(),
                        message: err,
                    });
                }
            },
            Err(err) => {
                self.modal = Some(ActiveModal::Notice {
                    title: "Daily Error".into(),
                    message: err.to_string(),
                });
            }
        }
    }

    fn handle_puzzles_action(&mut self, action: InputAction) {
        let len = self.data.puzzles.puzzles.len();
        match action {
            InputAction::MoveUp => self.puzzles_ui.cursor = step_prev(self.puzzles_ui.cursor, len),
            InputAction::MoveDown => {
                self.puzzles_ui.cursor = step_next(self.puzzles_ui.cursor, len);
            }
            InputAction::Confirm | InputAction::QuickStart => {
                self.start_official_puzzle(self.puzzles_ui.cursor);
            }
            InputAction::Cancel => self.screen = self.prev_screen,
            _ => {}
        }
    }

    fn handle_tutorial_menu_action(&mut self, action: InputAction) {
        let len = TutorialLesson::ALL.len();
        match action {
            InputAction::MoveUp => {
                self.tutorial_ui.cursor = step_prev(self.tutorial_ui.cursor, len);
            }
            InputAction::MoveDown => {
                self.tutorial_ui.cursor = step_next(self.tutorial_ui.cursor, len);
            }
            InputAction::Confirm | InputAction::QuickStart => {
                let lesson = TutorialLesson::ALL[self.tutorial_ui.cursor.min(len - 1)];
                self.start_tutorial_lesson(lesson);
            }
            InputAction::Cancel => self.screen = self.prev_screen,
            _ => {}
        }
    }

    fn handle_daily_action(&mut self, action: InputAction) {
        match action {
            InputAction::MoveLeft | InputAction::PrevTab => self.daily_ui.step_day(-1),
            InputAction::MoveRight | InputAction::NextTab => self.daily_ui.step_day(1),
            InputAction::Confirm | InputAction::QuickStart => self.start_daily_challenge(),
            InputAction::Cancel => self.screen = self.prev_screen,
            _ => {}
        }
    }

    fn export_workshop_code(&mut self) {
        let locale = self.settings.locale;
        match self.workshop_ui.draft.export_code() {
            Ok(code) => {
                let _ = copy_to_clipboard(&code);
                let preview: String = code.chars().take(120).collect();
                let suffix = if code.chars().count() > 120 {
                    "…"
                } else {
                    ""
                };
                self.modal = Some(ActiveModal::Notice {
                    title: pick4(
                        locale,
                        "★ 残局分享码已通过 OSC 52 复制！",
                        "★ 殘局分享碼已透過 OSC 52 複製！",
                        "★ Share Code Copied via OSC 52!",
                        "★ パズルコードを OSC 52 でコピーしました！",
                    )
                    .into(),
                    message: format!("{preview}{suffix}"),
                });
            }
            Err(err) => {
                self.workshop_ui.status_msg = Some(err.to_string());
            }
        }
    }

    fn save_workshop_draft(&mut self) {
        let puzzle = self.workshop_ui.draft.puzzle().clone();
        if let Err(err) = puzzle.start() {
            self.workshop_ui.status_msg = Some(err.to_string());
            return;
        }
        if let Some(existing) = self
            .progress
            .workshop_drafts
            .iter_mut()
            .find(|p| p.id == puzzle.id)
        {
            *existing = puzzle;
        } else {
            self.progress.workshop_drafts.push(puzzle);
        }
        self.save_progress();
        let locale = self.settings.locale;
        self.workshop_ui.status_msg = Some(
            pick4(
                locale,
                "草稿已原子保存至本地！",
                "草稿已原子儲存至本地！",
                "Draft saved locally!",
                "下書きを保存しました！",
            )
            .into(),
        );
    }

    fn playtest_workshop_draft(&mut self) {
        let puzzle = self.workshop_ui.draft.puzzle().clone();
        match MatchSession::start_puzzle(
            puzzle,
            None,
            true,
            self.settings.anim_speed,
            self.settings.locale,
        ) {
            Ok(sess) => {
                self.session = Some(sess);
                self.screen = ScreenMode::Tabletop;
            }
            Err(err) => {
                self.workshop_ui.status_msg = Some(err);
            }
        }
    }

    fn handle_workshop_action(&mut self, action: InputAction) {
        match action {
            InputAction::PrevTab => self.workshop_ui.pane = self.workshop_ui.pane.prev(),
            InputAction::NextTab => self.workshop_ui.pane = self.workshop_ui.pane.next(),
            InputAction::QuickStart => self.playtest_workshop_draft(),
            InputAction::Cancel => self.screen = self.prev_screen,
            _ => match self.workshop_ui.pane {
                WorkshopPane::Board => match action {
                    InputAction::MoveUp => {
                        let r = (self.workshop_ui.board_cursor / 4 + 3) % 4;
                        let c = self.workshop_ui.board_cursor % 4;
                        self.workshop_ui.board_cursor = r * 4 + c;
                    }
                    InputAction::MoveDown => {
                        let r = (self.workshop_ui.board_cursor / 4 + 1) % 4;
                        let c = self.workshop_ui.board_cursor % 4;
                        self.workshop_ui.board_cursor = r * 4 + c;
                    }
                    InputAction::MoveLeft => {
                        let r = self.workshop_ui.board_cursor / 4;
                        let c = (self.workshop_ui.board_cursor % 4 + 3) % 4;
                        self.workshop_ui.board_cursor = r * 4 + c;
                    }
                    InputAction::MoveRight => {
                        let r = self.workshop_ui.board_cursor / 4;
                        let c = (self.workshop_ui.board_cursor % 4 + 1) % 4;
                        self.workshop_ui.board_cursor = r * 4 + c;
                    }
                    InputAction::Confirm => self.workshop_ui.toggle_place_or_flip_at_cursor(),
                    _ => {}
                },
                WorkshopPane::Hands => match action {
                    InputAction::MoveUp => {
                        self.workshop_ui.hand_cursor = step_prev(self.workshop_ui.hand_cursor, 10);
                    }
                    InputAction::MoveDown => {
                        self.workshop_ui.hand_cursor = step_next(self.workshop_ui.hand_cursor, 10);
                    }
                    InputAction::Confirm => {
                        self.workshop_ui.pane = WorkshopPane::CardEditor;
                    }
                    _ => {}
                },
                WorkshopPane::CardEditor => match action {
                    InputAction::MoveUp => {
                        self.workshop_ui.editor_row = step_prev(self.workshop_ui.editor_row, 6);
                    }
                    InputAction::MoveDown => {
                        self.workshop_ui.editor_row = step_next(self.workshop_ui.editor_row, 6);
                    }
                    InputAction::MoveLeft => self.workshop_ui.adjust_editor_field(-1, &self.data),
                    InputAction::MoveRight | InputAction::Confirm => {
                        self.workshop_ui.adjust_editor_field(1, &self.data);
                    }
                    _ => {}
                },
                WorkshopPane::Settings => match action {
                    InputAction::MoveUp => {
                        self.workshop_ui.settings_row = step_prev(self.workshop_ui.settings_row, 4);
                    }
                    InputAction::MoveDown => {
                        self.workshop_ui.settings_row = step_next(self.workshop_ui.settings_row, 4);
                    }
                    InputAction::MoveLeft => {
                        self.workshop_ui.adjust_setting_field(-1, &self.progress);
                    }
                    InputAction::MoveRight | InputAction::Confirm => {
                        self.workshop_ui.adjust_setting_field(1, &self.progress);
                    }
                    _ => {}
                },
            },
        }
    }

    fn handle_achievements_action(&mut self, action: InputAction) {
        let len = tmt_core::ACHIEVEMENT_COUNT;
        match action {
            InputAction::MoveUp => {
                self.achievements_ui.cursor = step_prev(self.achievements_ui.cursor, len);
            }
            InputAction::MoveDown => {
                self.achievements_ui.cursor = step_next(self.achievements_ui.cursor, len);
            }
            InputAction::Cancel => self.screen = self.prev_screen,
            _ => {}
        }
    }

    fn open_selected_replay(&mut self, auto_coach: bool) {
        let Some(item) = self.replays_ui.items.get(self.replays_ui.cursor).cloned() else {
            return;
        };
        match ReplayViewerState::open(item.record) {
            Ok(mut viewer) => {
                if auto_coach {
                    viewer.start_coach(&self.data);
                }
                self.replays_ui.viewer = Some(viewer);
            }
            Err(err) => {
                self.modal = Some(ActiveModal::Notice {
                    title: "Replay Error".into(),
                    message: err,
                });
            }
        }
    }

    fn delete_selected_replay(&mut self) {
        let Some(item) = self.replays_ui.items.get(self.replays_ui.cursor).cloned() else {
            return;
        };
        let _ = self.storage.delete_replay(&item.path);
        self.reload_replays();
    }

    fn handle_replays_action(&mut self, action: InputAction) {
        if let Some(viewer) = &mut self.replays_ui.viewer {
            match action {
                InputAction::MoveLeft | InputAction::MoveUp | InputAction::PrevTab => {
                    viewer.step_prev();
                }
                InputAction::MoveRight | InputAction::MoveDown | InputAction::NextTab => {
                    viewer.step_next();
                }
                InputAction::QuickStart => viewer.start_coach(&self.data),
                InputAction::Cancel => self.replays_ui.viewer = None,
                _ => {}
            }
        } else {
            let len = self.replays_ui.items.len();
            match action {
                InputAction::MoveUp => {
                    self.replays_ui.cursor = step_prev(self.replays_ui.cursor, len)
                }
                InputAction::MoveDown => {
                    self.replays_ui.cursor = step_next(self.replays_ui.cursor, len);
                }
                InputAction::Confirm => self.open_selected_replay(false),
                InputAction::Cancel => self.screen = self.prev_screen,
                _ => {}
            }
        }
    }

    fn handle_tabletop_action(&mut self, action: InputAction) {
        let Some(session) = &mut self.session else {
            self.screen = ScreenMode::PlayHub;
            return;
        };

        if session.presenter.is_busy() {
            if action == InputAction::Confirm {
                session.presenter.skip_current();
            } else if action == InputAction::Cancel {
                self.modal = Some(ActiveModal::PauseMenu { cursor: 0 });
            }
            return;
        }

        // Puzzle Completion / Failure Overlay Handling
        if let TabletopMode::Puzzle(p) = &mut session.mode
            && p.session.status() != PuzzleStatus::InProgress
        {
            let solved = p.session.status() == PuzzleStatus::Solved;
            let has_next = solved
                && p.puzzle_idx
                    .is_some_and(|i| i + 1 < self.data.puzzles.puzzles.len());
            let btn_count = if has_next { 3 } else { 2 };
            match action {
                InputAction::MoveLeft => p.result_cursor = step_prev(p.result_cursor, btn_count),
                InputAction::MoveRight => p.result_cursor = step_next(p.result_cursor, btn_count),
                InputAction::Confirm => {
                    let choice = p.result_cursor;
                    let next_idx = p.puzzle_idx.map(|i| i + 1);
                    let from_ws = p.from_workshop;
                    if has_next && choice == 0 {
                        if let Some(ni) = next_idx {
                            self.puzzles_ui.cursor = ni;
                            self.start_official_puzzle(ni);
                        }
                    } else if (has_next && choice == 1) || (!has_next && choice == 0) {
                        self.restart_active_puzzle_or_tutorial();
                    } else {
                        self.session = None;
                        self.screen = if from_ws {
                            ScreenMode::Workshop
                        } else {
                            ScreenMode::Puzzles
                        };
                    }
                }
                InputAction::Cancel => {
                    let from_ws = p.from_workshop;
                    self.session = None;
                    self.screen = if from_ws {
                        ScreenMode::Workshop
                    } else {
                        ScreenMode::Puzzles
                    };
                }
                _ => {}
            }
            return;
        }

        // Tutorial Exercise / Lesson Completion Overlay Handling
        if let TabletopMode::Tutorial(t) = &mut session.mode
            && t.session.status() != TutorialStatus::Practicing
        {
            let is_lesson_done = t.session.status() == TutorialStatus::LessonComplete;
            let btn_count = if is_lesson_done { 2 } else { 1 };
            match action {
                InputAction::MoveLeft => t.result_cursor = step_prev(t.result_cursor, btn_count),
                InputAction::MoveRight => t.result_cursor = step_next(t.result_cursor, btn_count),
                InputAction::Confirm => {
                    if !is_lesson_done {
                        if t.session.advance_exercise() {
                            session.state = t.session.state().clone();
                            t.last_feedback = None;
                            session.locked_slot = None;
                            session.focus = TabletopFocus::Hand;
                            session.sync_tutorial_cursors();
                        }
                    } else if t.result_cursor == 0 {
                        let cur_num = t.lesson.number();
                        if cur_num < 5 {
                            let next_lesson = TutorialLesson::ALL[usize::from(cur_num)];
                            self.tutorial_ui.cursor = usize::from(cur_num);
                            self.start_tutorial_lesson(next_lesson);
                        } else {
                            self.session = None;
                            self.screen = ScreenMode::WorldTour;
                        }
                    } else {
                        self.session = None;
                        self.screen = ScreenMode::TutorialMenu;
                    }
                }
                InputAction::Cancel => {
                    self.session = None;
                    self.screen = ScreenMode::TutorialMenu;
                }
                _ => {}
            }
            return;
        }

        if let MatchPhase::Finished(outcome) = session.state.phase().clone() {
            let is_local_2p = session.opponent == OpponentKind::Local2P;
            let is_daily = matches!(session.mode, TabletopMode::Daily(_));
            let needs_pick = matches!(
                outcome,
                MatchOutcome::PrizePick { winner, .. }
                    if (winner == Owner::Player || is_local_2p) && !is_daily
            ) && !session.prize_claimed;
            let opts = session.prize_options();

            if needs_pick && !opts.is_empty() {
                match action {
                    InputAction::MoveUp => {
                        session.prize_cursor = step_prev(session.prize_cursor, opts.len());
                    }
                    InputAction::MoveDown => {
                        session.prize_cursor = step_next(session.prize_cursor, opts.len());
                    }
                    InputAction::Confirm => {
                        let picked_pos = opts[session.prize_cursor].board_pos;
                        if session.career_ctx.is_some() {
                            self.settle_active_career_match(Some(picked_pos));
                        } else {
                            session.prize_claimed = true;
                        }
                    }
                    InputAction::Cancel => {
                        let back = self.tabletop_return_screen();
                        self.session = None;
                        self.screen = back;
                    }
                    _ => {}
                }
            } else {
                match action {
                    InputAction::MoveLeft | InputAction::MoveRight => {
                        session.prize_button_cursor = 1 - session.prize_button_cursor;
                    }
                    InputAction::Confirm => {
                        if session.prize_button_cursor == 0 {
                            if is_daily {
                                self.start_daily_challenge();
                            } else if let Some(ctx) = session.career_ctx.clone() {
                                self.session = None;
                                self.open_deck_select(
                                    ctx.npc_id,
                                    ctx.npc_name,
                                    ctx.region_idx,
                                    ctx.tournament_round,
                                );
                            } else {
                                let opp = session.opponent;
                                let tier = session.pool_tier;
                                self.start_quick_match(opp, tier, None);
                            }
                        } else {
                            let back = self.tabletop_return_screen();
                            self.session = None;
                            self.screen = back;
                        }
                    }
                    InputAction::Cancel => {
                        let back = self.tabletop_return_screen();
                        self.session = None;
                        self.screen = back;
                    }
                    _ => {}
                }
            }
            return;
        }

        if !session.is_human_turn() {
            if action == InputAction::Cancel {
                self.modal = Some(ActiveModal::PauseMenu { cursor: 0 });
            }
            return;
        }

        if let MatchPhase::SelectBattleTarget {
            pending_targets, ..
        } = session.state.phase().clone()
        {
            match action {
                InputAction::MoveUp | InputAction::MoveLeft => {
                    if let Some(idx) = pending_targets
                        .iter()
                        .position(|&p| p == session.board_cursor)
                    {
                        session.board_cursor =
                            pending_targets[step_prev(idx, pending_targets.len())];
                    } else if let Some(&p) = pending_targets.first() {
                        session.board_cursor = p;
                    }
                }
                InputAction::MoveDown | InputAction::MoveRight => {
                    if let Some(idx) = pending_targets
                        .iter()
                        .position(|&p| p == session.board_cursor)
                    {
                        session.board_cursor =
                            pending_targets[step_next(idx, pending_targets.len())];
                    } else if let Some(&p) = pending_targets.first() {
                        session.board_cursor = p;
                    }
                }
                InputAction::Confirm => {
                    if pending_targets.contains(&session.board_cursor) {
                        let target = session.board_cursor;
                        session.apply_action(
                            MoveAction::SelectBattleTarget {
                                defender_pos: target,
                            },
                            &self.data,
                            self.settings.anim_speed,
                            self.settings.locale,
                        );
                    }
                }
                InputAction::Cancel => self.modal = Some(ActiveModal::PauseMenu { cursor: 0 }),
                _ => {}
            }
            return;
        }

        if let InputAction::SelectSlot(slot) = action {
            let viewer = session.active_viewer();
            if session.state.hand(viewer)[slot].is_some() {
                session.hand_cursor = slot;
                session.locked_slot = Some(slot);
                session.focus = TabletopFocus::Board;
                session.snap_board_cursor_to_empty();
            }
            return;
        }

        if action == InputAction::InspectBoard {
            session.focus = match session.focus {
                TabletopFocus::InspectBoard => TabletopFocus::Hand,
                _ => TabletopFocus::InspectBoard,
            };
            return;
        }

        match session.focus {
            TabletopFocus::Hand => match action {
                InputAction::MoveUp => session.move_hand_cursor(-1),
                InputAction::MoveDown => session.move_hand_cursor(1),
                InputAction::MoveLeft => session.focus = TabletopFocus::InspectBoard,
                InputAction::Confirm => {
                    let viewer = session.active_viewer();
                    if session.state.hand(viewer)[session.hand_cursor].is_some() {
                        session.locked_slot = Some(session.hand_cursor);
                        session.focus = TabletopFocus::Board;
                        session.snap_board_cursor_to_empty();
                    }
                }
                InputAction::Cancel => self.modal = Some(ActiveModal::PauseMenu { cursor: 0 }),
                _ => {}
            },
            TabletopFocus::Board => match action {
                InputAction::MoveUp => session.move_board_cursor(-1, 0),
                InputAction::MoveDown => session.move_board_cursor(1, 0),
                InputAction::MoveLeft => session.move_board_cursor(0, -1),
                InputAction::MoveRight => session.move_board_cursor(0, 1),
                InputAction::Cancel => {
                    session.locked_slot = None;
                    session.focus = TabletopFocus::Hand;
                }
                InputAction::Confirm => {
                    if let Some(slot) = session.locked_slot
                        && session.state.board()[session.board_cursor as usize] == Cell::Empty
                    {
                        let pos = session.board_cursor;
                        session.apply_action(
                            MoveAction::PlaceCard {
                                hand_slot: slot as u8,
                                pos,
                            },
                            &self.data,
                            self.settings.anim_speed,
                            self.settings.locale,
                        );
                    }
                }
                _ => {}
            },
            TabletopFocus::InspectBoard => match action {
                InputAction::MoveUp => session.move_board_cursor(-1, 0),
                InputAction::MoveDown => session.move_board_cursor(1, 0),
                InputAction::MoveLeft => session.move_board_cursor(0, -1),
                InputAction::MoveRight => session.move_board_cursor(0, 1),
                InputAction::Cancel | InputAction::Confirm => {
                    session.focus = TabletopFocus::Hand;
                }
                _ => {}
            },
        }
    }

    pub fn handle_mouse(&mut self, ev: MouseEvent) {
        self.active_device = ActiveInputDevice::KeyboardMouse;
        let pos = Position::new(ev.column, ev.row);

        match ev.kind {
            MouseEventKind::ScrollUp => {
                self.handle_action(InputAction::MoveUp);
                return;
            }
            MouseEventKind::ScrollDown => {
                self.handle_action(InputAction::MoveDown);
                return;
            }
            MouseEventKind::Down(MouseButton::Right) => {
                self.handle_action(InputAction::Cancel);
                return;
            }
            _ => {}
        }

        let is_click = matches!(ev.kind, MouseEventKind::Down(MouseButton::Left));
        let is_move = matches!(ev.kind, MouseEventKind::Moved);
        if !is_click && !is_move {
            return;
        }

        if let Some(modal) = &mut self.modal {
            if let Some(idx) = hover_index(&self.hit_map.modal_buttons, pos) {
                match modal {
                    ActiveModal::PauseMenu { cursor }
                    | ActiveModal::ConfirmExitMatch { cursor }
                    | ActiveModal::ConfirmQuitApp { cursor }
                    | ActiveModal::ConfirmResetSave { cursor }
                    | ActiveModal::ConfirmResetCareer { cursor } => *cursor = idx,
                    _ => {}
                }
                if is_click {
                    self.handle_modal_action(InputAction::Confirm);
                }
            }
            return;
        }

        // Footer ButtonBar clicks per screen
        if is_click && let Some(btn_idx) = hover_index(&self.hit_map.footer_buttons, pos) {
            self.handle_footer_button_click(btn_idx);
            return;
        }

        match self.screen {
            ScreenMode::Title => {
                if is_click {
                    if let Some(r) = self.hit_map.title_lang_pill
                        && r.contains(pos)
                    {
                        self.handle_action(InputAction::NextLocale);
                        return;
                    }
                    if let Some(r) = self.hit_map.title_theme_pill
                        && r.contains(pos)
                    {
                        self.handle_action(InputAction::NextTheme);
                        return;
                    }
                }
                if let Some(idx) = hover_index(&self.hit_map.title_items, pos) {
                    self.title_cursor = idx;
                    if is_click {
                        self.activate_title_item(idx);
                    }
                }
            }
            ScreenMode::PlayHub => {
                if is_click && let Some(tab_idx) = hover_index(&self.hit_map.hub_tabs, pos) {
                    self.hub_category = HubCategory::ALL[tab_idx.min(2)];
                    self.hub_cursor = 0;
                    return;
                }
                if let Some(idx) = hover_index(&self.hit_map.hub_items, pos) {
                    self.hub_cursor = idx;
                    if is_click {
                        self.activate_hub_entry(idx);
                    }
                }
            }
            ScreenMode::QuickSetup => {
                if let Some(idx) = hover_index(&self.hit_map.setup_rows, pos) {
                    self.quick_setup.cursor = idx;
                    if is_click {
                        self.handle_setup_action(InputAction::MoveRight);
                    }
                }
            }
            ScreenMode::Settings => {
                if let Some(idx) = hover_index(&self.hit_map.settings_rows, pos) {
                    self.settings_cursor = idx;
                    if is_click {
                        self.handle_settings_action(InputAction::Confirm);
                    }
                }
            }
            ScreenMode::Gallery => {
                if is_click {
                    for (i, r) in self.hit_map.gallery_tabs.iter().enumerate() {
                        if r.contains(pos) {
                            self.gallery.tab = GalleryTab::ALL[i];
                            return;
                        }
                    }
                }
                if let Some(&(idx, _)) = self
                    .hit_map
                    .gallery_items
                    .iter()
                    .find(|(_, r)| r.contains(pos))
                {
                    match self.gallery.tab {
                        GalleryTab::Cards => self.gallery.card_idx = idx,
                        GalleryTab::UiSprites => self.gallery.ui_idx = idx,
                        GalleryTab::WorldMap => {}
                    }
                }
            }
            ScreenMode::WorldTour => {
                if is_click && let Some(reg_idx) = self.hit_map.world_map_region_at(pos) {
                    self.world_tour.region_idx = reg_idx;
                    self.world_tour.location_idx = 0;
                    self.world_tour.npc_idx = 0;
                    self.career.selected_region_idx = reg_idx;
                    return;
                }
                if is_click && let Some(reg_idx) = hover_index(&self.hit_map.world_regions, pos) {
                    if reg_idx < self.data.world.regions.len() {
                        self.world_tour.region_idx = reg_idx;
                        self.world_tour.location_idx = 0;
                        self.world_tour.npc_idx = 0;
                        self.world_tour.focus = WorldFocus::Regions;
                        self.career.selected_region_idx = reg_idx;
                    }
                    return;
                }
                if is_click && let Some(loc_idx) = hover_index(&self.hit_map.world_subloc_tabs, pos)
                {
                    self.world_tour.location_idx = loc_idx;
                    self.world_tour.npc_idx = 0;
                    self.world_tour.focus = WorldFocus::Npcs;
                    return;
                }
                if let Some(npc_row) = hover_index(&self.hit_map.world_npcs, pos) {
                    self.world_tour.npc_idx = npc_row;
                    self.world_tour.focus = WorldFocus::Npcs;
                    if is_click {
                        self.challenge_selected_world_npc();
                    }
                }
            }
            ScreenMode::DeckSelect => {
                if is_click && let Some(slot) = hover_index(&self.hit_map.deck_selected_slots, pos)
                {
                    if let Some(deck) = &mut self.deck_select {
                        deck.remove_slot(slot);
                    }
                    return;
                }
                if let Some(&(pos_idx, _)) =
                    self.hit_map.deck_list.iter().find(|(_, r)| r.contains(pos))
                {
                    if let Some(deck) = &mut self.deck_select {
                        deck.cursor = pos_idx;
                    }
                    if is_click {
                        self.handle_deck_select_action(InputAction::Confirm);
                    }
                }
            }
            ScreenMode::DiscardOverflow => {
                if let Some(&(idx, _)) = self
                    .hit_map
                    .discard_list
                    .iter()
                    .find(|(_, r)| r.contains(pos))
                {
                    if let Some(p) = &mut self.pending_discard {
                        p.cursor = idx;
                    }
                    if is_click {
                        self.handle_discard_action(InputAction::Confirm);
                    }
                }
            }
            ScreenMode::Binder => {
                if !self.binder.show_collector_hall
                    && let Some(sid) = self.hit_map.binder_species_at(pos)
                {
                    self.binder.species_cursor = sid;
                    self.binder.copy_cursor = 0;
                }
            }
            ScreenMode::Puzzles => {
                if let Some(&(idx, _)) = self
                    .hit_map
                    .puzzles_list
                    .iter()
                    .find(|(_, r)| r.contains(pos))
                {
                    self.puzzles_ui.cursor = idx;
                    if is_click {
                        self.start_official_puzzle(idx);
                    }
                }
            }
            ScreenMode::TutorialMenu => {
                if let Some(&(idx, _)) = self
                    .hit_map
                    .tutorial_list
                    .iter()
                    .find(|(_, r)| r.contains(pos))
                {
                    self.tutorial_ui.cursor = idx;
                    if is_click {
                        let lesson = TutorialLesson::ALL[idx.min(TutorialLesson::ALL.len() - 1)];
                        self.start_tutorial_lesson(lesson);
                    }
                }
            }
            ScreenMode::Achievements => {
                if let Some(&(idx, _)) = self
                    .hit_map
                    .achievements_list
                    .iter()
                    .find(|(_, r)| r.contains(pos))
                {
                    self.achievements_ui.cursor = idx;
                }
            }
            ScreenMode::Workshop => {
                if let Some(cell) = self
                    .hit_map
                    .workshop_board
                    .iter()
                    .position(|r| r.contains(pos))
                {
                    self.workshop_ui.board_cursor = cell as u8;
                    if is_click {
                        self.workshop_ui.pane = WorkshopPane::Board;
                        self.workshop_ui.toggle_place_or_flip_at_cursor();
                    }
                } else if let Some(slot) = self
                    .hit_map
                    .workshop_hands
                    .iter()
                    .position(|r| r.contains(pos))
                {
                    self.workshop_ui.hand_cursor = slot;
                    if is_click {
                        self.workshop_ui.pane = WorkshopPane::Hands;
                    }
                }
            }
            ScreenMode::Replays => {
                if let Some(viewer) = &mut self.replays_ui.viewer {
                    if let Some(&(frame_idx, _)) = self
                        .hit_map
                        .replay_timeline
                        .iter()
                        .find(|(_, r)| r.contains(pos))
                        && is_click
                    {
                        let _ = viewer.player.seek(frame_idx);
                    }
                } else if let Some(&(idx, _)) = self
                    .hit_map
                    .replay_list
                    .iter()
                    .find(|(_, r)| r.contains(pos))
                {
                    self.replays_ui.cursor = idx;
                    if is_click {
                        self.open_selected_replay(false);
                    }
                }
            }
            ScreenMode::TrenoTournament | ScreenMode::DailyChallenge => {}
            ScreenMode::Tabletop => {
                let Some(session) = &mut self.session else {
                    return;
                };
                if session.is_finished() && !session.presenter.is_busy() {
                    if let Some(idx) = hover_index(&self.hit_map.prize_options, pos) {
                        session.prize_cursor = idx;
                    }
                    if let Some(idx) = hover_index(&self.hit_map.prize_buttons, pos) {
                        match &mut session.mode {
                            TabletopMode::Puzzle(p) => p.result_cursor = idx,
                            TabletopMode::Tutorial(t) => t.result_cursor = idx,
                            _ => session.prize_button_cursor = idx,
                        }
                        if is_click {
                            self.handle_tabletop_action(InputAction::Confirm);
                        }
                    }
                    return;
                }
                if let Some(slot) = self.hit_map.hand_slot_at(pos) {
                    let viewer = session.active_viewer();
                    if session.state.hand(viewer)[slot].is_some() {
                        session.hand_cursor = slot;
                        if is_click {
                            session.locked_slot = Some(slot);
                            session.focus = TabletopFocus::Board;
                        }
                    }
                } else if let Some(cell) = self.hit_map.board_cell_at(pos) {
                    session.board_cursor = cell;
                    if is_click {
                        if matches!(session.state.phase(), MatchPhase::SelectBattleTarget { .. }) {
                            self.handle_tabletop_action(InputAction::Confirm);
                        } else if session.locked_slot.is_some()
                            && session.state.board()[cell as usize] == Cell::Empty
                        {
                            session.focus = TabletopFocus::Board;
                            self.handle_tabletop_action(InputAction::Confirm);
                        } else if session.state.board()[cell as usize].occupied().is_some() {
                            session.focus = TabletopFocus::InspectBoard;
                        }
                    }
                }
            }
        }
    }

    fn handle_footer_button_click(&mut self, idx: usize) {
        match self.screen {
            ScreenMode::Title => match idx {
                0 => self.activate_title_item(self.title_cursor),
                1 => self.handle_action(InputAction::NextTheme),
                2 => self.handle_action(InputAction::NextLocale),
                3 => self.handle_action(InputAction::Help),
                _ => self.handle_action(InputAction::Quit),
            },
            ScreenMode::PlayHub => match idx {
                0 => self.activate_hub_entry(self.hub_cursor),
                1 => self.handle_hub_action(InputAction::NextTab),
                2 => self.handle_action(InputAction::NextTheme),
                _ => self.screen = ScreenMode::Title,
            },
            ScreenMode::QuickSetup => match idx {
                0 => self.handle_setup_action(InputAction::QuickStart),
                1 => self.handle_setup_action(InputAction::MoveRight),
                _ => self.screen = self.prev_screen,
            },
            ScreenMode::Settings => match idx {
                0 => self.handle_settings_action(InputAction::MoveRight),
                1 => self.handle_settings_action(InputAction::Confirm),
                _ => self.handle_settings_action(InputAction::Cancel),
            },
            ScreenMode::WorldTour => match idx {
                0 => self.challenge_selected_world_npc(),
                1 => self.handle_world_tour_action(InputAction::ToggleFilter),
                2 => self.handle_world_tour_action(InputAction::QuickStart),
                3 => {
                    self.prev_screen = ScreenMode::WorldTour;
                    self.screen = ScreenMode::TrenoTournament;
                }
                4 => {
                    self.prev_screen = ScreenMode::WorldTour;
                    self.binder.show_collector_hall = false;
                    self.screen = ScreenMode::Binder;
                }
                _ => self.handle_world_tour_action(InputAction::Cancel),
            },
            ScreenMode::DeckSelect => match idx {
                0 => self.handle_deck_select_action(InputAction::Confirm),
                1 => self.handle_deck_select_action(InputAction::AutoFill),
                2 => self.handle_deck_select_action(InputAction::SortCycle),
                3 => self.handle_deck_select_action(InputAction::ToggleFilter),
                4 => self.handle_deck_select_action(InputAction::QuickStart),
                _ => self.handle_deck_select_action(InputAction::Cancel),
            },
            ScreenMode::TrenoTournament => match idx {
                0 => self.handle_treno_action(InputAction::Confirm),
                1 => self.handle_treno_action(InputAction::MoveRight),
                _ => self.handle_treno_action(InputAction::Cancel),
            },
            ScreenMode::Binder => match idx {
                0 => self.handle_binder_action(InputAction::InspectBoard),
                1 => self.handle_binder_action(InputAction::PageNext),
                2 => self.handle_binder_action(InputAction::ToggleFilter),
                _ => self.handle_binder_action(InputAction::Cancel),
            },
            ScreenMode::DiscardOverflow => match idx {
                0 => self.handle_discard_action(InputAction::Confirm),
                _ => self.handle_discard_action(InputAction::QuickStart),
            },
            ScreenMode::Puzzles => match idx {
                0 => self.start_official_puzzle(self.puzzles_ui.cursor),
                1 => self.puzzles_ui.show_hint_preview = !self.puzzles_ui.show_hint_preview,
                2 => self.handle_action(InputAction::NextTheme),
                _ => self.screen = self.prev_screen,
            },
            ScreenMode::TutorialMenu => match idx {
                0 => {
                    let lesson = TutorialLesson::ALL
                        [self.tutorial_ui.cursor.min(TutorialLesson::ALL.len() - 1)];
                    self.start_tutorial_lesson(lesson);
                }
                1 => {
                    self.prev_screen = ScreenMode::TutorialMenu;
                    self.screen = ScreenMode::WorldTour;
                }
                _ => self.screen = self.prev_screen,
            },
            ScreenMode::DailyChallenge => match idx {
                0 => self.start_daily_challenge(),
                1 => self.daily_ui.step_day(-1),
                2 => self.daily_ui.step_day(1),
                3 => self.daily_ui.jump_today(),
                _ => self.screen = self.prev_screen,
            },
            ScreenMode::Workshop => match idx {
                0 => self.workshop_ui.start_verify(),
                1 => self.playtest_workshop_draft(),
                2 => self.export_workshop_code(),
                3 => {
                    self.modal = Some(ActiveModal::ImportWorkshopCode {
                        input: String::new(),
                        error: None,
                    });
                }
                4 => self.save_workshop_draft(),
                _ => self.screen = self.prev_screen,
            },
            ScreenMode::Achievements => match idx {
                0 => self.handle_action(InputAction::NextTheme),
                _ => self.screen = self.prev_screen,
            },
            ScreenMode::Replays => {
                if let Some(viewer) = &mut self.replays_ui.viewer {
                    match idx {
                        0 => viewer.step_prev(),
                        1 => viewer.step_next(),
                        2 => viewer.start_coach(&self.data),
                        _ => self.replays_ui.viewer = None,
                    }
                } else {
                    match idx {
                        0 => self.open_selected_replay(false),
                        1 => self.delete_selected_replay(),
                        _ => self.screen = self.prev_screen,
                    }
                }
            }
            ScreenMode::Tabletop => match idx {
                0 => self.handle_tabletop_action(InputAction::InspectBoard),
                1 => self.handle_action(InputAction::ToggleRenderMode),
                2 => self.handle_action(InputAction::NextTheme),
                3 => self.handle_action(InputAction::Help),
                4 => self.modal = Some(ActiveModal::PauseMenu { cursor: 0 }),
                5 => self.restart_active_puzzle_or_tutorial(),
                6 => {
                    if let Some(session) = &mut self.session
                        && let TabletopMode::Puzzle(p) = &mut session.mode
                    {
                        p.show_hint = !p.show_hint;
                    }
                }
                _ => self.modal = Some(ActiveModal::PauseMenu { cursor: 0 }),
            },
            ScreenMode::Gallery => {}
        }
    }

    pub fn render(&mut self, frame: &mut Frame) {
        let area = frame.area();
        let theme = self.settings.theme.palette();
        let locale = self.settings.locale;
        let glyphs = self.glyphs();
        self.hit_map.clear();

        match self.screen {
            ScreenMode::Title => {
                let out = render_title_stage(
                    frame,
                    area,
                    self.title_cursor,
                    &self.career,
                    &self.progress,
                    self.storage.has_career_save(),
                    &self.data,
                    &self.sprites,
                    locale,
                    self.settings.theme,
                    &theme,
                    &glyphs,
                    self.settings.graphics_mode,
                    self.settings.anim_speed,
                    self.pulse_clock_ms,
                    self.engine_p2.as_deref(),
                );
                self.hit_map.title_items = out.menu_items;
                self.hit_map.footer_buttons = out.footer_buttons;
                self.hit_map.title_lang_pill = out.lang_pill;
                self.hit_map.title_theme_pill = out.theme_pill;
            }
            ScreenMode::PlayHub => {
                let out = render_play_hub(
                    frame,
                    area,
                    self.hub_category,
                    self.hub_cursor,
                    &self.career,
                    &self.progress,
                    self.replays_ui.items.len(),
                    &self.data,
                    &self.sprites,
                    locale,
                    &theme,
                    &glyphs,
                    self.settings.graphics_mode,
                );
                self.hit_map.hub_tabs = out.tab_rects;
                self.hit_map.hub_items = out.item_rects;
                self.hit_map.footer_buttons = out.footer_buttons;
            }
            ScreenMode::QuickSetup => {
                let out = render_quick_setup(
                    frame,
                    area,
                    &self.quick_setup,
                    self.engine_p2.as_deref(),
                    &self.data,
                    &self.sprites,
                    locale,
                    &theme,
                    &glyphs,
                    self.settings.graphics_mode,
                );
                self.hit_map.setup_rows = out.row_rects;
                self.hit_map.footer_buttons = out.footer_buttons;
            }
            ScreenMode::Settings => {
                let out = render_settings(
                    frame,
                    area,
                    self.settings_cursor,
                    locale,
                    self.settings.theme,
                    &theme,
                    self.settings.graphics_mode,
                    self.settings.anim_speed,
                    self.settings.controls.prompt_style,
                    self.settings.controls.swap_confirm_cancel,
                    self.connected_gamepad.as_deref(),
                    &self.data,
                    &self.sprites,
                    &glyphs,
                );
                self.hit_map.settings_rows = out.row_rects;
                self.hit_map.footer_buttons = out.footer_buttons;
            }
            ScreenMode::Gallery => {
                let hits = render_gallery(
                    frame,
                    area,
                    &self.gallery,
                    &self.data,
                    &self.sprites,
                    locale,
                    &theme,
                    &glyphs,
                    self.settings.graphics_mode,
                );
                self.hit_map.gallery_tabs = hits.tab_rects;
                self.hit_map.gallery_items = hits.list_rects;
            }
            ScreenMode::WorldTour => {
                let pulse_on = (self.pulse_clock_ms / 450).is_multiple_of(2);
                let out = render_world_tour(
                    frame,
                    area,
                    &self.world_tour,
                    &self.career,
                    &self.data,
                    &self.sprites,
                    locale,
                    &theme,
                    &glyphs,
                    self.settings.graphics_mode,
                    pulse_on,
                );
                self.hit_map.world_map_pins = out.map_pins;
                self.hit_map.world_map_labels = out.map_labels;
                self.hit_map.world_regions = out.region_rects;
                self.hit_map.world_subloc_tabs = out.subloc_tabs;
                self.hit_map.world_npcs = out.npc_rects;
                self.hit_map.footer_buttons = out.footer_buttons;
            }
            ScreenMode::DeckSelect => {
                if let Some(deck) = &self.deck_select {
                    let out = render_deck_select(
                        frame,
                        area,
                        deck,
                        &self.career,
                        &self.data,
                        &self.sprites,
                        locale,
                        &theme,
                        &glyphs,
                        self.settings.graphics_mode,
                    );
                    self.hit_map.deck_list = out.list_rects;
                    self.hit_map.deck_selected_slots = out.selected_slots;
                    self.hit_map.footer_buttons = out.footer_buttons;
                }
            }
            ScreenMode::TrenoTournament => {
                let out = render_treno_tournament(
                    frame,
                    area,
                    &self.career,
                    &self.data,
                    &self.sprites,
                    locale,
                    &theme,
                    &glyphs,
                    self.settings.graphics_mode,
                );
                self.hit_map.footer_buttons = out.footer_buttons;
            }
            ScreenMode::Binder => {
                let out = render_binder(
                    frame,
                    area,
                    &self.binder,
                    &self.career,
                    &self.data,
                    &self.sprites,
                    locale,
                    &theme,
                    &glyphs,
                    self.settings.graphics_mode,
                );
                self.hit_map.binder_grid = out.grid_cells;
                self.hit_map.footer_buttons = out.footer_buttons;
            }
            ScreenMode::DiscardOverflow => {
                if let Some(pending) = &self.pending_discard {
                    let out = render_discard_overflow(
                        frame,
                        area,
                        pending,
                        &self.data,
                        &self.sprites,
                        locale,
                        &theme,
                        &glyphs,
                        self.settings.graphics_mode,
                    );
                    self.hit_map.discard_list = out.list_rects;
                    self.hit_map.footer_buttons = out.footer_buttons;
                }
            }
            ScreenMode::Puzzles => {
                let out = render_puzzles_lobby(
                    frame,
                    area,
                    &self.puzzles_ui,
                    &self.progress,
                    &self.data,
                    locale,
                    &theme,
                    &glyphs,
                );
                self.hit_map.puzzles_list = out.list_rects;
                self.hit_map.footer_buttons = out.footer_buttons;
            }
            ScreenMode::TutorialMenu => {
                let out = render_tutorial_menu(
                    frame,
                    area,
                    &self.tutorial_ui,
                    &self.progress,
                    &self.data,
                    locale,
                    &theme,
                    &glyphs,
                );
                self.hit_map.tutorial_list = out.list_rects;
                self.hit_map.footer_buttons = out.footer_buttons;
            }
            ScreenMode::DailyChallenge => {
                let out = render_daily_hub(
                    frame,
                    area,
                    &self.daily_ui,
                    &self.progress,
                    &self.data,
                    locale,
                    &theme,
                    &glyphs,
                );
                self.hit_map.footer_buttons = out.footer_buttons;
            }
            ScreenMode::Workshop => {
                let out = render_workshop(
                    frame,
                    area,
                    &self.workshop_ui,
                    &self.progress,
                    &self.data,
                    &self.sprites,
                    locale,
                    &theme,
                    &glyphs,
                    self.settings.graphics_mode,
                );
                self.hit_map.workshop_board = out.board_cells;
                self.hit_map.workshop_hands = out.hand_rows;
                self.hit_map.footer_buttons = out.footer_buttons;
            }
            ScreenMode::Achievements => {
                let out = render_achievements_wall(
                    frame,
                    area,
                    &self.achievements_ui,
                    &self.progress,
                    &self.career,
                    &self.data,
                    locale,
                    &theme,
                    &glyphs,
                );
                self.hit_map.achievements_list = out.list_rects;
                self.hit_map.footer_buttons = out.footer_buttons;
            }
            ScreenMode::Replays => {
                let out = render_replays_screen(
                    frame,
                    area,
                    &self.replays_ui,
                    &self.data,
                    &self.sprites,
                    locale,
                    &theme,
                    &glyphs,
                    self.settings.graphics_mode,
                );
                self.hit_map.replay_list = out.list_rects;
                self.hit_map.replay_timeline = out.timeline_rects;
                self.hit_map.footer_buttons = out.footer_buttons;
            }
            ScreenMode::Tabletop => {
                if let Some(session) = &self.session {
                    let hide_hand = matches!(self.modal, Some(ActiveModal::Local2PCurtain { .. }));
                    let hits = render_tabletop(
                        frame,
                        area,
                        session,
                        &self.data,
                        &self.sprites,
                        locale,
                        self.settings.theme,
                        &theme,
                        &glyphs,
                        self.settings.graphics_mode,
                        hide_hand,
                    );
                    self.hit_map.board_cells = hits.board_cells;
                    self.hit_map.hand_slots = hits.hand_slots;
                    self.hit_map.footer_buttons = hits.footer_buttons;
                    self.hit_map.prize_options = hits.prize_options;
                    self.hit_map.prize_buttons = hits.prize_buttons;
                }
            }
        }

        if let Some(modal) = &self.modal {
            self.hit_map.modal_buttons = render_modal(frame, area, modal, locale, &theme, &glyphs);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn make_test_app() -> App {
        let data = Data::load(None).expect("data");
        let sprites = Sprites::load(None, false).expect("sprites");
        let tmp = PathBuf::from(format!("target/test_save_{}", timestamp() & 0xFFFF_FFFF));
        let storage = Storage::new(tmp);
        App::new(
            data,
            sprites,
            storage,
            SettingsRecord::default(),
            None,
            false,
        )
    }

    #[test]
    fn play_hub_switches_three_categories_and_quick_setup_launches_in_one_confirm() {
        let mut app = make_test_app();
        app.screen = ScreenMode::PlayHub;
        assert_eq!(app.hub_category, HubCategory::CareerWorld);

        app.handle_hub_action(InputAction::MoveRight);
        assert_eq!(app.hub_category, HubCategory::FreeChallenges);
        app.handle_hub_action(InputAction::MoveRight);
        assert_eq!(app.hub_category, HubCategory::ToolsStudy);
        app.handle_hub_action(InputAction::MoveRight);
        assert_eq!(app.hub_category, HubCategory::CareerWorld);

        // Quick Setup launches on a SINGLE Confirm from cursor 0!
        app.screen = ScreenMode::QuickSetup;
        app.quick_setup.cursor = 0;
        app.quick_setup.opponent = OpponentKind::Local2P;
        app.handle_setup_action(InputAction::Confirm);
        assert_eq!(app.screen, ScreenMode::Tabletop);
        let sess = app.session.as_ref().expect("match started");
        assert!(
            sess.state.symmetric_target_selection(),
            "Local 2P must enable symmetric target selection"
        );
    }

    #[test]
    fn deck_tactical_radar_computes_8way_arrows_and_averages() {
        use crate::app::career::DeckTacticalRadar;
        use tmt_core::{Arrows, CardInstance, CardType};

        let cards = [
            CardInstance {
                species_id: 0,
                arrows: Arrows(0b0000_0111), // N, NE, E
                atk: 0x30,
                pdef: 0x20,
                mdef: 0x10,
                card_type: CardType::P,
            },
            CardInstance {
                species_id: 1,
                arrows: Arrows(0b1111_1000), // SE, S, SW, W, NW
                atk: 0x50,
                pdef: 0x40,
                mdef: 0x30,
                card_type: CardType::X,
            },
        ];
        let radar = DeckTacticalRadar::compute(&cards);
        assert_eq!(radar.uncovered_dirs, 0);
        assert!(radar.arrow_counts.iter().all(|&c| c == 1));
        assert_eq!(radar.type_counts, [1, 0, 1, 0]);
        assert_eq!(radar.avg_atk, 0x40);
        assert_eq!(radar.avg_pdef, 0x30);
        assert_eq!(radar.avg_mdef, 0x20);
    }

    #[test]
    fn all_16_official_puzzles_and_5_tutorials_load_start_and_progress() {
        let mut app = make_test_app();
        assert_eq!(app.data.puzzles.puzzles.len(), 16);
        for i in 0..16 {
            app.start_official_puzzle(i);
            assert_eq!(app.screen, ScreenMode::Tabletop);
            assert!(app.session.as_ref().unwrap().is_puzzle());
        }

        assert_eq!(app.data.tutorials.lessons.len(), 5);
        for lesson in TutorialLesson::ALL {
            app.start_tutorial_lesson(lesson);
            assert_eq!(app.screen, ScreenMode::Tabletop);
            let sess = app.session.as_mut().unwrap();
            assert!(sess.is_tutorial());
            // Step through the first expected action cleanly
            let expected = match &sess.mode {
                TabletopMode::Tutorial(t) => t.session.expected_action(),
                _ => None,
            }
            .expect("expected tutorial move");
            sess.apply_action(
                expected,
                &app.data,
                crate::input::AnimSpeed::Instant,
                crate::data::Locale::ZhHans,
            );
        }
    }

    #[test]
    fn daily_challenge_and_achievements_trigger_and_persist() {
        use crate::app::daily::{current_daily_streak, record_daily_score, shift_daily_date};
        use tmt_core::{AchievementId, DailyDate, DailyScore};

        let mut app = make_test_app();
        let d0 = DailyDate::new(2026, 7, 7).unwrap();
        let d1 = shift_daily_date(d0, 1);
        assert_eq!(d1, DailyDate::new(2026, 7, 8).unwrap());

        app.daily_ui.selected_date = d0;
        app.start_daily_challenge();
        assert_eq!(app.screen, ScreenMode::Tabletop);
        assert!(matches!(
            app.session.as_ref().unwrap().mode,
            TabletopMode::Daily(_)
        ));

        record_daily_score(
            &mut app.progress,
            d0,
            &DailyScore {
                points: 7,
                opponent_points: 3,
                outcome: MatchOutcome::PrizePick {
                    winner: Owner::Player,
                    score: [7, 3],
                    eligible_positions: vec![0],
                },
            },
        );
        assert_eq!(current_daily_streak(&app.progress, d0), 1);

        // Save and reload progress atomically
        app.save_progress();
        let (reloaded, warn) = app.storage.load_progress();
        assert!(warn.is_none());
        assert_eq!(reloaded.daily_records.len(), 1);
        assert!(
            !reloaded
                .achievements
                .is_unlocked(AchievementId::TheCollector)
        );
        let _ = std::fs::remove_dir_all(&app.storage.root);
    }

    #[test]
    fn workshop_code_roundtrip_and_async_verify_job_work() {
        use crate::tmi_client::WorkshopVerifyJob;

        let app = make_test_app();
        let code = app.workshop_ui.draft.export_code().expect("export code");
        assert!(code.starts_with(tmt_core::WORKSHOP_CODE_PREFIX));
        let imported = WorkshopDraft::import_code(&code).expect("import code");
        assert_eq!(imported.puzzle(), app.workshop_ui.draft.puzzle());

        // Async verify on puzzle #0 completes cleanly on worker thread
        let job = WorkshopVerifyJob::spawn(app.data.puzzles.puzzles[0].clone(), 10_000);
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let mut verified = None;
        while std::time::Instant::now() < deadline {
            if let Some(res) = job.try_poll() {
                verified = Some(res);
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let ver = verified
            .expect("verify job finished")
            .expect("puzzle 0 verifiable");
        assert!(ver.solvable);
        let _ = std::fs::remove_dir_all(&app.storage.root);
    }

    #[test]
    fn real_replay_record_storage_and_async_coach_scan_complete() {
        use crate::tmi_client::CoachScanJob;
        use tmt_core::{ReplayAction, ReplayMetadata, ReplayRecord, ReplayRecorder};

        let app = make_test_app();
        let mut rng = Mulberry32::new(123);
        let p1 = app.data.deal_quick_hand(30, &mut rng);
        let p2 = app.data.deal_quick_hand(30, &mut rng);
        let rec = ReplayRecord::new(
            124,
            [p1, p2],
            ReplayMetadata {
                label: "Unit Test Match".into(),
                opponent_id: None,
                date: Some("2026-07-07".into()),
            },
        );
        let mut recorder = ReplayRecorder::new(rec).unwrap();
        // Play 2 legal moves so Coach has real plies to analyze
        for _ in 0..2 {
            let act = recorder.state().legal_moves()[0];
            recorder.apply_action(ReplayAction::Move(act)).unwrap();
        }
        let record = recorder.into_record();
        let rel = app.storage.save_replay(&record).expect("save replay");
        let loaded = app.storage.load_all_replays();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].0, rel);
        assert_eq!(loaded[0].1, record);

        let mut job = CoachScanJob::spawn(record, app.data.cards.clone());
        let mut collected = Vec::new();
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while !job.finished && std::time::Instant::now() < deadline {
            collected.extend(job.drain_updates());
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(job.finished);
        assert_eq!(collected.len(), 2);
        assert!(!collected[0].multi_pv.is_empty());
        let _ = std::fs::remove_dir_all(&app.storage.root);
    }

    #[test]
    fn dmca_original_art_only_provides_all_fallbacks_and_world_map() {
        let data = Data::load(None).expect("data");
        let full = Sprites::load(None, false).expect("full sprites");
        assert!(
            full.len() >= 112,
            "expected 112 embedded sprites, got {}",
            full.len()
        );

        let orig = Sprites::load(None, true).expect("original-art-only sprites");
        assert_eq!(
            orig.len(),
            11,
            "expected 11 original-tmt sprites (10 UI + fallback map), got {}",
            orig.len()
        );
        for sp in &data.cards.cards {
            let resolved = orig
                .card_or_fallback(sp.id, &sp.sprite_key)
                .unwrap_or_else(|| panic!("species {} missing fallback sprite", sp.id));
            assert!(
                resolved.is_original(),
                "species {} resolved non-original sprite under --original-art-only",
                sp.id
            );
        }
        let map = orig
            .world_map()
            .expect("world_map() must resolve fallback map under --original-art-only");
        assert!(map.is_original());
    }

    #[test]
    fn all_16_screens_render_across_5_breakpoints_and_both_art_modes_with_zero_panics_or_stubs() {
        use crate::app::career::PendingDiscard;
        use crate::widgets::BANNED_SYMBOLS;
        use ratatui::{Terminal, backend::TestBackend};
        use tmt_core::{
            Arrows, CardInstance, CardType, INVENTORY_CAP, MatchSettlement, ReplayAction,
            ReplayMetadata, ReplayRecord, ReplayRecorder,
        };

        let breakpoints = [
            (70u16, 20u16),
            (80u16, 24u16),
            (96u16, 28u16),
            (120u16, 40u16),
            (160u16, 48u16),
        ];

        for original_art_only in [false, true] {
            let data = Data::load(None).expect("data");
            let sprites = Sprites::load(None, original_art_only).expect("sprites");
            let tmp = PathBuf::from(format!(
                "target/test_matrix_{}_{}",
                u8::from(original_art_only),
                timestamp() & 0xFFFF_FFFF
            ));
            let storage = Storage::new(tmp);
            let mut app = App::new(
                data,
                sprites,
                storage,
                SettingsRecord::default(),
                None,
                false,
            );

            // Seed one real replay so Replay Archive & Coach Viewer are both exercised!
            let mut rng = Mulberry32::new(505);
            let p1 = app.data.deal_quick_hand(25, &mut rng);
            let p2 = app.data.deal_quick_hand(25, &mut rng);
            let rec = ReplayRecord::new(
                506,
                [p1, p2],
                ReplayMetadata {
                    label: "Matrix Replay".into(),
                    opponent_id: None,
                    date: Some("2026-12-20".into()),
                },
            );
            let mut recorder = ReplayRecorder::new(rec).unwrap();
            let act = recorder.state().legal_moves()[0];
            recorder.apply_action(ReplayAction::Move(act)).unwrap();
            let _ = app.storage.save_replay(&recorder.into_record());
            app.reload_replays();

            // Prepare a real PendingDiscard fixture (100 cards + 1 prize)
            let mut overflow_career = CareerProfile::new_career(&app.data, 999);
            let extra: Vec<CardInstance> = (0..(INVENTORY_CAP - 5))
                .map(|i| app.data.roll_card((i % 50) as u8, &mut rng))
                .collect();
            overflow_career.inventory.acquire(&extra, &[]).unwrap();
            let strong: [CardInstance; 5] = std::array::from_fn(|i| CardInstance {
                species_id: i as u8,
                arrows: Arrows(0xFF),
                atk: 250,
                pdef: 250,
                mdef: 250,
                card_type: CardType::A,
            });
            let weak: [CardInstance; 5] = std::array::from_fn(|i| CardInstance {
                species_id: 50 + i as u8,
                arrows: Arrows(0),
                atk: 1,
                pdef: 1,
                mdef: 1,
                card_type: CardType::P,
            });
            let mut m =
                tmt_core::MatchState::with_layout(7, [strong, weak], &[], Owner::Player).unwrap();
            for _ in 0..10 {
                let mv = m.legal_moves()[0];
                m.apply_action(mv).unwrap();
            }
            let prize_pick = match m.phase() {
                MatchPhase::Finished(MatchOutcome::PrizePick {
                    eligible_positions, ..
                }) => eligible_positions.first().copied(),
                _ => None,
            };
            let settle =
                MatchSettlement::new(&m, prize_pick, &app.data.cards.cards, &mut rng).unwrap();
            let pending_fixture = PendingDiscard::build(
                &overflow_career.inventory,
                [0, 1, 2, 3, 4],
                settle,
                CareerMatchContext {
                    npc_id: "alleyway_jack".into(),
                    npc_name: "Alleyway Jack".into(),
                    region_idx: 0,
                    played_indices: [0, 1, 2, 3, 4],
                    tournament_round: None,
                },
            )
            .unwrap();

            let check_buffer =
                |buf: &ratatui::buffer::Buffer, hit_map: &UiHitMap, w: u16, h: u16, label: &str| {
                    let mut row_text = String::new();
                    for cell in buf.content() {
                        let sym = cell.symbol();
                        row_text.push_str(sym);
                        assert_ne!(sym, "🔒", "emoji lock must never render on {label}");
                        for ch in sym.chars() {
                            assert!(
                                (ch as u32) < 0x1F300,
                                "wide emoji U+{:X} rendered on {label}",
                                ch as u32
                            );
                        }
                        for banned in BANNED_SYMBOLS {
                            assert!(
                                !sym.contains(banned),
                                "banned symbol {banned} rendered on {label}"
                            );
                        }
                    }
                    assert!(
                        !row_text.contains("[R2B]"),
                        "stale [R2B] placeholder found on {label}"
                    );
                    for btn in &hit_map.footer_buttons {
                        assert!(
                            btn.x + btn.width <= w && btn.y + btn.height <= h,
                            "footer button {btn:?} out of bounds {w}x{h} on {label}"
                        );
                    }
                };

            let base_screens = [
                ScreenMode::Title,
                ScreenMode::PlayHub,
                ScreenMode::QuickSetup,
                ScreenMode::Settings,
                ScreenMode::WorldTour,
                ScreenMode::TrenoTournament,
                ScreenMode::Binder,
                ScreenMode::Puzzles,
                ScreenMode::TutorialMenu,
                ScreenMode::DailyChallenge,
                ScreenMode::Workshop,
                ScreenMode::Achievements,
                ScreenMode::Replays,
            ];

            for (w, h) in breakpoints {
                let backend = TestBackend::new(w, h);
                let mut terminal = Terminal::new(backend).unwrap();
                let tag = if original_art_only { "orig" } else { "full" };

                for screen in base_screens {
                    app.screen = screen;
                    app.modal = None;
                    terminal.draw(|f| app.render(f)).unwrap();
                    check_buffer(
                        terminal.backend().buffer(),
                        &app.hit_map,
                        w,
                        h,
                        &format!("{screen:?}@{w}x{h}[{tag}]"),
                    );
                }

                // All 3 Play Hub categories
                app.screen = ScreenMode::PlayHub;
                for cat in HubCategory::ALL {
                    app.hub_category = cat;
                    terminal.draw(|f| app.render(f)).unwrap();
                    check_buffer(
                        terminal.backend().buffer(),
                        &app.hit_map,
                        w,
                        h,
                        &format!("PlayHub-{cat:?}@{w}x{h}[{tag}]"),
                    );
                }

                // All 3 Gallery tabs (Cards, 10 UI Sprites, World Map / Fallback)
                app.screen = ScreenMode::Gallery;
                for tab in GalleryTab::ALL {
                    app.gallery.tab = tab;
                    terminal.draw(|f| app.render(f)).unwrap();
                    check_buffer(
                        terminal.backend().buffer(),
                        &app.hit_map,
                        w,
                        h,
                        &format!("Gallery-{tab:?}@{w}x{h}[{tag}]"),
                    );
                }

                // 3-Column Deck Select
                app.open_deck_select("alleyway_jack".into(), "Alleyway Jack".into(), 0, None);
                terminal.draw(|f| app.render(f)).unwrap();
                check_buffer(
                    terminal.backend().buffer(),
                    &app.hit_map,
                    w,
                    h,
                    &format!("DeckSelect@{w}x{h}[{tag}]"),
                );

                // Binder Collector Hall
                app.screen = ScreenMode::Binder;
                app.binder.show_collector_hall = true;
                terminal.draw(|f| app.render(f)).unwrap();
                check_buffer(
                    terminal.backend().buffer(),
                    &app.hit_map,
                    w,
                    h,
                    &format!("CollectorHall@{w}x{h}[{tag}]"),
                );
                app.binder.show_collector_hall = false;

                // Discard Overflow
                app.pending_discard = Some(pending_fixture.clone());
                app.screen = ScreenMode::DiscardOverflow;
                terminal.draw(|f| app.render(f)).unwrap();
                check_buffer(
                    terminal.backend().buffer(),
                    &app.hit_map,
                    w,
                    h,
                    &format!("DiscardOverflow@{w}x{h}[{tag}]"),
                );
                app.pending_discard = None;

                // Replays Coach Viewer
                app.screen = ScreenMode::Replays;
                app.open_selected_replay(false);
                terminal.draw(|f| app.render(f)).unwrap();
                check_buffer(
                    terminal.backend().buffer(),
                    &app.hit_map,
                    w,
                    h,
                    &format!("ReplayCoach@{w}x{h}[{tag}]"),
                );
                app.replays_ui.viewer = None;

                // Workshop Import Modal
                app.screen = ScreenMode::Workshop;
                app.modal = Some(ActiveModal::ImportWorkshopCode {
                    input: "TMT-PUZZLE-1:ABCD".into(),
                    error: Some("invalid".into()),
                });
                terminal.draw(|f| app.render(f)).unwrap();
                check_buffer(
                    terminal.backend().buffer(),
                    &app.hit_map,
                    w,
                    h,
                    &format!("WorkshopImportModal@{w}x{h}[{tag}]"),
                );
                app.modal = None;

                // Tabletop: Quick, Help Modal, Puzzle, Tutorial, Daily
                app.start_quick_match(OpponentKind::AiAdept, QuickPoolTier::Standard, Some(42));
                terminal.draw(|f| app.render(f)).unwrap();
                check_buffer(
                    terminal.backend().buffer(),
                    &app.hit_map,
                    w,
                    h,
                    &format!("Tabletop-Quick@{w}x{h}[{tag}]"),
                );
                app.modal = Some(ActiveModal::Help);
                terminal.draw(|f| app.render(f)).unwrap();
                check_buffer(
                    terminal.backend().buffer(),
                    &app.hit_map,
                    w,
                    h,
                    &format!("Tabletop-Help@{w}x{h}[{tag}]"),
                );
                app.modal = None;

                app.start_official_puzzle(0);
                terminal.draw(|f| app.render(f)).unwrap();
                check_buffer(
                    terminal.backend().buffer(),
                    &app.hit_map,
                    w,
                    h,
                    &format!("Tabletop-Puzzle@{w}x{h}[{tag}]"),
                );

                app.start_tutorial_lesson(TutorialLesson::ArrowCapture);
                terminal.draw(|f| app.render(f)).unwrap();
                check_buffer(
                    terminal.backend().buffer(),
                    &app.hit_map,
                    w,
                    h,
                    &format!("Tabletop-Tutorial@{w}x{h}[{tag}]"),
                );

                app.start_daily_challenge();
                terminal.draw(|f| app.render(f)).unwrap();
                check_buffer(
                    terminal.backend().buffer(),
                    &app.hit_map,
                    w,
                    h,
                    &format!("Tabletop-Daily@{w}x{h}[{tag}]"),
                );
            }

            let _ = std::fs::remove_dir_all(&app.storage.root);
        }
    }
}
