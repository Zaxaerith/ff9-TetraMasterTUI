// SPDX-License-Identifier: GPL-3.0-only
//! Strictly integer-grid 4×4 Tetra Master board widget (`widgets/board.rs`, Contract 4).
//!
//! Implements `docs/06` §3 breakpoints:
//! - L3 (`W >= 152 && H >= 44`): `18 × 10` (or `18 × 11` when `H >= 48`)
//! - L2 (`W >= 116 && H >= 38`): `14 × 9`
//! - L1 (`W >= 96 && H >= 28`):  `11 × 6`
//! - L0 (`W >= 80 && H >= 24`):  `9 × 5` (auto `TextOnly`)
//! - `< 80 × 24`: graceful resize guard

use crate::data::{Data, Locale, pick4};
use crate::presenter::{AnimStage, Presenter};
use crate::renderer::halfblock::{
    CardBackdrop, CardFaceSpec, GraphicsMode, fill_backdrop, render_card_face,
    render_sprite_halfblock,
};
use crate::renderer::sprite_loader::Sprites;
use crate::theme::ThemePalette;
use crate::widgets::{centered_rect, draw_centered_text, render_ff9_panel};
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
};
use tmt_core::{BotView, MatchOutcome, MatchPhase, Owner, VisibleCell};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutTier {
    TooSmall,
    L0Compact,
    L1Medium,
    L2Desktop,
    L3Cinema,
}

#[derive(Debug, Clone, Copy)]
pub struct TabletopLayout {
    pub tier: LayoutTier,
    pub cell_w: u16,
    pub cell_h: u16,
    pub header: Rect,
    pub left_col: Rect,
    pub center_col: Rect,
    pub right_col: Rect,
    pub footer: Rect,
}

impl TabletopLayout {
    pub fn compute(area: Rect) -> Self {
        let w = area.width;
        let h = area.height;
        // Ultra-crisp 1-row top HUD + 1-row clickable footer pill bar: reclaims 6 full rows for the 4×4 board!
        let header_h: u16 = 1;
        let footer_h: u16 = 1;
        let header = Rect::new(area.x, area.y, area.width, header_h);
        let footer = Rect::new(
            area.x,
            area.y + area.height.saturating_sub(footer_h),
            area.width,
            footer_h,
        );
        let body_h = area.height.saturating_sub(header_h + footer_h);
        let body_y = area.y + header_h;

        let (tier, cell_w, cell_h, left_w, right_w) = if w < 80 || h < 24 {
            (LayoutTier::TooSmall, 0, 0, 0, 0)
        } else if w >= 152 && h >= 44 {
            let lw = 32u16;
            let rw = 36u16;
            let avail_w = w.saturating_sub(lw + rw + 2);
            let cw = (avail_w / 4).clamp(20, 24);
            let ch = (body_h.saturating_sub(2) / 4).clamp(10, 12);
            (LayoutTier::L3Cinema, cw, ch, lw, rw)
        } else if w >= 116 && h >= 38 {
            let lw = 24u16;
            let rw = 30u16;
            let cw = (w.saturating_sub(lw + rw + 2) / 4).clamp(15, 18);
            let ch = (body_h.saturating_sub(2) / 4).clamp(9, 10);
            (LayoutTier::L2Desktop, cw, ch, lw, rw)
        } else if w >= 96 && h >= 28 {
            let ch = if h >= 32 { 7 } else { 6 };
            (LayoutTier::L1Medium, 12, ch, 21, 25)
        } else {
            (LayoutTier::L0Compact, 9, 5, 18, 24)
        };

        if tier == LayoutTier::TooSmall {
            return Self {
                tier,
                cell_w,
                cell_h,
                header,
                left_col: Rect::default(),
                center_col: Rect::new(area.x, body_y, area.width, body_h),
                right_col: Rect::default(),
                footer,
            };
        }

        let board_min_w = cell_w * 4 + 2;
        let rem_w = area.width.saturating_sub(board_min_w);
        let lw = left_w.min(rem_w / 2);
        let rw = right_w.min(rem_w.saturating_sub(lw));
        let cw = area.width.saturating_sub(lw + rw);

        let left_col = Rect::new(area.x, body_y, lw, body_h);
        let center_col = Rect::new(area.x + lw, body_y, cw, body_h);
        let right_col = Rect::new(area.x + lw + cw, body_y, rw, body_h);

        Self {
            tier,
            cell_w,
            cell_h,
            header,
            left_col,
            center_col,
            right_col,
            footer,
        }
    }
}

