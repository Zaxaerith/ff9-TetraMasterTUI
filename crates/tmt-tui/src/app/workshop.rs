// SPDX-License-Identifier: GPL-3.0-only
//! 3-Column Puzzle Workshop Editor, Async Exact Solver & OSC 52 Share Codes (`app/workshop.rs`):
//! - Powered directly by `tmt_core::WorkshopDraft` & background `WorkshopVerifyJob`
//! - Left (~34%): Interactive 4×4 board editor (place/return cards, flip owner, toggle blocked stones)
//! - Center (~32%): Both sides' 5-card hand slots + Goal / First Mover / Seed / Saved Drafts
//! - Right (~34%): Selected card HD preview & stat/arrow editor + live Verification Results panel
//! - Actions: `[V]` Async Verify, `[F5]` Playtest, `[E]` Export & OSC 52 Copy, `[I]` Import Code, `[S]` Save Draft

use crate::data::{Data, Locale, pick4};
use crate::input::PromptGlyphs;
use crate::renderer::halfblock::{CardBackdrop, GraphicsMode};
use crate::renderer::sprite_loader::Sprites;
use crate::storage::ProgressRecord;
use crate::theme::ThemePalette;
use crate::tmi_client::WorkshopVerifyJob;
use crate::widgets::button_bar::{ButtonOrientation, ButtonSpec, HitRect, render_button_bar};
use crate::widgets::card_detail::render_showcase_card;
use crate::widgets::world_map::format_arrows_inline;
use crate::widgets::{
    draw_row_with_right_badge, draw_text_clipped, render_ff9_panel, render_royal_panel,
    wrap_text_width,
};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
};
use tmt_core::{
    Arrows, CardInstance, CardOrigin, CardType, Direction, HAND_SIZE, MoveAction, Owner,
    PuzzleGoal, PuzzleVerification, WorkshopDraft,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WorkshopPane {
    #[default]
    Board,
    Hands,
    CardEditor,
    Settings,
}

impl WorkshopPane {
    pub const fn next(self) -> Self {
        match self {
            Self::Board => Self::Hands,
            Self::Hands => Self::CardEditor,
            Self::CardEditor => Self::Settings,
            Self::Settings => Self::Board,
        }
    }

    pub const fn prev(self) -> Self {
        match self {
            Self::Board => Self::Settings,
            Self::Hands => Self::Board,
            Self::CardEditor => Self::Hands,
            Self::Settings => Self::CardEditor,
        }
    }
}

pub struct WorkshopUi {
    pub draft: WorkshopDraft,
    pub pane: WorkshopPane,
    pub board_cursor: u8,
    pub hand_cursor: usize,  // 0..10 (0..5 Player, 5..10 Opponent)
    pub editor_row: usize,   // 0: Species, 1: Type, 2: ATK, 3: PDEF, 4: MDEF, 5: Arrows
    pub settings_row: usize, // 0: Goal, 1: First, 2: Seed, 3: Draft slot
    pub draft_slot: usize,
    pub verify_job: Option<WorkshopVerifyJob>,
    pub last_verify: Option<Result<PuzzleVerification, String>>,
    pub status_msg: Option<String>,
}

impl WorkshopUi {
    pub fn new(data: &Data, progress: &ProgressRecord) -> Self {
        let initial_puzzle = progress
            .workshop_drafts
            .first()
            .cloned()
            .or_else(|| data.puzzles.puzzles.first().cloned())
            .expect("at least one official puzzle template");
        Self {
            draft: WorkshopDraft::new(initial_puzzle),
            pane: WorkshopPane::Board,
            board_cursor: 5,
            hand_cursor: 0,
            editor_row: 0,
            settings_row: 0,
            draft_slot: 0,
            verify_job: None,
            last_verify: None,
            status_msg: None,
        }
    }

    pub fn selected_origin(&self) -> CardOrigin {
        if self.hand_cursor < HAND_SIZE {
            CardOrigin {
                owner: Owner::Player,
                hand_slot: self.hand_cursor as u8,
            }
        } else {
            CardOrigin {
                owner: Owner::Opponent,
                hand_slot: (self.hand_cursor - HAND_SIZE) as u8,
            }
        }
    }

    pub fn card_for_origin(&self, origin: CardOrigin) -> Option<CardInstance> {
        let pos = &self.draft.puzzle().position;
        if let Some(p) = pos.placed.iter().find(|p| p.origin == origin) {
            return Some(p.card);
        }
        pos.hands[origin.owner.index()][usize::from(origin.hand_slot)]
    }

    pub fn placed_pos_for_origin(&self, origin: CardOrigin) -> Option<u8> {
        self.draft
            .puzzle()
            .position
            .placed
            .iter()
            .find(|p| p.origin == origin)
            .map(|p| p.pos)
    }

    pub fn invalidate_verification(&mut self) {
        self.verify_job = None;
        self.last_verify = None;
    }

    pub fn start_verify(&mut self) {
        let puzzle = self.draft.puzzle().clone();
        self.last_verify = None;
        self.verify_job = Some(WorkshopVerifyJob::spawn(puzzle, 25_000));
    }

    pub fn poll_verify(&mut self) {
        if let Some(job) = &self.verify_job
            && let Some(res) = job.try_poll()
        {
            self.last_verify = Some(res);
            self.verify_job = None;
        }
    }

    pub fn toggle_block_at_cursor(&mut self) {
        let pos = self.board_cursor;
        let is_blocked = self.draft.puzzle().position.blocked.contains(&pos);
        match self.draft.set_blocked(pos, !is_blocked) {
            Ok(()) => {
                self.invalidate_verification();
                self.status_msg = None;
            }
            Err(e) => self.status_msg = Some(e.to_string()),
        }
    }

    pub fn toggle_place_or_flip_at_cursor(&mut self) {
        let pos = self.board_cursor;
        let existing = self
            .draft
            .puzzle()
            .position
            .placed
            .iter()
            .find(|p| p.pos == pos)
            .copied();
        if let Some(placed) = existing {
            // Flip current board controller Blue <-> Red
            match self
                .draft
                .place_card(placed.origin, pos, placed.owner.flip())
            {
                Ok(()) => {
                    self.invalidate_verification();
                    self.status_msg = None;
                }
                Err(e) => self.status_msg = Some(e.to_string()),
            }
        } else {
            let origin = self.selected_origin();
            match self.draft.place_card(origin, pos, origin.owner) {
                Ok(()) => {
                    self.invalidate_verification();
                    self.status_msg = None;
                }
                Err(e) => self.status_msg = Some(e.to_string()),
            }
        }
    }

    pub fn return_card_at_cursor(&mut self) {
        let origin = if self.pane == WorkshopPane::Board {
            self.draft
                .puzzle()
                .position
                .placed
                .iter()
                .find(|p| p.pos == self.board_cursor)
                .map(|p| p.origin)
        } else {
            Some(self.selected_origin())
        };
        if let Some(orig) = origin {
            match self.draft.return_card(orig) {
                Ok(()) => {
                    self.invalidate_verification();
                    self.status_msg = None;
                }
                Err(e) => self.status_msg = Some(e.to_string()),
            }
        }
    }

    pub fn toggle_arrow_bit(&mut self, dir_idx: usize) {
        const DIRS: [Direction; 8] = [
            Direction::NW,
            Direction::N,
            Direction::NE,
            Direction::W,
            Direction::E,
            Direction::SW,
            Direction::S,
            Direction::SE,
        ];
        let Some(&dir) = DIRS.get(dir_idx) else {
            return;
        };
        let origin = self.selected_origin();
        if let Some(mut card) = self.card_for_origin(origin) {
            let mask = 1u8 << (dir as u8);
            card.arrows = Arrows(card.arrows.0 ^ mask);
            if self.draft.set_card(origin, card).is_ok() {
                self.invalidate_verification();
            }
        }
    }

    pub fn adjust_editor_field(&mut self, delta: i32, data: &Data) {
        let origin = self.selected_origin();
        let Some(mut card) = self.card_for_origin(origin) else {
            return;
        };
        match self.editor_row {
            0 => {
                card.species_id = (i32::from(card.species_id) + delta).rem_euclid(100) as u8;
                if let Some(sp) = data.cards.get(card.species_id) {
                    card = sp.instantiate(card.arrows);
                }
            }
            1 => {
                let types = [CardType::P, CardType::M, CardType::X, CardType::A];
                let idx = types.iter().position(|&t| t == card.card_type).unwrap_or(0);
                card.card_type = types[(idx as i32 + delta).rem_euclid(4) as usize];
            }
            2 => {
                card.atk = (i32::from(card.atk) + delta * 16).clamp(0, 255) as u8;
            }
            3 => {
                card.pdef = (i32::from(card.pdef) + delta * 16).clamp(0, 255) as u8;
            }
            4 => {
                card.mdef = (i32::from(card.mdef) + delta * 16).clamp(0, 255) as u8;
            }
            5 => {
                card.arrows = Arrows(card.arrows.0.wrapping_add(delta as u8));
            }
            _ => {}
        }
        if self.draft.set_card(origin, card).is_ok() {
            self.invalidate_verification();
        }
    }

    pub fn adjust_setting_field(&mut self, delta: i32, progress: &ProgressRecord) {
        match self.settings_row {
            0 => {
                let next = match self.draft.puzzle().goal {
                    PuzzleGoal::WinWithin { moves } => {
                        if delta > 0 {
                            if moves < 5 {
                                PuzzleGoal::WinWithin { moves: moves + 1 }
                            } else {
                                PuzzleGoal::WinRate {
                                    min_basis_points: 7500,
                                }
                            }
                        } else if moves > 1 {
                            PuzzleGoal::WinWithin { moves: moves - 1 }
                        } else {
                            PuzzleGoal::WinRate {
                                min_basis_points: 9000,
                            }
                        }
                    }
                    PuzzleGoal::WinRate { min_basis_points } => {
                        if delta > 0 {
                            if min_basis_points < 9500 {
                                PuzzleGoal::WinRate {
                                    min_basis_points: min_basis_points + 500,
                                }
                            } else {
                                PuzzleGoal::WinWithin { moves: 1 }
                            }
                        } else if min_basis_points > 5000 {
                            PuzzleGoal::WinRate {
                                min_basis_points: min_basis_points - 500,
                            }
                        } else {
                            PuzzleGoal::WinWithin { moves: 5 }
                        }
                    }
                };
                self.draft.set_goal(next);
                self.invalidate_verification();
            }
            1 => {
                let next = self.draft.puzzle().position.first.flip();
                self.draft.set_first(next);
                self.invalidate_verification();
            }
            2 => {
                let seed = self.draft.puzzle().position.seed.wrapping_add(delta as u32);
                self.draft.set_seed(seed);
                self.invalidate_verification();
            }
            3 if !progress.workshop_drafts.is_empty() => {
                let len = progress.workshop_drafts.len() as i32;
                self.draft_slot = (self.draft_slot as i32 + delta).rem_euclid(len) as usize;
                self.draft = WorkshopDraft::new(progress.workshop_drafts[self.draft_slot].clone());
                self.invalidate_verification();
            }
            _ => {}
        }
    }
}

pub fn format_action_brief(action: MoveAction) -> String {
    match action {
        MoveAction::PlaceCard { hand_slot, pos } => {
            let coord = format!("{}{}", (b'A' + (pos % 4)) as char, (pos / 4) + 1);
            format!("#{} -> {coord}", hand_slot + 1)
        }
        MoveAction::SelectBattleTarget { defender_pos } => {
            let coord = format!(
                "{}{}",
                (b'A' + (defender_pos % 4)) as char,
                (defender_pos / 4) + 1
            );
            format!("Target {coord}")
        }
    }
}

pub struct WorkshopRenderOut {
    pub board_cells: [HitRect; 16],
    pub hand_rows: [HitRect; 10],
    pub footer_buttons: Vec<HitRect>,
}

#[allow(clippy::too_many_arguments)]
pub fn render_workshop(
    frame: &mut Frame,
    area: Rect,
    ui: &WorkshopUi,
    progress: &ProgressRecord,
    data: &Data,
    sprites: &Sprites,
    locale: Locale,
    theme: &ThemePalette,
    glyphs: &PromptGlyphs,
    graphics_mode: GraphicsMode,
) -> WorkshopRenderOut {
    {
        let buf = frame.buffer_mut();
        for y in area.y..(area.y + area.height) {
            for x in area.x..(area.x + area.width) {
                buf[(x, y)]
                    .set_symbol(" ")
                    .set_style(Style::default().bg(theme.bg));
            }
        }
    }

    let header_h = 3u16;
    let footer_h = 3u16;
    let body_h = area.height.saturating_sub(header_h + footer_h);
    let header = Rect::new(area.x, area.y, area.width, header_h);
    let body = Rect::new(area.x, area.y + header_h, area.width, body_h);
    let footer = Rect::new(area.x, area.y + header_h + body_h, area.width, footer_h);

    let left_w = (body.width * 34 / 100).max(26).min(body.width);
    let mid_w = (body.width * 33 / 100)
        .max(24)
        .min(body.width.saturating_sub(left_w));
    let right_w = body.width.saturating_sub(left_w + mid_w);
    let left_rect = Rect::new(body.x, body.y, left_w, body.height);
    let mid_rect = Rect::new(body.x + left_w, body.y, mid_w, body.height);
    let right_rect = Rect::new(body.x + left_w + mid_w, body.y, right_w, body.height);

    let mut board_cells = [Rect::default(); 16];
    let mut hand_rows = [Rect::default(); 10];
    let puzzle = ui.draft.puzzle();

    {
        let buf = frame.buffer_mut();

        // 1. Top 3-Row Royal Header
        let hi = render_royal_panel(
            buf,
            header,
            Some(&format!(
                "{} · [Tab] {}",
                data.text(locale, "workshop.title"),
                pick4(
                    locale,
                    "切换面板 (棋盘 / 手牌 / 卡牌编辑 / 规则)",
                    "切換面板 (棋盤 / 手牌 / 卡牌編輯 / 規則)",
                    "Switch Pane (Board / Hands / Card / Rules)",
                    "パネル切替 (盤面 / 手札 / カード / 設定)"
                )
            )),
            theme.panel_bg,
            theme.border_focus,
            theme,
        );
        let verify_badge = if let Some(job) = &ui.verify_job {
            format!(
                "... {} ({}ms)",
                data.text(locale, "workshop.verifying"),
                job.elapsed_ms()
            )
        } else if let Some(Ok(v)) = &ui.last_verify {
            if v.solvable {
                format!(
                    "★ {} ({:.0}%)",
                    data.text(locale, "workshop.solvable"),
                    v.win_probability * 100.0
                )
            } else {
                format!("× {}", data.text(locale, "workshop.unsolvable"))
            }
        } else if let Some(Err(e)) = &ui.last_verify {
            format!("! {e}")
        } else {
            pick4(
                locale,
                "待验题 ([V])",
                "待驗題 ([V])",
                "Unverified ([V])",
                "未検証 ([V])",
            )
            .to_string()
        };
        let head_line = format!(
            " ID: {}  │  {}: {}/6  │  {}: {}  │  {verify_badge}",
            puzzle.id,
            data.text(locale, "ui.blocked_cells"),
            puzzle.position.blocked.len(),
            pick4(locale, "本地草稿", "本地草稿", "Drafts", "保存済"),
            progress.workshop_drafts.len(),
        );
        draw_text_clipped(
            buf,
            hi,
            hi.x,
            hi.y,
            &head_line,
            Style::default()
                .fg(theme.arrow_gold)
                .bg(theme.panel_bg)
                .add_modifier(Modifier::BOLD),
        );

        // 2. Left Column: Interactive 4×4 Board Editor
        let li = render_ff9_panel(
            buf,
            left_rect,
            Some(&format!(
                "4×4 {}  ([Enter]{} [B]{} [X]{})",
                data.text(locale, "ui.board"),
                pick4(locale, "放/翻", "放/翻", "Put/Flip", "置/反"),
                pick4(locale, "石墩", "石墩", "Block", "石柱"),
                pick4(locale, "收回", "收回", "Ret", "戻"),
            )),
            ui.pane == WorkshopPane::Board,
            theme,
        );
        let cw = (li.width / 4).max(6);
        let ch = ((li.height.saturating_sub(3)) / 4).clamp(2, 5);
        let sx = li.x + li.width.saturating_sub(cw * 4) / 2;
        let sy = li.y;

        for pos in 0..16u8 {
            let r = u16::from(pos / 4);
            let c = u16::from(pos % 4);
            let rect = Rect::new(sx + c * cw, sy + r * ch, cw, ch);
            board_cells[pos as usize] = rect;
            let is_cur = ui.pane == WorkshopPane::Board && ui.board_cursor == pos;
            let is_blocked = puzzle.position.blocked.contains(&pos);
            let placed = puzzle.position.placed.iter().find(|p| p.pos == pos);

            let (bg, fg, line0, line1) = if is_blocked {
                (
                    if is_cur {
                        theme.select_bg
                    } else {
                        theme.panel_bg_alt
                    },
                    theme.text_dim,
                    "#####".to_string(),
                    pick4(locale, "石墩", "石墩", "BLOCK", "石柱").to_string(),
                )
            } else if let Some(p) = placed {
                let is_blue = p.owner == Owner::Player;
                (
                    if is_cur {
                        theme.select_bg
                    } else if is_blue {
                        theme.blue_dark
                    } else {
                        theme.red_dark
                    },
                    if is_blue {
                        theme.blue_accent
                    } else {
                        theme.red_accent
                    },
                    format!(
                        "{}{}",
                        if is_blue { "■" } else { "◆" },
                        p.card.display_code()
                    ),
                    format_arrows_inline(p.card.arrows),
                )
            } else {
                let coord = format!("{}{}", (b'A' + (pos % 4)) as char, (pos / 4) + 1);
                (
                    if is_cur {
                        theme.select_bg
                    } else if (r + c).is_multiple_of(2) {
                        theme.board_bg
                    } else {
                        theme.board_bg_alt
                    },
                    if is_cur {
                        theme.select_fg
                    } else {
                        theme.text_dim
                    },
                    if is_cur { format!("[{coord}]") } else { coord },
                    String::new(),
                )
            };

            for ry in rect.y..(rect.y + rect.height) {
                for rx in rect.x..(rect.x + rect.width) {
                    buf[(rx, ry)]
                        .set_symbol(" ")
                        .set_style(Style::default().bg(bg));
                }
            }
            draw_text_clipped(
                buf,
                rect,
                rect.x + 1,
                rect.y,
                &line0,
                Style::default().fg(fg).bg(bg).add_modifier(Modifier::BOLD),
            );
            if rect.height >= 2 && !line1.is_empty() {
                draw_text_clipped(
                    buf,
                    rect,
                    rect.x + 1,
                    rect.y + 1,
                    &line1,
                    Style::default().fg(theme.arrow_gold).bg(bg),
                );
            }
        }

        if let Some(msg) = &ui.status_msg {
            let my = li.y + li.height.saturating_sub(1);
            draw_text_clipped(
                buf,
                li,
                li.x + 1,
                my,
                &format!("! {msg}"),
                Style::default()
                    .fg(theme.warn)
                    .bg(theme.panel_bg)
                    .add_modifier(Modifier::BOLD),
            );
        }

        // 3. Center Column: Upper 10 Card Origins (P1..5, O1..5) + Lower Rules/Settings
        let hands_h = 13u16.min(mid_rect.height.saturating_sub(6));
        let hands_rect = Rect::new(mid_rect.x, mid_rect.y, mid_rect.width, hands_h);
        let rules_rect = Rect::new(
            mid_rect.x,
            mid_rect.y + hands_h,
            mid_rect.width,
            mid_rect.height.saturating_sub(hands_h),
        );

        let hi_m = render_ff9_panel(
            buf,
            hands_rect,
            Some(pick4(
                locale,
                "双方 10 卡槽位 (■蓝1-5 / ◆红1-5)",
                "雙方 10 卡槽位 (■藍1-5 / ◆紅1-5)",
                "10 Card Slots (■P1-5 / ◆O1-5)",
                "両陣営 10 カード (■青1-5 / ◆赤1-5)",
            )),
            ui.pane == WorkshopPane::Hands,
            theme,
        );
        for (idx, row_slot) in hand_rows.iter_mut().enumerate() {
            let y = hi_m.y + idx as u16;
            if y >= hi_m.y + hi_m.height {
                break;
            }
            let r = Rect::new(hi_m.x, y, hi_m.width, 1);
            *row_slot = r;
            let origin = if idx < 5 {
                CardOrigin {
                    owner: Owner::Player,
                    hand_slot: idx as u8,
                }
            } else {
                CardOrigin {
                    owner: Owner::Opponent,
                    hand_slot: (idx - 5) as u8,
                }
            };
            let is_cur = ui.hand_cursor == idx;
            let bg = if is_cur {
                theme.select_bg
            } else if idx % 2 == 1 {
                theme.panel_bg_alt
            } else {
                theme.panel_bg
            };
            for rx in r.x..(r.x + r.width) {
                buf[(rx, y)]
                    .set_symbol(" ")
                    .set_style(Style::default().bg(bg));
            }
            let ptr = if is_cur { "☞" } else { " " };
            let who = if idx < 5 { "■" } else { "◆" };
            let slot_n = (idx % 5) + 1;
            let loc_badge = match ui.placed_pos_for_origin(origin) {
                Some(p) => format!("[{}{}]", (b'A' + (p % 4)) as char, (p / 4) + 1),
                None => "[HAND]".to_string(),
            };
            let (name, code) = match ui.card_for_origin(origin) {
                Some(c) => (
                    data.card_name(locale, c.species_id).to_string(),
                    c.display_code(),
                ),
                None => ("---".into(), "----".into()),
            };
            let fg = if is_cur {
                theme.select_fg
            } else if idx < 5 {
                theme.blue_accent
            } else {
                theme.red_accent
            };
            draw_row_with_right_badge(
                buf,
                r,
                r.x + 1,
                &format!("{ptr}{who}{slot_n} {name} [{code}]"),
                Style::default().fg(fg).bg(bg),
                &loc_badge,
                Style::default().fg(theme.arrow_gold).bg(bg),
            );
        }

        if rules_rect.height >= 5 {
            let ri_m = render_ff9_panel(
                buf,
                rules_rect,
                Some(pick4(
                    locale,
                    "目标与规则参数 ([←/→] 调节)",
                    "目標與規則參數 ([←/→] 調節)",
                    "Goal & Rules ([←/→] Adjust)",
                    "目標・ルール設定 ([←/→] 変更)",
                )),
                ui.pane == WorkshopPane::Settings,
                theme,
            );
            let goal_val = match puzzle.goal {
                PuzzleGoal::WinWithin { moves } => format!("WinWithin ({moves})"),
                PuzzleGoal::WinRate { min_basis_points } => {
                    format!("WinRate ≥{:.0}%", f64::from(min_basis_points) / 100.0)
                }
            };
            let first_val = match puzzle.position.first {
                Owner::Player => "■ Blue",
                Owner::Opponent => "◆ Red",
            };
            let rows = [
                (data.text(locale, "workshop.set_goal"), goal_val),
                (data.text(locale, "workshop.first_player"), first_val.into()),
                (
                    data.text(locale, "workshop.seed"),
                    puzzle.position.seed.to_string(),
                ),
                (
                    pick4(locale, "读取草稿", "讀取草稿", "Load Draft", "下書読込"),
                    if progress.workshop_drafts.is_empty() {
                        "0/0".into()
                    } else {
                        format!(
                            "{}/{}",
                            (ui.draft_slot % progress.workshop_drafts.len()) + 1,
                            progress.workshop_drafts.len()
                        )
                    },
                ),
            ];
            for (i, (lbl, val)) in rows.iter().enumerate() {
                let y = ri_m.y + i as u16;
                if y >= ri_m.y + ri_m.height {
                    break;
                }
                let is_cur = ui.pane == WorkshopPane::Settings && ui.settings_row == i;
                let bg = if is_cur {
                    theme.select_bg
                } else {
                    theme.panel_bg
                };
                for rx in ri_m.x..(ri_m.x + ri_m.width) {
                    buf[(rx, y)]
                        .set_symbol(" ")
                        .set_style(Style::default().bg(bg));
                }
                let ptr = if is_cur { "☞" } else { " " };
                draw_row_with_right_badge(
                    buf,
                    Rect::new(ri_m.x, y, ri_m.width, 1),
                    ri_m.x + 1,
                    &format!("{ptr} {lbl}"),
                    Style::default()
                        .fg(if is_cur { theme.select_fg } else { theme.text })
                        .bg(bg),
                    &format!("◀ {val} ▶"),
                    Style::default()
                        .fg(theme.arrow_gold)
                        .bg(bg)
                        .add_modifier(Modifier::BOLD),
                );
            }
        }

        // 4. Right Column: Selected Card Editor + Exact Verification Box
        if right_rect.width >= 20 && right_rect.height >= 12 {
            let verify_h = 7u16.min(right_rect.height.saturating_sub(8));
            let edit_rect = Rect::new(
                right_rect.x,
                right_rect.y,
                right_rect.width,
                right_rect.height.saturating_sub(verify_h),
            );
            let ver_rect = Rect::new(
                right_rect.x,
                right_rect.y + edit_rect.height,
                right_rect.width,
                verify_h,
            );

            let ei = render_ff9_panel(
                buf,
                edit_rect,
                Some(&format!(
                    "{} ([1-8]{})",
                    data.text(locale, "workshop.set_card"),
                    pick4(locale, "切8向箭头", "切8向箭頭", "Arrows", "矢印切替")
                )),
                ui.pane == WorkshopPane::CardEditor,
                theme,
            );
            let origin = ui.selected_origin();
            if let Some(card) = ui.card_for_origin(origin) {
                let preview_h = ei.height.saturating_sub(7).clamp(0, 12);
                let mut cur_y = ei.y;
                if preview_h >= 6 {
                    let pw = (preview_h * 8 / 5).min(ei.width.saturating_sub(2)).max(10);
                    let px = ei.x + ei.width.saturating_sub(pw) / 2;
                    render_showcase_card(
                        buf,
                        Rect::new(px, ei.y, pw, preview_h),
                        card.species_id,
                        card.arrows,
                        &card.display_code(),
                        CardBackdrop::from_owner(origin.owner),
                        Some(origin.owner),
                        data,
                        sprites,
                        locale,
                        theme,
                        graphics_mode,
                    );
                    cur_y += preview_h;
                }

                let fields = [
                    (
                        data.text(locale, "workshop.species"),
                        format!(
                            "#{:03} {}",
                            card.species_id + 1,
                            data.card_name(locale, card.species_id)
                        ),
                    ),
                    (
                        data.text(locale, "ui.card_type"),
                        card.card_type.as_char().to_string(),
                    ),
                    (
                        data.text(locale, "ui.attack"),
                        format!("{:X} ({:03})", card.atk >> 4, card.atk),
                    ),
                    (
                        data.text(locale, "ui.physical_defense"),
                        format!("{:X} ({:03})", card.pdef >> 4, card.pdef),
                    ),
                    (
                        data.text(locale, "ui.magical_defense"),
                        format!("{:X} ({:03})", card.mdef >> 4, card.mdef),
                    ),
                    (
                        data.text(locale, "ui.arrows"),
                        format_arrows_inline(card.arrows),
                    ),
                ];
                for (i, (lbl, val)) in fields.iter().enumerate() {
                    let y = cur_y + i as u16;
                    if y >= ei.y + ei.height {
                        break;
                    }
                    let is_cur = ui.pane == WorkshopPane::CardEditor && ui.editor_row == i;
                    let bg = if is_cur {
                        theme.select_bg
                    } else {
                        theme.panel_bg
                    };
                    for rx in ei.x..(ei.x + ei.width) {
                        buf[(rx, y)]
                            .set_symbol(" ")
                            .set_style(Style::default().bg(bg));
                    }
                    let ptr = if is_cur { "☞" } else { " " };
                    draw_row_with_right_badge(
                        buf,
                        Rect::new(ei.x, y, ei.width, 1),
                        ei.x + 1,
                        &format!("{ptr} {lbl}"),
                        Style::default()
                            .fg(if is_cur { theme.select_fg } else { theme.text })
                            .bg(bg),
                        val,
                        Style::default()
                            .fg(theme.arrow_gold)
                            .bg(bg)
                            .add_modifier(Modifier::BOLD),
                    );
                }
            }

            // Verification Status Panel
            let vi = render_ff9_panel(
                buf,
                ver_rect,
                Some(data.text(locale, "workshop.verify")),
                false,
                theme,
            );
            let v_lines: Vec<(String, ratatui::style::Color)> = if let Some(job) = &ui.verify_job {
                vec![(
                    format!(
                        "▸ {} ({}ms)",
                        data.text(locale, "workshop.verifying"),
                        job.elapsed_ms()
                    ),
                    theme.accent,
                )]
            } else if let Some(Ok(v)) = &ui.last_verify {
                let mut rows = vec![(
                    if v.solvable {
                        format!(
                            "★ {} · Win {:.1}%",
                            data.text(locale, "workshop.solvable"),
                            v.win_probability * 100.0
                        )
                    } else {
                        format!(
                            "× {} · Win {:.1}%",
                            data.text(locale, "workshop.unsolvable"),
                            v.win_probability * 100.0
                        )
                    },
                    if v.solvable { theme.ok } else { theme.danger },
                )];
                rows.push((
                    format!(
                        "▸ {}: {}  │  Best: {}",
                        pick4(locale, "探索局面", "探索局面", "Nodes", "探索数"),
                        v.explored_positions,
                        v.best_action
                            .map(format_action_brief)
                            .unwrap_or_else(|| "—".into())
                    ),
                    theme.text,
                ));
                rows
            } else if let Some(Err(err)) = &ui.last_verify {
                wrap_text_width(err, vi.width.saturating_sub(2) as usize, 3)
                    .into_iter()
                    .map(|l| (format!("! {l}"), theme.warn))
                    .collect()
            } else {
                vec![(
                    pick4(
                        locale,
                        "按 [V] 后台精确验题 · [E] 导出分享码 · [I] 导入分享码",
                        "按 [V] 後台精確驗題 · [E] 匯出分享碼 · [I] 匯入分享碼",
                        "[V] Async Exact Verify · [E] Export Code · [I] Import",
                        "[V] 非同期検証 · [E] コード出力 · [I] コード読込",
                    )
                    .to_string(),
                    theme.text_dim,
                )]
            };
            for (i, (line, col)) in v_lines.iter().enumerate() {
                let y = vi.y + i as u16;
                if y >= vi.y + vi.height {
                    break;
                }
                draw_text_clipped(
                    buf,
                    vi,
                    vi.x + 1,
                    y,
                    line,
                    Style::default()
                        .fg(*col)
                        .bg(theme.panel_bg)
                        .add_modifier(Modifier::BOLD),
                );
            }
        }
    }

    // 5. Bottom Clickable ButtonBar
    let lbl_verify = format!("[V] {}", data.text(locale, "workshop.verify"));
    let lbl_try = format!("[F5] ★ {}", data.text(locale, "workshop.try_puzzle"));
    let lbl_export = format!("[E] {}", data.text(locale, "workshop.export"));
    let lbl_import = format!("[I] {}", data.text(locale, "workshop.import"));
    let specs = [
        ButtonSpec::new(&lbl_verify, theme.accent),
        ButtonSpec::new(&lbl_try, theme.ok),
        ButtonSpec::new(&lbl_export, theme.arrow_gold),
        ButtonSpec::new(&lbl_import, theme.blue_accent),
        ButtonSpec::new(
            pick4(locale, "[S] 存草稿", "[S] 存草稿", "[S] Save", "[S] 保存"),
            theme.border_focus,
        ),
        ButtonSpec::new(
            pick4(
                locale,
                "[Esc] 返回",
                "[Esc] 返回",
                "[Esc] Back",
                "[Esc] 戻る",
            ),
            theme.border,
        ),
    ];
    let footer_buttons = render_button_bar(
        frame,
        footer,
        &specs,
        1,
        false,
        ButtonOrientation::Horizontal,
        1,
        theme,
        glyphs,
    );

    WorkshopRenderOut {
        board_cells,
        hand_rows,
        footer_buttons,
    }
}
