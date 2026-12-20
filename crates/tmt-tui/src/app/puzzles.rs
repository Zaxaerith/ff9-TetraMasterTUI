// SPDX-License-Identifier: GPL-3.0-only
//! Official 16-Puzzle Endgame Lobby (`app/puzzles.rs`):
//! - Powered directly by `data.puzzles` (16 authored puzzles) & `tmt_core::PuzzleSession`
//! - Left categorized list (Easy / Medium / Hard + `★` solved badge)
//! - Right 3-section preview: Goal & Hint + Mini 4×4 Initial Board + Player Hand strip
//! - Bottom clickable `ButtonBar`

use crate::data::{Data, Locale, pick4};
use crate::input::PromptGlyphs;
use crate::storage::ProgressRecord;
use crate::theme::ThemePalette;
use crate::widgets::button_bar::{ButtonOrientation, ButtonSpec, HitRect, render_button_bar};
use crate::widgets::world_map::format_arrows_inline;
use crate::widgets::{
    draw_row_with_right_badge, draw_text_clipped, format_progress_bar, render_ff9_panel,
    render_royal_panel, wrap_text_width,
};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
};
use tmt_core::{Cell, Owner, PuzzleDifficulty, PuzzleGoal};

#[derive(Debug, Clone, Default)]
pub struct PuzzlesUi {
    pub cursor: usize,
    pub show_hint_preview: bool,
}

pub struct PuzzlesRenderOut {
    pub list_rects: Vec<(usize, HitRect)>,
    pub footer_buttons: Vec<HitRect>,
}

