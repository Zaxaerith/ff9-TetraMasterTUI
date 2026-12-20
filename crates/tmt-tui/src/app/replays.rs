// SPDX-License-Identifier: GPL-3.0-only
//! True `ReplayRecord` Archive & Board-Synced Visual Multi-PV Coach Viewer (`app/replays.rs`):
//! - Zero `{:#?}` raw Debug strings; every `MoveAction` rendered as localized human-readable notation
//! - Non-blocking background `CoachScanJob` streaming live per-ply Multi-PV analysis progress
//! - Live 4×4 HD board synced to `ply` highlighting Actual Played (Blue) vs Coach Best (Gold)

use crate::data::{Data, Locale, pick4};
use crate::input::PromptGlyphs;
use crate::presenter::Presenter;
use crate::renderer::halfblock::GraphicsMode;
use crate::renderer::sprite_loader::Sprites;
use crate::theme::ThemePalette;
use crate::tmi_client::{CoachPlyAnalysis, CoachScanJob};
use crate::widgets::board::{BoardRenderParams, LayoutTier, TabletopLayout, render_board};
use crate::widgets::button_bar::{ButtonOrientation, ButtonSpec, HitRect, render_button_bar};
use crate::widgets::world_map::format_arrows_inline;
use crate::widgets::{
    draw_row_with_right_badge, draw_text_clipped, format_progress_bar, render_ff9_panel,
    render_royal_panel,
};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Modifier, Style},
};
use std::collections::BTreeMap;
use tmt_ai::CoachTag;
use tmt_core::{MatchState, MoveAction, Owner, ReplayAction, ReplayPlayer, ReplayRecord};

#[derive(Clone)]
pub struct ReplayArchiveItem {
    pub path: String,
    pub record: ReplayRecord,
    pub final_score: [u8; 2],
    pub move_count: usize,
}

impl ReplayArchiveItem {
    pub fn from_record(path: String, record: ReplayRecord) -> Self {
        let move_count = record
            .steps
            .iter()
            .filter(|s| matches!(s.action, ReplayAction::Move(_)))
            .count();
        let final_score = ReplayPlayer::new(record.clone())
            .ok()
            .and_then(|mut p| {
                let last = record.steps.len();
                p.seek(last).ok().map(|s| s.score())
            })
            .unwrap_or([5, 5]);
        Self {
            path,
            record,
            final_score,
            move_count,
        }
    }
}

pub struct ReplayViewerState {
    pub player: ReplayPlayer,
    pub analysis: BTreeMap<usize, CoachPlyAnalysis>,
    pub coach_job: Option<CoachScanJob>,
    pub idle_presenter: Presenter,
}

impl ReplayViewerState {
    pub fn open(record: ReplayRecord) -> Result<Self, String> {
        let player = ReplayPlayer::new(record).map_err(|e| e.to_string())?;
        Ok(Self {
            player,
            analysis: BTreeMap::new(),
            coach_job: None,
            idle_presenter: Presenter::new(),
        })
    }

    pub fn start_coach(&mut self, data: &Data) {
        self.analysis.clear();
        self.coach_job = Some(CoachScanJob::spawn(
            self.player.record().clone(),
            data.cards.clone(),
        ));
    }

    pub fn poll_coach(&mut self) {
        if let Some(job) = &mut self.coach_job {
            for item in job.drain_updates() {
                self.analysis.insert(item.step_idx, item);
            }
            if job.finished {
                self.coach_job = None;
            }
        }
    }

    pub fn step_prev(&mut self) {
        let _ = self.player.step_back();
    }

    pub fn step_next(&mut self) {
        let _ = self.player.step_forward();
    }

    pub fn seek_first(&mut self) {
        let _ = self.player.seek(0);
    }

    pub fn seek_last(&mut self) {
        let last = self.player.record().steps.len();
        let _ = self.player.seek(last);
    }
}

#[derive(Default)]
pub struct ReplaysUi {
    pub items: Vec<ReplayArchiveItem>,
    pub cursor: usize,
    pub viewer: Option<ReplayViewerState>,
}