pub struct BoardRenderParams<'a> {
    pub view: &'a BotView,
    pub data: &'a Data,
    pub sprites: &'a Sprites,
    pub locale: Locale,
    pub theme: &'a ThemePalette,
    pub graphics_mode: GraphicsMode,
    pub cursor_pos: u8,
    pub board_focused: bool,
    pub inspect_mode: bool,
    pub presenter: &'a Presenter,
    pub layout: TabletopLayout,
    /// Optional golden guidance target cell (used by Interactive Tutorial).
    pub guide_pos: Option<u8>,
    /// Optional actual-played cell highlight (blue ring, used by Replay Coach).
    pub coach_played_pos: Option<u8>,
    /// Optional Coach-recommended best cell highlight (gold ring, used by Replay Coach).
    pub coach_best_pos: Option<u8>,
}

/// Render the centered integer-grid 4×4 board and return exact `[Rect; 16]` cell hit regions.
pub fn render_board(buf: &mut Buffer, params: &BoardRenderParams<'_>) -> [Rect; 16] {
    let mut rects = [Rect::default(); 16];
    let area = params.layout.center_col;
    if area.width < 12 || area.height < 12 {
        return rects;
    }

    // Fill tabletop mat background
    for y in area.y..(area.y + area.height) {
        for x in area.x..(area.x + area.width) {
            buf[(x, y)]
                .set_symbol(" ")
                .set_style(Style::default().bg(params.theme.bg));
        }
    }

    let mut cw = params.layout.cell_w;
    let mut ch = params.layout.cell_h;
    // Clamp strictly to fit center_col while keeping all 16 cells IDENTICAL integers
    cw = cw.min(area.width.saturating_sub(2) / 4).max(7);
    ch = ch.min(area.height.saturating_sub(2) / 4).max(4);

    let total_w = cw * 4;
    let total_h = ch * 4;
    let start_x = area.x + area.width.saturating_sub(total_w) / 2;
    let start_y = area.y + area.height.saturating_sub(total_h) / 2;

    let effective_mode = if params.layout.tier == LayoutTier::L0Compact || ch < 6 {
        GraphicsMode::TextOnly
    } else {
        params.graphics_mode
    };

    let pending_targets: &[u8] = match &params.view.phase {
        MatchPhase::SelectBattleTarget {
            pending_targets, ..
        } => pending_targets.as_slice(),
        _ => &[],
    };

    // Tight single-line FF9 slate/brass tabletop mat frame snugly enclosing the 4×4 board
    if start_x > area.x && start_y > area.y {
        let mat_rect = Rect::new(
            start_x.saturating_sub(1),
            start_y.saturating_sub(1),
            (total_w + 2).min((area.x + area.width).saturating_sub(start_x.saturating_sub(1))),
            (total_h + 2).min((area.y + area.height).saturating_sub(start_y.saturating_sub(1))),
        );
        if mat_rect.width >= 4 && mat_rect.height >= 4 {
            let mx0 = mat_rect.x;
            let mx1 = mat_rect.x + mat_rect.width - 1;
            let my0 = mat_rect.y;
            let my1 = mat_rect.y + mat_rect.height - 1;
            let mat_st = Style::default()
                .fg(params.theme.border_focus)
                .bg(params.theme.board_bg_alt);
            buf[(mx0, my0)].set_symbol("┌").set_style(mat_st);
            buf[(mx1, my0)].set_symbol("┐").set_style(mat_st);
            buf[(mx0, my1)].set_symbol("└").set_style(mat_st);
            buf[(mx1, my1)].set_symbol("┘").set_style(mat_st);
            for x in (mx0 + 1)..mx1 {
                buf[(x, my0)].set_symbol("─").set_style(mat_st);
                buf[(x, my1)].set_symbol("─").set_style(mat_st);
            }
            for y in (my0 + 1)..my1 {
                buf[(mx0, y)].set_symbol("│").set_style(mat_st);
                buf[(mx1, y)].set_symbol("│").set_style(mat_st);
            }
        }
    }

    let block_sprite = params.sprites.get("ui/block.px");

    for pos in 0..16u8 {
        let row = u16::from(pos / 4);
        let col = u16::from(pos % 4);
        let cell_rect = Rect::new(start_x + col * cw, start_y + row * ch, cw, ch);
        rects[pos as usize] = cell_rect;

        let is_cursor = (params.board_focused || params.inspect_mode) && params.cursor_pos == pos;
        let is_target = pending_targets.contains(&pos);
        let is_guide = params.guide_pos == Some(pos);
        let is_coach_best = params.coach_best_pos == Some(pos);
        let is_coach_played = params.coach_played_pos == Some(pos);
        let is_placed_flash = matches!(
            params.presenter.current(),
            Some(AnimStage::CardPlace { pos: p, .. }) if *p == pos
        );
        let is_upgrade_flash = matches!(
            params.presenter.current(),
            Some(AnimStage::TypeUpgradeFlash { pos: p, .. }) if *p == pos
        );

        let mat_bg = if (row + col).is_multiple_of(2) {
            params.theme.board_bg
        } else {
            params.theme.board_bg_alt
        };

        // Clear cell mat
        for y in cell_rect.y..(cell_rect.y + cell_rect.height) {
            for x in cell_rect.x..(cell_rect.x + cell_rect.width) {
                buf[(x, y)]
                    .set_symbol(" ")
                    .set_style(Style::default().bg(mat_bg));
            }
        }

        match params.view.board[pos as usize] {
            VisibleCell::Empty => {
                let empty_override = if is_guide || is_coach_best {
                    Some((
                        params.theme.arrow_gold,
                        if is_guide { "★ HERE" } else { "★ BEST" },
                    ))
                } else if is_coach_played {
                    Some((params.theme.blue_accent, "● PLAYED"))
                } else {
                    None
                };
                draw_empty_cell(
                    buf,
                    cell_rect,
                    pos,
                    is_cursor,
                    empty_override,
                    mat_bg,
                    params.theme,
                );
            }
            VisibleCell::Blocked => {
                draw_blocked_cell(
                    buf,
                    cell_rect,
                    block_sprite,
                    effective_mode,
                    is_cursor,
                    mat_bg,
                    params.theme,
                    params.locale,
                );
            }
            VisibleCell::Occupied(placed) => {
                let species = params.data.cards.get(placed.card.species_id);
                let sprite = species.and_then(|s| {
                    params
                        .sprites
                        .card_or_fallback(placed.card.species_id, &s.sprite_key)
                });
                let code = format!(
                    "{}{}{}{}",
                    placed.card.atk.hex_digit(),
                    placed.card.card_type.as_char(),
                    placed.card.pdef.hex_digit(),
                    placed.card.mdef.hex_digit()
                );
                let name = params.data.card_name(params.locale, placed.card.species_id);
                let highlight_border = if is_upgrade_flash || is_guide || is_coach_best {
                    Some(params.theme.arrow_gold)
                } else if is_coach_played {
                    Some(params.theme.blue_accent)
                } else if is_target {
                    Some(params.theme.warn)
                } else if is_cursor {
                    Some(params.theme.border_focus)
                } else if is_placed_flash {
                    Some(params.theme.accent)
                } else {
                    None
                };

                render_card_face(
                    buf,
                    cell_rect,
                    &CardFaceSpec {
                        sprite,
                        backdrop: CardBackdrop::from_owner(placed.owner),
                        arrows: placed.card.arrows,
                        code: &code,
                        label: name,
                        owner: Some(placed.owner),
                        highlight_border,
                        double_border: is_cursor
                            || is_target
                            || is_upgrade_flash
                            || is_guide
                            || is_coach_best
                            || is_coach_played,
                        graphics_mode: effective_mode,
                        squeeze: params.presenter.cell_squeeze(pos),
                    },
                    params.theme,
                );

                // Coach / Tutorial / Target badge on inner top row
                if is_coach_best && cell_rect.width >= 8 {
                    draw_centered_text(
                        buf,
                        cell_rect,
                        cell_rect.y + 1,
                        "★ BEST",
                        Style::default()
                            .fg(Color::Black)
                            .bg(params.theme.arrow_gold)
                            .add_modifier(Modifier::BOLD),
                    );
                } else if is_coach_played && cell_rect.width >= 8 {
                    draw_centered_text(
                        buf,
                        cell_rect,
                        cell_rect.y + 1,
                        "● MOVE",
                        Style::default()
                            .fg(Color::White)
                            .bg(params.theme.blue_accent)
                            .add_modifier(Modifier::BOLD),
                    );
                } else if is_guide && cell_rect.width >= 8 {
                    draw_centered_text(
                        buf,
                        cell_rect,
                        cell_rect.y + 1,
                        "★ TARGET",
                        Style::default()
                            .fg(Color::Black)
                            .bg(params.theme.arrow_gold)
                            .add_modifier(Modifier::BOLD),
                    );
                } else if is_target && cell_rect.width >= 7 {
                    let badge = if is_cursor { "⚔ TARGET" } else { "⚔" };
                    draw_centered_text(
                        buf,
                        cell_rect,
                        cell_rect.y + 1,
                        badge,
                        Style::default()
                            .fg(Color::Black)
                            .bg(params.theme.warn)
                            .add_modifier(Modifier::BOLD),
                    );
                }

                // Live battle clash countdown overlay (direct Buffer write — zero white bars!)
                if let Some((val, is_atk)) = params.presenter.battle_countdown(pos) {
                    let mid_y = cell_rect.y + cell_rect.height / 2;
                    let pill = if is_atk {
                        format!(" ⚔ {val:03} ")
                    } else {
                        format!(" ◈ {val:03} ")
                    };
                    let pill_bg = if is_atk {
                        params.theme.warn
                    } else {
                        params.theme.accent
                    };
                    let style = Style::default()
                        .fg(Color::Black)
                        .bg(pill_bg)
                        .add_modifier(Modifier::BOLD);
                    draw_centered_text(buf, cell_rect, mid_y, &pill, style);
                }
            }
        }
    }

    // Centered presentation overlays (CoinToss, Combo, TypeUpgrade, MatchBanner)
    let board_rect = Rect::new(start_x, start_y, total_w, total_h);
    render_presenter_overlay(buf, board_rect, params);

    rects
}