pub fn difficulty_label(diff: Option<PuzzleDifficulty>, locale: Locale) -> &'static str {
    match diff {
        Some(PuzzleDifficulty::Easy) => pick4(locale, "初级", "初級", "Easy", "初級"),
        Some(PuzzleDifficulty::Medium) => pick4(locale, "中级", "中級", "Medium", "中級"),
        Some(PuzzleDifficulty::Hard) => pick4(locale, "高难", "高難", "Hard", "上級"),
        None => pick4(locale, "标准", "標準", "Std", "標準"),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn render_puzzles_lobby(
    frame: &mut Frame,
    area: Rect,
    ui: &PuzzlesUi,
    progress: &ProgressRecord,
    data: &Data,
    locale: Locale,
    theme: &ThemePalette,
    glyphs: &PromptGlyphs,
) -> PuzzlesRenderOut {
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

    let puzzles = &data.puzzles.puzzles;
    let total = puzzles.len();
    let solved_count = puzzles
        .iter()
        .filter(|p| progress.solved_puzzles.contains(&p.id))
        .count();
    let cur = ui.cursor.min(total.saturating_sub(1));

    let left_w = (body.width * 44 / 100).clamp(32, 54).min(body.width);
    let left_rect = Rect::new(body.x, body.y, left_w, body.height);
    let right_rect = Rect::new(
        body.x + left_w,
        body.y,
        body.width.saturating_sub(left_w),
        body.height,
    );

    let mut list_rects = Vec::new();

    {
        let buf = frame.buffer_mut();

        // 1. Top 3-Row Royal Header
        let hi = render_royal_panel(
            buf,
            header,
            Some(pick4(
                locale,
                "官方 16 关残局大厅 · 精算死活挑战",
                "官方 16 關殘局大廳 · 精算死活挑戰",
                "16 Official Puzzles · Exact Endgame Lab",
                "公式パズル 16問 · 詰み筋チャレンジ",
            )),
            theme.panel_bg,
            theme.border_focus,
            theme,
        );
        let bar = format_progress_bar(solved_count, total.max(1), 16);
        let summary = format!(
            " ★ {}: {solved_count}/{total} {bar}  │  {}",
            pick4(locale, "已破解", "已破解", "Solved", "クリア済"),
            pick4(
                locale,
                "白吃 · 选序 · 1-hop 连锁 · 胜率精算 · 完胜收官",
                "白吃 · 選序 · 1-hop 連鎖 · 勝率精算 · 完勝收官",
                "Uncontested · Target Order · 1-Hop Combo · Win% · Perfect Sweep",
                "無防備奪取 · 選択順 · コンボ · 勝率計算 · 完全勝利"
            )
        );
        draw_text_clipped(
            buf,
            hi,
            hi.x,
            hi.y,
            &summary,
            Style::default()
                .fg(theme.arrow_gold)
                .bg(theme.panel_bg)
                .add_modifier(Modifier::BOLD),
        );

        // 2. Left Column: 16 Official Puzzles List
        let li = render_ff9_panel(
            buf,
            left_rect,
            Some(&format!(
                "{} ({}/{total})",
                data.text(locale, "ui.puzzles"),
                cur + 1
            )),
            true,
            theme,
        );
        let row_h: u16 = if li.height >= 24 { 2 } else { 1 };
        let vis = (li.height / row_h).max(1) as usize;
        let scroll = cur.saturating_sub(vis / 2).min(total.saturating_sub(vis));

        for row in 0..vis {
            let idx = scroll + row;
            if idx >= total {
                break;
            }
            let puz = &puzzles[idx];
            let y = li.y + (row as u16) * row_h;
            let r = Rect::new(li.x, y, li.width, row_h);
            list_rects.push((idx, r));

            let is_cur = idx == cur;
            let is_solved = progress.solved_puzzles.contains(&puz.id);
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
            let glyph = if is_solved { "★" } else { "●" };
            let title = data.text(locale, &puz.name_key);
            let diff_lbl = difficulty_label(puz.difficulty, locale);
            let diff_col = match puz.difficulty {
                Some(PuzzleDifficulty::Easy) => theme.ok,
                Some(PuzzleDifficulty::Medium) => theme.warn,
                Some(PuzzleDifficulty::Hard) => theme.danger,
                None => theme.accent,
            };
            let st = Style::default()
                .fg(if is_cur {
                    theme.select_fg
                } else if is_solved {
                    theme.ok
                } else {
                    theme.text
                })
                .bg(bg)
                .add_modifier(if is_cur {
                    Modifier::BOLD
                } else {
                    Modifier::empty()
                });
            draw_row_with_right_badge(
                buf,
                Rect::new(r.x, y, r.width, 1),
                r.x + 1,
                &format!("{ptr} {glyph} {:02}. {title}", idx + 1),
                st,
                &format!("[{diff_lbl}]"),
                Style::default()
                    .fg(if is_cur { theme.arrow_gold } else { diff_col })
                    .bg(bg)
                    .add_modifier(Modifier::BOLD),
            );
            if row_h >= 2 {
                let goal_short = match puz.goal {
                    PuzzleGoal::WinWithin { moves } => format!(
                        "{}: {moves}",
                        pick4(locale, "步数上限", "步數上限", "Max Moves", "手数制限")
                    ),
                    PuzzleGoal::WinRate { min_basis_points } => format!(
                        "{}: ≥{:.0}%",
                        pick4(locale, "胜率门槛", "勝率門檻", "Min Win%", "目標勝率"),
                        f64::from(min_basis_points) / 100.0
                    ),
                };
                draw_row_with_right_badge(
                    buf,
                    Rect::new(r.x, y + 1, r.width, 1),
                    r.x + 5,
                    &goal_short,
                    Style::default().fg(theme.text_dim).bg(bg),
                    if is_solved {
                        pick4(locale, "已通关", "已通關", "CLEARED", "クリア")
                    } else {
                        pick4(locale, "待挑战", "待挑戰", "OPEN", "未クリア")
                    },
                    Style::default()
                        .fg(if is_solved { theme.ok } else { theme.text_dim })
                        .bg(bg),
                );
            }
        }

        // 3. Right Column: 3-Section Dossier (Briefing & Hint + Mini 4×4 Board + Hand Preview)
        if let Some(puz) = puzzles.get(cur)
            && right_rect.width >= 26
            && right_rect.height >= 12
        {
            let upper_h = (right_rect.height * 42 / 100)
                .clamp(6, 12)
                .min(right_rect.height.saturating_sub(6));
            let upper_rect = Rect::new(right_rect.x, right_rect.y, right_rect.width, upper_h);
            let lower_rect = Rect::new(
                right_rect.x,
                right_rect.y + upper_h,
                right_rect.width,
                right_rect.height.saturating_sub(upper_h),
            );

            // 3A. Upper: Puzzle Briefing, Goal & Hint
            let ui_in = render_ff9_panel(
                buf,
                upper_rect,
                Some(&format!(
                    "#{:02} {}",
                    cur + 1,
                    data.text(locale, &puz.name_key)
                )),
                false,
                theme,
            );
            let goal_line = match puz.goal {
                PuzzleGoal::WinWithin { moves } => format!(
                    "▸ {}: {} ({moves})",
                    pick4(locale, "通关目标", "通關目標", "Goal", "目標"),
                    pick4(
                        locale,
                        "限定步数内击败红方",
                        "限定步數內擊敗紅方",
                        "Defeat Red within move limit",
                        "規定手数以内に赤を撃破"
                    )
                ),
                PuzzleGoal::WinRate { min_basis_points } => format!(
                    "▸ {}: ≥{:.0}% ({})",
                    pick4(locale, "通关目标", "通關目標", "Goal", "目標"),
                    f64::from(min_basis_points) / 100.0,
                    pick4(
                        locale,
                        "精确概率胜利",
                        "精確機率勝利",
                        "Exact probability win",
                        "期待勝率達成"
                    )
                ),
            };
            draw_text_clipped(
                buf,
                ui_in,
                ui_in.x + 1,
                ui_in.y,
                &goal_line,
                Style::default()
                    .fg(theme.arrow_gold)
                    .bg(theme.panel_bg)
                    .add_modifier(Modifier::BOLD),
            );

            let meta = format!(
                "▸ {}: {}  │  {}: {}  │  {}: {}",
                data.text(locale, "ui.difficulty"),
                difficulty_label(puz.difficulty, locale),
                data.text(locale, "ui.blocked_cells"),
                puz.position.blocked.len(),
                pick4(locale, "种子", "種子", "Seed", "シード"),
                puz.position.seed,
            );
            draw_text_clipped(
                buf,
                ui_in,
                ui_in.x + 1,
                ui_in.y + 1,
                &meta,
                Style::default().fg(theme.accent).bg(theme.panel_bg),
            );

            if ui.show_hint_preview {
                let hint_txt = puz
                    .hint_key
                    .as_deref()
                    .map(|k| data.text(locale, k))
                    .unwrap_or("—");
                let wrapped = wrap_text_width(
                    &format!(
                        "★ {}: {hint_txt}",
                        pick4(locale, "提示", "提示", "Hint", "ヒント")
                    ),
                    ui_in.width.saturating_sub(2) as usize,
                    4,
                );
                for (i, line) in wrapped.iter().enumerate() {
                    let y = ui_in.y + 3 + i as u16;
                    if y >= ui_in.y + ui_in.height {
                        break;
                    }
                    draw_text_clipped(
                        buf,
                        ui_in,
                        ui_in.x + 1,
                        y,
                        line,
                        Style::default().fg(theme.ok).bg(theme.panel_bg),
                    );
                }
            } else if ui_in.height >= 4 {
                draw_text_clipped(
                    buf,
                    ui_in,
                    ui_in.x + 1,
                    ui_in.y + 3,
                    pick4(
                        locale,
                        "▸ 提示已隐藏以防剧透 — 按 [H] 显示本关战术提示",
                        "▸ 提示已隱藏以防劇透 — 按 [H] 顯示本關戰術提示",
                        "▸ Hint hidden (spoiler-free) — press [H] to reveal.",
                        "▸ ネタバレ防止のためヒント非表示（[H]で表示）",
                    ),
                    Style::default().fg(theme.text_dim).bg(theme.panel_bg),
                );
            }

            // 3B. Lower: Mini 4×4 Initial Position & Player Hand Preview
            let li_in = render_ff9_panel(
                buf,
                lower_rect,
                Some(pick4(
                    locale,
                    "初始 4×4 局面与可用手牌",
                    "初始 4×4 局面與可用手牌",
                    "Initial 4×4 Position & Hand",
                    "初期盤面 4×4 ＆ 手札",
                )),
                false,
                theme,
            );
            if let Ok(state) = puz.start() {
                let board_w = 29u16.min(li_in.width);
                let cell_w = (board_w / 4).clamp(5, 7);
                let cell_h: u16 = if li_in.height >= 12 { 3 } else { 2 };
                let bx0 = li_in.x + 1;
                let by0 = li_in.y;

                for pos in 0..16u8 {
                    let r = u16::from(pos / 4);
                    let c = u16::from(pos % 4);
                    let cx = bx0 + c * cell_w;
                    let cy = by0 + r * cell_h;
                    if cy + cell_h > li_in.y + li_in.height || cx + cell_w > li_in.x + li_in.width {
                        continue;
                    }
                    let (txt, fg, bg) = match state.board()[pos as usize] {
                        Cell::Empty => (
                            format!("{}{}", (b'A' + (pos % 4)) as char, (pos / 4) + 1),
                            theme.text_dim,
                            theme.board_bg,
                        ),
                        Cell::Blocked => ("####".to_string(), theme.text_dim, theme.panel_bg_alt),
                        Cell::Occupied(p) => (
                            format!(
                                "{}{}",
                                if p.owner == Owner::Player {
                                    "■"
                                } else {
                                    "◆"
                                },
                                p.card.display_code()
                            ),
                            if p.owner == Owner::Player {
                                theme.blue_accent
                            } else {
                                theme.red_accent
                            },
                            if p.owner == Owner::Player {
                                theme.blue_dark
                            } else {
                                theme.red_dark
                            },
                        ),
                    };
                    let cr = Rect::new(
                        cx,
                        cy,
                        cell_w.saturating_sub(1),
                        cell_h.saturating_sub(1).max(1),
                    );
                    for ry in cr.y..(cr.y + cr.height) {
                        for rx in cr.x..(cr.x + cr.width) {
                            buf[(rx, ry)]
                                .set_symbol(" ")
                                .set_style(Style::default().bg(bg));
                        }
                    }
                    draw_text_clipped(
                        buf,
                        cr,
                        cr.x,
                        cr.y,
                        &txt,
                        Style::default().fg(fg).bg(bg).add_modifier(Modifier::BOLD),
                    );
                }

                // Hand list beside the mini board
                let hx = bx0 + cell_w * 4 + 2;
                if hx + 12 < li_in.x + li_in.width {
                    draw_text_clipped(
                        buf,
                        li_in,
                        hx,
                        li_in.y,
                        pick4(
                            locale,
                            "■ 蓝方可用手牌:",
                            "■ 藍方可用手牌:",
                            "■ Blue Hand:",
                            "■ 青の手札:",
                        ),
                        Style::default()
                            .fg(theme.blue_accent)
                            .bg(theme.panel_bg)
                            .add_modifier(Modifier::BOLD),
                    );
                    let mut row_y = li_in.y + 1;
                    for (slot, maybe) in state.hand(Owner::Player).iter().enumerate() {
                        if let Some(card) = maybe {
                            if row_y >= li_in.y + li_in.height {
                                break;
                            }
                            let line = format!(
                                "[{}] {} {} {}",
                                slot + 1,
                                card.display_code(),
                                format_arrows_inline(card.arrows),
                                data.card_name(locale, card.species_id)
                            );
                            draw_text_clipped(
                                buf,
                                li_in,
                                hx,
                                row_y,
                                &line,
                                Style::default().fg(theme.text).bg(theme.panel_bg),
                            );
                            row_y += 1;
                        }
                    }
                }
            }
        }
    }

    // 4. Bottom Clickable ButtonBar
    let specs = [
        ButtonSpec::new(
            pick4(
                locale,
                "[Enter] ★ 开始挑战",
                "[Enter] ★ 開始挑戰",
                "[Enter] ★ Start Puzzle",
                "[Enter] ★ 挑戦開始",
            ),
            theme.ok,
        ),
        ButtonSpec::new(
            pick4(
                locale,
                "[H] 显示/隐藏提示",
                "[H] 顯示/隱藏提示",
                "[H] Toggle Hint",
                "[H] ヒント切替",
            ),
            theme.arrow_gold,
        ),
        ButtonSpec::new(
            pick4(locale, "[T] 主题", "[T] 主題", "[T] Theme", "[T] テーマ"),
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
        0,
        true,
        ButtonOrientation::Horizontal,
        1,
        theme,
        glyphs,
    );

    PuzzlesRenderOut {
        list_rects,
        footer_buttons,
    }
}