impl ReplaysUi {
    pub fn reload(&mut self, loaded: Vec<(String, ReplayRecord)>) {
        self.items = loaded
            .into_iter()
            .map(|(p, r)| ReplayArchiveItem::from_record(p, r))
            .collect();
        if self.cursor >= self.items.len() {
            self.cursor = self.items.len().saturating_sub(1);
        }
    }
}

/// Format a `MoveAction` into human-readable localized notation given the pre-move `MatchState`.
pub fn format_human_move(
    action: MoveAction,
    pre_state: &MatchState,
    data: &Data,
    locale: Locale,
) -> String {
    match action {
        MoveAction::PlaceCard { hand_slot, pos } => {
            let coord = format!("{}{}", (b'A' + (pos % 4)) as char, (pos / 4) + 1);
            let mover = pre_state.turn();
            let card_txt = pre_state.hand(mover)[usize::from(hand_slot)]
                .map(|c| {
                    format!(
                        "#{:03} {} [{}]",
                        c.species_id + 1,
                        data.card_name(locale, c.species_id),
                        c.display_code()
                    )
                })
                .unwrap_or_else(|| format!("#{}", hand_slot + 1));
            format!(
                "{} {card_txt} → {coord}",
                pick4(locale, "出", "出", "Play", "配置")
            )
        }
        MoveAction::SelectBattleTarget { defender_pos } => {
            let coord = format!(
                "{}{}",
                (b'A' + (defender_pos % 4)) as char,
                (defender_pos / 4) + 1
            );
            format!(
                "{} {coord}",
                pick4(locale, "先攻目标", "先攻目標", "Attack target", "先攻対象")
            )
        }
    }
}

pub fn coach_tag_badge(
    tag: CoachTag,
    data: &Data,
    locale: Locale,
    theme: &ThemePalette,
) -> (&'static str, String, Color) {
    match tag {
        CoachTag::Best => (
            "★",
            data.text(locale, "coach.tag.best").to_string(),
            theme.ok,
        ),
        CoachTag::Good => (
            "●",
            data.text(locale, "coach.tag.good").to_string(),
            theme.blue_accent,
        ),
        CoachTag::Inaccuracy => (
            "▲",
            data.text(locale, "coach.tag.inaccuracy").to_string(),
            theme.warn,
        ),
        CoachTag::Mistake => (
            "◆",
            data.text(locale, "coach.tag.mistake").to_string(),
            theme.red_accent,
        ),
        CoachTag::Blunder => (
            "✖",
            data.text(locale, "coach.tag.blunder").to_string(),
            theme.danger,
        ),
    }
}

pub fn action_board_pos(action: MoveAction) -> u8 {
    match action {
        MoveAction::PlaceCard { pos, .. } => pos,
        MoveAction::SelectBattleTarget { defender_pos } => defender_pos,
    }
}

pub struct ReplaysRenderOut {
    pub list_rects: Vec<(usize, HitRect)>,
    pub timeline_rects: Vec<(usize, HitRect)>,
    pub footer_buttons: Vec<HitRect>,
}

#[allow(clippy::too_many_arguments)]
pub fn render_replays_screen(
    frame: &mut Frame,
    area: Rect,
    ui: &ReplaysUi,
    data: &Data,
    sprites: &Sprites,
    locale: Locale,
    theme: &ThemePalette,
    glyphs: &PromptGlyphs,
    graphics_mode: GraphicsMode,
) -> ReplaysRenderOut {
    if let Some(viewer) = &ui.viewer {
        render_replay_coach_viewer(
            frame,
            area,
            viewer,
            data,
            sprites,
            locale,
            theme,
            glyphs,
            graphics_mode,
        )
    } else {
        render_replay_archive_list(frame, area, ui, data, locale, theme, glyphs)
    }
}