fn draw_empty_cell(
    buf: &mut Buffer,
    rect: Rect,
    pos: u8,
    is_cursor: bool,
    override_hl: Option<(Color, &str)>,
    mat_bg: Color,
    theme: &ThemePalette,
) {
    let (border_fg, use_double) = if let Some((col, _)) = override_hl {
        (col, true)
    } else if is_cursor {
        (theme.border_focus, true)
    } else {
        (theme.border_subtle, false)
    };
    let (tl, tr, bl, br, hz, vt) = if use_double {
        ("╔", "╗", "╚", "╝", "═", "║")
    } else {
        ("┌", "┐", "└", "┘", "─", "│")
    };
    let style = Style::default().fg(border_fg).bg(mat_bg);
    let x0 = rect.x;
    let x1 = rect.x + rect.width - 1;
    let y0 = rect.y;
    let y1 = rect.y + rect.height - 1;

    buf[(x0, y0)].set_symbol(tl).set_style(style);
    buf[(x1, y0)].set_symbol(tr).set_style(style);
    buf[(x0, y1)].set_symbol(bl).set_style(style);
    buf[(x1, y1)].set_symbol(br).set_style(style);
    for x in (x0 + 1)..x1 {
        buf[(x, y0)].set_symbol(hz).set_style(style);
        buf[(x, y1)].set_symbol(hz).set_style(style);
    }
    for y in (y0 + 1)..y1 {
        buf[(x0, y)].set_symbol(vt).set_style(style);
        buf[(x1, y)].set_symbol(vt).set_style(style);
    }

    let coord = format!("{}{}", (b'A' + (pos % 4)) as char, (pos / 4) + 1);
    let center_y = rect.y + rect.height / 2;
    if let Some((col, badge)) = override_hl {
        draw_centered_text(
            buf,
            rect,
            center_y,
            badge,
            Style::default()
                .fg(Color::Black)
                .bg(col)
                .add_modifier(Modifier::BOLD),
        );
        if rect.height >= 5 {
            draw_centered_text(
                buf,
                rect,
                center_y.saturating_sub(1),
                &coord,
                Style::default()
                    .fg(col)
                    .bg(mat_bg)
                    .add_modifier(Modifier::BOLD),
            );
        }
    } else if is_cursor {
        draw_centered_text(
            buf,
            rect,
            center_y,
            &format!("[{coord}]"),
            Style::default()
                .fg(theme.select_fg)
                .bg(mat_bg)
                .add_modifier(Modifier::BOLD),
        );
    } else {
        draw_centered_text(
            buf,
            rect,
            center_y,
            &coord,
            Style::default().fg(theme.border_subtle).bg(mat_bg),
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_blocked_cell(
    buf: &mut Buffer,
    rect: Rect,
    block_sprite: Option<&crate::renderer::px3::Sprite>,
    mode: GraphicsMode,
    is_cursor: bool,
    mat_bg: Color,
    theme: &ThemePalette,
    locale: Locale,
) {
    let border_fg = if is_cursor {
        theme.border_focus
    } else {
        theme.border_subtle
    };
    let style = Style::default().fg(border_fg).bg(mat_bg);
    let x0 = rect.x;
    let x1 = rect.x + rect.width - 1;
    let y0 = rect.y;
    let y1 = rect.y + rect.height - 1;
    buf[(x0, y0)].set_symbol("┌").set_style(style);
    buf[(x1, y0)].set_symbol("┐").set_style(style);
    buf[(x0, y1)].set_symbol("└").set_style(style);
    buf[(x1, y1)].set_symbol("┘").set_style(style);
    for x in (x0 + 1)..x1 {
        buf[(x, y0)].set_symbol("─").set_style(style);
        buf[(x, y1)].set_symbol("─").set_style(style);
    }
    for y in (y0 + 1)..y1 {
        buf[(x0, y)].set_symbol("│").set_style(style);
        buf[(x1, y)].set_symbol("│").set_style(style);
    }

    let inner = Rect::new(
        x0 + 1,
        y0 + 1,
        rect.width.saturating_sub(2),
        rect.height.saturating_sub(2),
    );
    if inner.width == 0 || inner.height == 0 {
        return;
    }

    if mode == GraphicsMode::Halfblock
        && let Some(sprite) = block_sprite
        && inner.height >= 3
    {
        render_sprite_halfblock(buf, inner, sprite, CardBackdrop::Solid(mat_bg), theme);
    } else {
        fill_backdrop(buf, inner, CardBackdrop::Dimmed, theme);
        let lbl = pick4(locale, "石墩", "石墩", "BLOCK", "石柱");
        draw_centered_text(
            buf,
            inner,
            inner.y + inner.height / 2,
            lbl,
            Style::default()
                .fg(theme.text_dim)
                .bg(theme.panel_bg_alt)
                .add_modifier(Modifier::BOLD),
        );
    }
}

fn render_presenter_overlay(buf: &mut Buffer, board_rect: Rect, params: &BoardRenderParams<'_>) {
    let Some(stage) = params.presenter.current() else {
        return;
    };

    match stage {
        AnimStage::CoinToss {
            first, elapsed_ms, ..
        } => {
            let p = stage.progress();
            let modal = centered_rect(board_rect, 34, 15);
            let title = pick4(
                params.locale,
                "先手硬币判定",
                "先手硬幣判定",
                "Coin Toss",
                "先攻コイントス",
            );
            let inner = render_ff9_panel(buf, modal, Some(title), true, params.theme);
            let show_owner = if p < 0.72 {
                if (elapsed_ms / 85).is_multiple_of(2) {
                    Owner::Player
                } else {
                    Owner::Opponent
                }
            } else {
                *first
            };
            let coin_key = match show_owner {
                Owner::Player => "ui/coin_player.px",
                Owner::Opponent => "ui/coin_enemy.px",
            };
            if params.graphics_mode == GraphicsMode::Halfblock
                && let Some(sprite) = params.sprites.get(coin_key)
                && inner.height >= 5
            {
                let art_rect = Rect::new(inner.x, inner.y, inner.width, inner.height - 2);
                render_sprite_halfblock(
                    buf,
                    art_rect,
                    sprite,
                    CardBackdrop::Solid(params.theme.panel_bg),
                    params.theme,
                );
            }
            let msg = if p >= 0.72 {
                match first {
                    Owner::Player => pick4(
                        params.locale,
                        "■ 蓝方先手！",
                        "■ 藍方先手！",
                        "■ BLUE GOES FIRST!",
                        "■ 青が先攻！",
                    ),
                    Owner::Opponent => pick4(
                        params.locale,
                        "◆ 红方先手！",
                        "◆ 紅方先手！",
                        "◆ RED GOES FIRST!",
                        "◆ 赤が先攻！",
                    ),
                }
            } else {
                "···"
            };
            draw_centered_text(
                buf,
                inner,
                inner.y + inner.height.saturating_sub(1),
                msg,
                Style::default()
                    .fg(params.theme.arrow_gold)
                    .bg(params.theme.panel_bg_alt)
                    .add_modifier(Modifier::BOLD),
            );
        }
        AnimStage::TypeUpgradeFlash { from, to, .. } => {
            let banner = centered_rect(board_rect, 32, 5);
            let inner = render_ff9_panel(buf, banner, None, true, params.theme);
            let msg = format!("★ TYPE UP!  {} → {} ★", from.as_char(), to.as_char());
            draw_centered_text(
                buf,
                inner,
                inner.y + inner.height / 2,
                &msg,
                Style::default()
                    .fg(params.theme.arrow_gold)
                    .bg(params.theme.panel_bg)
                    .add_modifier(Modifier::BOLD),
            );
        }
        AnimStage::CaptureFlip { combo_count, .. } if *combo_count > 0 => {
            let banner = centered_rect(board_rect, 30, 5);
            let inner = render_ff9_panel(buf, banner, None, true, params.theme);
            let msg = format!("★ C O M B O ! (×{combo_count}) ★");
            draw_centered_text(
                buf,
                inner,
                inner.y + inner.height / 2,
                &msg,
                Style::default()
                    .fg(params.theme.arrow_gold)
                    .bg(params.theme.panel_bg)
                    .add_modifier(Modifier::BOLD),
            );
        }
        AnimStage::MatchBanner { outcome, .. } => {
            let banner = centered_rect(board_rect, 38, 7);
            let inner = render_ff9_panel(buf, banner, None, true, params.theme);
            let (headline, color) = match outcome {
                MatchOutcome::PerfectSweep {
                    winner: Owner::Player,
                } => (
                    pick4(
                        params.locale,
                        "★ 10-0 完胜！PERFECT! ★",
                        "★ 10-0 完勝！PERFECT! ★",
                        "★ PERFECT 10-0 WIN! ★",
                        "★ パーフェクト 10-0 勝利！ ★",
                    ),
                    params.theme.arrow_gold,
                ),
                MatchOutcome::PerfectSweep {
                    winner: Owner::Opponent,
                } => (
                    pick4(
                        params.locale,
                        "完败 0-10 — PERFECT LOSS",
                        "完敗 0-10 — PERFECT LOSS",
                        "PERFECT LOSS (0-10)",
                        "完全敗北 (0-10)",
                    ),
                    params.theme.danger,
                ),
                MatchOutcome::PrizePick {
                    winner: Owner::Player,
                    ..
                } => (
                    pick4(
                        params.locale,
                        "★ 胜利！YOU WIN ★",
                        "★ 勝利！YOU WIN ★",
                        "★ YOU WIN! ★",
                        "★ 勝利！YOU WIN ★",
                    ),
                    params.theme.ok,
                ),
                MatchOutcome::PrizePick {
                    winner: Owner::Opponent,
                    ..
                } => (
                    pick4(
                        params.locale,
                        "战败 — YOU LOSE",
                        "戰敗 — YOU LOSE",
                        "YOU LOSE",
                        "敗北 — YOU LOSE",
                    ),
                    params.theme.danger,
                ),
                MatchOutcome::DrawRematch => (
                    pick4(
                        params.locale,
                        "平局！触发重赛 DRAW — REMATCH",
                        "平局！觸發重賽 DRAW — REMATCH",
                        "DRAW — REMATCH!",
                        "引き分け — 再戦！",
                    ),
                    params.theme.warn,
                ),
            };
            draw_centered_text(
                buf,
                inner,
                inner.y + inner.height / 2,
                headline,
                Style::default()
                    .fg(color)
                    .bg(params.theme.panel_bg)
                    .add_modifier(Modifier::BOLD),
            );
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_breakpoints_produce_exact_integer_cells() {
        let l3 = TabletopLayout::compute(Rect::new(0, 0, 160, 48));
        assert_eq!(l3.tier, LayoutTier::L3Cinema);
        assert_eq!((l3.cell_w, l3.cell_h), (22, 11));
        assert_eq!(l3.header.height, 1);
        assert_eq!(l3.footer.height, 1);

        let l2 = TabletopLayout::compute(Rect::new(0, 0, 120, 40));
        assert_eq!(l2.tier, LayoutTier::L2Desktop);
        assert_eq!((l2.cell_w, l2.cell_h), (16, 9));

        let l1 = TabletopLayout::compute(Rect::new(0, 0, 100, 30));
        assert_eq!(l1.tier, LayoutTier::L1Medium);
        assert_eq!((l1.cell_w, l1.cell_h), (12, 6));

        let l0 = TabletopLayout::compute(Rect::new(0, 0, 80, 24));
        assert_eq!(l0.tier, LayoutTier::L0Compact);
        assert_eq!((l0.cell_w, l0.cell_h), (9, 5));

        let tiny = TabletopLayout::compute(Rect::new(0, 0, 70, 20));
        assert_eq!(tiny.tier, LayoutTier::TooSmall);
    }
}