#[allow(clippy::too_many_arguments)]
fn render_replay_archive_list(
    frame: &mut Frame,
    area: Rect,
    ui: &ReplaysUi,
    data: &Data,
    locale: Locale,
    theme: &ThemePalette,
    glyphs: &PromptGlyphs,
) -> ReplaysRenderOut {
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

    let left_w = (body.width * 50 / 100).clamp(34, 68).min(body.width);
    let left_rect = Rect::new(body.x, body.y, left_w, body.height);
    let right_rect = Rect::new(
        body.x + left_w,
        body.y,
        body.width.saturating_sub(left_w),
        body.height,
    );

    let cur = ui.cursor.min(ui.items.len().saturating_sub(1));
    let mut list_rects = Vec::new();

    {
        let buf = frame.buffer_mut();
        let hi = render_royal_panel(
            buf,
            header,
            Some(&format!(
                "{} · {}",
                data.text(locale, "replay.title"),
                data.text(locale, "coach.title")
            )),
            theme.panel_bg,
            theme.border_focus,
            theme,
        );
        draw_text_clipped(
            buf,
            hi,
            hi.x,
            hi.y,
            &format!(
                " ★ {}: {}  │  {}",
                data.text(locale, "replay.list"),
                ui.items.len(),
                pick4(
                    locale,
                    "每场完赛对局自动原子归档，支持棋盘联动 Multi-PV Coach 全盘复盘！",
                    "每場完賽對局自動原子歸檔，支援棋盤聯動 Multi-PV Coach 全盤覆盤！",
                    "Finished matches auto-archive here for board-synced Multi-PV Coach analysis!",
                    "対戦終了時に自動保存。盤面連動 Multi-PV コーチ解析に対応！"
                )
            ),
            Style::default()
                .fg(theme.arrow_gold)
                .bg(theme.panel_bg)
                .add_modifier(Modifier::BOLD),
        );

        let li = render_ff9_panel(
            buf,
            left_rect,
            Some(&format!(
                "{} ({})",
                data.text(locale, "replay.list"),
                ui.items.len()
            )),
            true,
            theme,
        );
        if ui.items.is_empty() {
            draw_text_clipped(
                buf,
                li,
                li.x + 1,
                li.y + 1,
                data.text(locale, "replay.no_replays"),
                Style::default().fg(theme.text_dim).bg(theme.panel_bg),
            );
            draw_text_clipped(
                buf,
                li,
                li.x + 1,
                li.y + 3,
                pick4(
                    locale,
                    "完成任意一局快速/生涯/锦标赛/每日/双人对局后，录像将自动出现在此处。",
                    "完成任意一局快速/生涯/錦標賽/每日/雙人對局後，錄像將自動出現在此處。",
                    "Finish any Quick, Career, Treno, Daily, or Local 2P match to record a replay.",
                    "クイック・生涯・大会・デイリー・2P対戦を終了すると自動で記録されます。",
                ),
                Style::default().fg(theme.text_dim).bg(theme.panel_bg),
            );
        } else {
            let row_h: u16 = if li.height >= 14 { 2 } else { 1 };
            let vis = (li.height / row_h).max(1) as usize;
            let scroll = cur
                .saturating_sub(vis / 2)
                .min(ui.items.len().saturating_sub(vis));
            for row in 0..vis {
                let idx = scroll + row;
                if idx >= ui.items.len() {
                    break;
                }
                let item = &ui.items[idx];
                let y = li.y + (row as u16) * row_h;
                let r = Rect::new(li.x, y, li.width, row_h);
                list_rects.push((idx, r));
                let is_cur = idx == cur;
                let bg = if is_cur {
                    theme.select_bg
                } else if row % 2 == 1 {
                    theme.panel_bg_alt
                } else {
                    theme.panel_bg
                };
                for ry in r.y..(r.y + r.height) {
                    for rx in r.x..(r.x + r.width) {
                        buf[(rx, ry)]
                            .set_symbol(" ")
                            .set_style(Style::default().bg(bg));
                    }
                }
                let ptr = if is_cur { "☞" } else { " " };
                let label = if item.record.metadata.label.is_empty() {
                    "Tetra Master Match"
                } else {
                    &item.record.metadata.label
                };
                let score_str = format!("■{}∶{}◆", item.final_score[0], item.final_score[1]);
                let score_col = if item.final_score[0] > item.final_score[1] {
                    theme.ok
                } else if item.final_score[0] < item.final_score[1] {
                    theme.danger
                } else {
                    theme.warn
                };
                draw_row_with_right_badge(
                    buf,
                    Rect::new(r.x, y, r.width, 1),
                    r.x + 1,
                    &format!("{ptr} ● {label}"),
                    Style::default()
                        .fg(if is_cur { theme.select_fg } else { theme.text })
                        .bg(bg)
                        .add_modifier(if is_cur {
                            Modifier::BOLD
                        } else {
                            Modifier::empty()
                        }),
                    &score_str,
                    Style::default()
                        .fg(score_col)
                        .bg(bg)
                        .add_modifier(Modifier::BOLD),
                );
                if row_h >= 2 {
                    let date_str = item.record.metadata.date.as_deref().unwrap_or("—");
                    draw_row_with_right_badge(
                        buf,
                        Rect::new(r.x, y + 1, r.width, 1),
                        r.x + 5,
                        &format!(
                            "{date_str}  │  {} {}",
                            item.move_count,
                            data.text(locale, "replay.move")
                        ),
                        Style::default().fg(theme.text_dim).bg(bg),
                        &format!("Seed {}", item.record.setup.seed),
                        Style::default().fg(theme.accent).bg(bg),
                    );
                }
            }
        }

        // Right Column: Selected Replay Summary
        if right_rect.width >= 24 && right_rect.height >= 10 {
            let ri = render_ff9_panel(
                buf,
                right_rect,
                Some(pick4(
                    locale,
                    "对局档案与初始双方卡组",
                    "對局檔案與初始雙方卡組",
                    "Match Archive & Starting Hands",
                    "対局詳細・両陣営手札",
                )),
                false,
                theme,
            );
            if let Some(item) = ui.items.get(cur) {
                let mut ry = ri.y;
                let lines = [
                    format!(
                        "★ {}  (■ {} ∶ {} ◆)",
                        item.record.metadata.label, item.final_score[0], item.final_score[1]
                    ),
                    format!(
                        "▸ {}: {}  │  {}: {}  │  {}: {}",
                        pick4(locale, "日期", "日期", "Date", "日付"),
                        item.record.metadata.date.as_deref().unwrap_or("—"),
                        pick4(locale, "手数", "手數", "Plies", "手数"),
                        item.move_count,
                        data.text(locale, "ui.blocked_cells"),
                        item.record.setup.blocked.len(),
                    ),
                ];
                for (i, line) in lines.iter().enumerate() {
                    if ry >= ri.y + ri.height {
                        break;
                    }
                    draw_text_clipped(
                        buf,
                        ri,
                        ri.x + 1,
                        ry,
                        line,
                        Style::default()
                            .fg(if i == 0 {
                                theme.arrow_gold
                            } else {
                                theme.accent
                            })
                            .bg(theme.panel_bg)
                            .add_modifier(Modifier::BOLD),
                    );
                    ry += 1;
                }
                ry += 1;

                for (side_idx, (hdr, col)) in [
                    (
                        pick4(
                            locale,
                            "■ 蓝方初始手牌:",
                            "■ 藍方初始手牌:",
                            "■ Blue Hand:",
                            "■ 青の手札:",
                        ),
                        theme.blue_accent,
                    ),
                    (
                        pick4(
                            locale,
                            "◆ 红方初始手牌:",
                            "◆ 紅方初始手牌:",
                            "◆ Red Hand:",
                            "◆ 赤の手札:",
                        ),
                        theme.red_accent,
                    ),
                ]
                .iter()
                .enumerate()
                {
                    if ry >= ri.y + ri.height {
                        break;
                    }
                    draw_text_clipped(
                        buf,
                        ri,
                        ri.x + 1,
                        ry,
                        hdr,
                        Style::default()
                            .fg(*col)
                            .bg(theme.panel_bg)
                            .add_modifier(Modifier::BOLD),
                    );
                    ry += 1;
                    for (slot, c) in item.record.setup.hands[side_idx].iter().enumerate() {
                        if ry >= ri.y + ri.height {
                            break;
                        }
                        let txt = format!(
                            " [{}] #{:03} {} [{}] {}",
                            slot + 1,
                            c.species_id + 1,
                            data.card_name(locale, c.species_id),
                            c.display_code(),
                            format_arrows_inline(c.arrows)
                        );
                        draw_text_clipped(
                            buf,
                            ri,
                            ri.x + 1,
                            ry,
                            &txt,
                            Style::default().fg(theme.text).bg(theme.panel_bg),
                        );
                        ry += 1;
                    }
                    ry += 1;
                }
            }
        }
    }

    let has_item = !ui.items.is_empty();
    let specs = [
        ButtonSpec::new(
            pick4(
                locale,
                "[Enter] ★ 打开复盘与Coach",
                "[Enter] ★ 開啟覆盤與Coach",
                "[Enter] ★ Open & Coach",
                "[Enter] ★ 再生＆コーチ",
            ),
            theme.ok,
        )
        .enabled(has_item),
        ButtonSpec::new(
            pick4(
                locale,
                "[D] 删除录像",
                "[D] 刪除錄像",
                "[D] Delete",
                "[D] 削除",
            ),
            theme.danger,
        )
        .enabled(has_item),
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
        0,
        has_item,
        ButtonOrientation::Horizontal,
        1,
        theme,
        glyphs,
    );

    ReplaysRenderOut {
        list_rects,
        timeline_rects: Vec::new(),
        footer_buttons,
    }
}

#[allow(clippy::too_many_arguments)]
fn render_replay_coach_viewer(
    frame: &mut Frame,
    area: Rect,
    viewer: &ReplayViewerState,
    data: &Data,
    sprites: &Sprites,
    locale: Locale,
    theme: &ThemePalette,
    glyphs: &PromptGlyphs,
    graphics_mode: GraphicsMode,
) -> ReplaysRenderOut {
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

    let left_w = (body.width * 52 / 100).clamp(38, 86).min(body.width);
    let left_rect = Rect::new(body.x, body.y, left_w, body.height);
    let right_rect = Rect::new(
        body.x + left_w,
        body.y,
        body.width.saturating_sub(left_w),
        body.height,
    );

    let cursor = viewer.player.cursor();
    let total_steps = viewer.player.record().steps.len();
    let state = viewer.player.state();
    let score = state.score();
    // Active analysis corresponds to the move ABOUT TO BE PLAYED from `cursor` (or the last move if at end)
    let active_step_idx = if cursor < total_steps {
        cursor
    } else {
        total_steps.saturating_sub(1)
    };
    let active_analysis = viewer.analysis.get(&active_step_idx);

    let mut timeline_rects = Vec::new();

    {
        let buf = frame.buffer_mut();

        // 1. Top 3-Row Royal Header with Live Async Coach Progress
        let hi = render_royal_panel(
            buf,
            header,
            Some(&format!(
                "{} · {}",
                data.text(locale, "coach.title"),
                viewer.player.record().metadata.label
            )),
            theme.panel_bg,
            theme.border_focus,
            theme,
        );
        let coach_status = if let Some(job) = &viewer.coach_job {
            let bar = format_progress_bar(job.completed, job.total_moves.max(1), 10);
            format!(
                "{} {}/{} {bar}",
                data.text(locale, "coach.analyzing"),
                job.completed,
                job.total_moves
            )
        } else if !viewer.analysis.is_empty() {
            format!("★ Coach {}/{}", viewer.analysis.len(), total_steps)
        } else {
            pick4(
                locale,
                "按 [A] 启动后台 Coach 分析",
                "按 [A] 啟動後台 Coach 分析",
                "Press [A] for Async Coach Scan",
                "[A] で非同期コーチ解析開始",
            )
            .to_string()
        };
        draw_text_clipped(
            buf,
            hi,
            hi.x,
            hi.y,
            &format!(
                " {} {cursor}/{total_steps}  │  ■ {} ∶ {} ◆  │  {coach_status}",
                data.text(locale, "replay.move"),
                score[0],
                score[1],
            ),
            Style::default()
                .fg(theme.arrow_gold)
                .bg(theme.panel_bg)
                .add_modifier(Modifier::BOLD),
        );

        // 2. Left Pane: Live HD 4×4 Board (Actual Move Blue vs Coach Best Gold) + Compact Hands Strip
        let hands_h = 5u16.min(left_rect.height / 4);
        let board_area = Rect::new(
            left_rect.x,
            left_rect.y,
            left_rect.width,
            left_rect.height.saturating_sub(hands_h),
        );
        let hands_area = Rect::new(
            left_rect.x,
            left_rect.y + board_area.height,
            left_rect.width,
            hands_h,
        );

        let cw = (board_area.width.saturating_sub(2) / 4).clamp(7, 20);
        let ch = (board_area.height.saturating_sub(2) / 4).clamp(4, 10);
        let tier = if ch >= 9 {
            LayoutTier::L2Desktop
        } else if ch >= 6 {
            LayoutTier::L1Medium
        } else {
            LayoutTier::L0Compact
        };
        let pseudo_layout = TabletopLayout {
            tier,
            cell_w: cw,
            cell_h: ch,
            header: Rect::default(),
            left_col: Rect::default(),
            center_col: board_area,
            right_col: Rect::default(),
            footer: Rect::default(),
        };

        let (played_pos, best_pos) = if let Some(ana) = active_analysis {
            (
                Some(action_board_pos(ana.feedback.played_action)),
                Some(action_board_pos(ana.feedback.best_action)),
            )
        } else if let Some(step) = viewer.player.record().steps.get(active_step_idx)
            && let ReplayAction::Move(act) = step.action
        {
            (Some(action_board_pos(act)), None)
        } else {
            (None, None)
        };

        let view = state.bot_view(state.turn());
        render_board(
            buf,
            &BoardRenderParams {
                view: &view,
                data,
                sprites,
                locale,
                theme,
                graphics_mode,
                cursor_pos: 0,
                board_focused: false,
                inspect_mode: false,
                presenter: &viewer.idle_presenter,
                layout: pseudo_layout,
                guide_pos: None,
                coach_played_pos: played_pos,
                coach_best_pos: best_pos,
            },
        );

        // Compact Both-Sides Remaining Hands beneath board
        if hands_area.height >= 4 {
            let hi_l = render_ff9_panel(
                buf,
                hands_area,
                Some(pick4(
                    locale,
                    "当前步双方手牌 · 蓝框=实战 / 金框=Coach推荐",
                    "當前步雙方手牌 · 藍框=實戰 / 金框=Coach推薦",
                    "Hands @ Ply · Blue=Played / Gold=Coach Best",
                    "現在手札 · 青枠=実戦 / 金枠=推奨",
                )),
                false,
                theme,
            );
            for (side, col, glyph) in [
                (Owner::Player, theme.blue_accent, "■"),
                (Owner::Opponent, theme.red_accent, "◆"),
            ] {
                let y = hi_l.y + side.index() as u16;
                if y >= hi_l.y + hi_l.height {
                    break;
                }
                let cards: Vec<String> = state
                    .hand(side)
                    .iter()
                    .enumerate()
                    .filter_map(|(s, c)| {
                        c.map(|card| {
                            format!(
                                "[{}]{}({})",
                                s + 1,
                                card.display_code(),
                                data.card_name(locale, card.species_id)
                            )
                        })
                    })
                    .collect();
                let line = format!(" {glyph} {}", cards.join(" "));
                draw_text_clipped(
                    buf,
                    hi_l,
                    hi_l.x,
                    y,
                    &line,
                    Style::default().fg(col).bg(theme.panel_bg),
                );
            }
        }

        // 3. Right Pane: Upper Multi-PV Coach Card + Lower Interactive Ply Timeline
        if right_rect.width >= 26 && right_rect.height >= 12 {
            let upper_h = (right_rect.height * 52 / 100)
                .clamp(9, 17)
                .min(right_rect.height.saturating_sub(6));
            let coach_rect = Rect::new(right_rect.x, right_rect.y, right_rect.width, upper_h);
            let time_rect = Rect::new(
                right_rect.x,
                right_rect.y + upper_h,
                right_rect.width,
                right_rect.height.saturating_sub(upper_h),
            );

            // 3A. Right-Top: Visual Win-Rate Bar, Coach Grade Badge, Played vs Best & Multi-PV Lines
            let ci = render_ff9_panel(
                buf,
                coach_rect,
                Some(&format!(
                    "{} (Ply #{})",
                    data.text(locale, "coach.title"),
                    active_step_idx + 1
                )),
                false,
                theme,
            );

            if let Some(ana) = active_analysis {
                let win_pct = (ana.played_win_prob * 100.0).clamp(0.0, 100.0) as usize;
                let bar = format_progress_bar(win_pct, 100, 16);
                let (tag_icon, tag_lbl, tag_col) =
                    coach_tag_badge(ana.feedback.tag, data, locale, theme);

                draw_row_with_right_badge(
                    buf,
                    Rect::new(ci.x, ci.y, ci.width, 1),
                    ci.x + 1,
                    &format!(" {bar}  {:+}cp · {win_pct}%", ana.feedback.played_cp),
                    Style::default()
                        .fg(theme.arrow_gold)
                        .bg(theme.panel_bg)
                        .add_modifier(Modifier::BOLD),
                    &format!("{tag_icon} {tag_lbl} (-{}cp)", ana.feedback.delta_cp),
                    Style::default()
                        .fg(tag_col)
                        .bg(theme.panel_bg)
                        .add_modifier(Modifier::BOLD),
                );

                // Reconstruct pre-move state for human-readable move text
                let mut pre_player = ReplayPlayer::new(viewer.player.record().clone()).ok();
                let pre_state = pre_player
                    .as_mut()
                    .and_then(|p| p.seek(active_step_idx).ok())
                    .unwrap_or(state);

                let played_str =
                    format_human_move(ana.feedback.played_action, pre_state, data, locale);
                let best_str = format_human_move(ana.feedback.best_action, pre_state, data, locale);

                if ci.height >= 3 {
                    draw_text_clipped(
                        buf,
                        ci,
                        ci.x + 1,
                        ci.y + 1,
                        &format!("● {}: {played_str}", data.text(locale, "coach.actual_move")),
                        Style::default().fg(theme.blue_accent).bg(theme.panel_bg),
                    );
                    draw_text_clipped(
                        buf,
                        ci,
                        ci.x + 1,
                        ci.y + 2,
                        &format!("★ {}: {best_str}", data.text(locale, "coach.best_move")),
                        Style::default()
                            .fg(theme.arrow_gold)
                            .bg(theme.panel_bg)
                            .add_modifier(Modifier::BOLD),
                    );
                }

                if ci.height >= 5 {
                    draw_text_clipped(
                        buf,
                        ci,
                        ci.x + 1,
                        ci.y + 4,
                        pick4(
                            locale,
                            "── Multi-PV 候选变着 (Top-K) ──",
                            "── Multi-PV 候選變著 (Top-K) ──",
                            "── Multi-PV Candidate Lines (Top-K) ──",
                            "── Multi-PV 候補手 (Top-K) ──",
                        ),
                        Style::default()
                            .fg(theme.accent)
                            .bg(theme.panel_bg)
                            .add_modifier(Modifier::BOLD),
                    );
                    for (rank, line) in ana.multi_pv.iter().enumerate() {
                        let y = ci.y + 5 + rank as u16;
                        if y >= ci.y + ci.height {
                            break;
                        }
                        let mv = format_human_move(line.action, pre_state, data, locale);
                        let p = (line.expected_win_prob * 100.0).clamp(0.0, 100.0) as usize;
                        draw_row_with_right_badge(
                            buf,
                            Rect::new(ci.x, y, ci.width, 1),
                            ci.x + 1,
                            &format!("#{} {mv}", rank + 1),
                            Style::default()
                                .fg(if rank == 0 { theme.ok } else { theme.text })
                                .bg(theme.panel_bg),
                            &format!("{:+}cp ({p}%)", line.eval_cp),
                            Style::default().fg(theme.text_dim).bg(theme.panel_bg),
                        );
                    }
                }
            } else {
                draw_text_clipped(
                    buf,
                    ci,
                    ci.x + 1,
                    ci.y + 1,
                    data.text(locale, "coach.no_feedback"),
                    Style::default().fg(theme.text_dim).bg(theme.panel_bg),
                );
                draw_text_clipped(
                    buf,
                    ci,
                    ci.x + 1,
                    ci.y + 3,
                    pick4(
                        locale,
                        "▸ 按 [A] 在后台线程运行 Multi-PV Coach 全盘扫描，无需阻塞界面！",
                        "▸ 按 [A] 在後台執行緒運行 Multi-PV Coach 全盤掃描，無需阻塞介面！",
                        "▸ Press [A] to run non-blocking background Multi-PV Coach scan!",
                        "▸ [A] でバックグラウンド Multi-PV コーチ解析を開始します！",
                    ),
                    Style::default().fg(theme.arrow_gold).bg(theme.panel_bg),
                );
            }

            // 3B. Right-Bottom: Scrollable Ply Timeline List
            let ti = render_ff9_panel(
                buf,
                time_rect,
                Some(&format!(
                    "{} ({}/{})",
                    pick4(
                        locale,
                        "步数时间轴",
                        "步數時間軸",
                        "Ply Timeline",
                        "棋譜タイムライン"
                    ),
                    cursor,
                    total_steps
                )),
                true,
                theme,
            );
            let total_rows = total_steps + 1;
            let vis = ti.height as usize;
            let scroll = cursor
                .saturating_sub(vis / 2)
                .min(total_rows.saturating_sub(vis));
            let mut helper_player = ReplayPlayer::new(viewer.player.record().clone()).ok();

            for row in 0..vis {
                let frame_idx = scroll + row;
                if frame_idx >= total_rows {
                    break;
                }
                let y = ti.y + row as u16;
                let r = Rect::new(ti.x, y, ti.width, 1);
                timeline_rects.push((frame_idx, r));

                let is_cur = frame_idx == cursor;
                let bg = if is_cur {
                    theme.select_bg
                } else if row % 2 == 1 {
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

                if frame_idx == 0 {
                    draw_text_clipped(
                        buf,
                        r,
                        r.x + 1,
                        y,
                        &format!("{ptr} 00. {}", data.text(locale, "replay.first")),
                        Style::default()
                            .fg(if is_cur {
                                theme.select_fg
                            } else {
                                theme.text_dim
                            })
                            .bg(bg),
                    );
                } else {
                    let step_idx = frame_idx - 1;
                    let step = &viewer.player.record().steps[step_idx];
                    let move_txt = match step.action {
                        ReplayAction::Rematch => pick4(
                            locale,
                            "平局重赛",
                            "平局重賽",
                            "Draw Rematch",
                            "引き分け再戦",
                        )
                        .to_string(),
                        ReplayAction::Move(act) => {
                            if let Some(p) = helper_player.as_mut()
                                && let Ok(pre) = p.seek(step_idx)
                            {
                                let glyph = if pre.turn() == Owner::Player {
                                    "■"
                                } else {
                                    "◆"
                                };
                                format!("{glyph} {}", format_human_move(act, pre, data, locale))
                            } else {
                                crate::app::workshop::format_action_brief(act)
                            }
                        }
                    };
                    let (badge, bcol) = if let Some(ana) = viewer.analysis.get(&step_idx) {
                        let (icon, lbl, col) =
                            coach_tag_badge(ana.feedback.tag, data, locale, theme);
                        (format!("{icon}{lbl}"), col)
                    } else {
                        (String::new(), theme.text_dim)
                    };
                    draw_row_with_right_badge(
                        buf,
                        r,
                        r.x + 1,
                        &format!("{ptr} {:02}. {move_txt}", frame_idx),
                        Style::default()
                            .fg(if is_cur { theme.select_fg } else { theme.text })
                            .bg(bg)
                            .add_modifier(if is_cur {
                                Modifier::BOLD
                            } else {
                                Modifier::empty()
                            }),
                        &badge,
                        Style::default()
                            .fg(bcol)
                            .bg(bg)
                            .add_modifier(Modifier::BOLD),
                    );
                }
            }
        }
    }

    // 4. Bottom Clickable ButtonBar
    let lbl_prev = format!("[←] {}", data.text(locale, "replay.previous_move"));
    let lbl_next = format!("[→] {}", data.text(locale, "replay.next_move"));
    let lbl_coach = format!("[A] ★ {}", data.text(locale, "coach.analyze"));
    let specs = [
        ButtonSpec::new(&lbl_prev, theme.accent),
        ButtonSpec::new(&lbl_next, theme.accent),
        ButtonSpec::new(&lbl_coach, theme.arrow_gold),
        ButtonSpec::new(
            pick4(
                locale,
                "[Esc] 返回列表",
                "[Esc] 返回列表",
                "[Esc] Archive",
                "[Esc] 一覧へ",
            ),
            theme.border,
        ),
    ];
    let footer_buttons = render_button_bar(
        frame,
        footer,
        &specs,
        2,
        false,
        ButtonOrientation::Horizontal,
        1,
        theme,
        glyphs,
    );

    ReplaysRenderOut {
        list_rects: Vec::new(),
        timeline_rects,
        footer_buttons,
    }
}
