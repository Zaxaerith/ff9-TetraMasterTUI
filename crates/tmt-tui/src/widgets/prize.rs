// SPDX-License-Identifier: GPL-3.0-only
//! Post-match Prize Pick / Perfect 10-0 Sweep / Rematch dual-column modal (`widgets/prize.rs`).
//!
//! Supports both Player (Blue) victories and Local 2P Opponent (Red) victories.

use crate::data::{Data, Locale, pick4};
use crate::input::PromptGlyphs;
use crate::renderer::halfblock::{CardBackdrop, GraphicsMode};
use crate::renderer::sprite_loader::Sprites;
use crate::theme::ThemePalette;
use crate::widgets::button_bar::{ButtonOrientation, ButtonSpec, HitRect, render_button_bar};
use crate::widgets::card_detail::render_showcase_card;
use crate::widgets::hand::format_arrow_compass;
use crate::widgets::{centered_rect, draw_centered_text, draw_text_clipped, render_ff9_panel};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
};
use tmt_core::{CardInstance, MatchOutcome, Owner};

pub struct PrizeOption {
    pub board_pos: u8,
    pub card: CardInstance,
}

pub struct PrizeRenderResult {
    pub option_rects: Vec<HitRect>,
    pub button_rects: Vec<HitRect>,
}

#[allow(clippy::too_many_arguments)]
pub fn render_prize_overlay(
    frame: &mut Frame,
    area: Rect,
    outcome: &MatchOutcome,
    score: [u8; 2],
    options: &[PrizeOption],
    selected_idx: usize,
    button_cursor: usize,
    claimed: bool,
    is_local_2p: bool,
    is_career: bool,
    data: &Data,
    sprites: &Sprites,
    locale: Locale,
    theme: &ThemePalette,
    glyphs: &PromptGlyphs,
    graphics_mode: GraphicsMode,
) -> PrizeRenderResult {
    let modal = centered_rect(area, area.width.min(78), area.height.min(26));
    let can_pick = match outcome {
        MatchOutcome::PrizePick { winner, .. } => {
            !claimed && !options.is_empty() && (*winner == Owner::Player || is_local_2p)
        }
        _ => false,
    };

    let title = match outcome {
        MatchOutcome::PerfectSweep {
            winner: Owner::Player,
        } => pick4(
            locale,
            "★ 10-0 完胜！夺取全部敌方卡牌 ★",
            "★ 10-0 完勝！奪取全部敵方卡牌 ★",
            "★ PERFECT 10-0! CLAIM ALL OPPONENT CARDS ★",
            "★ パーフェクト 10-0！全カード獲得 ★",
        ),
        MatchOutcome::PerfectSweep {
            winner: Owner::Opponent,
        } if is_local_2p => pick4(
            locale,
            "★ 红方 10-0 完胜！PERFECT SWEEP ★",
            "★ 紅方 10-0 完勝！PERFECT SWEEP ★",
            "★ RED PERFECT 10-0 SWEEP! ★",
            "★ 赤パーフェクト 10-0 勝利！ ★",
        ),
        MatchOutcome::PrizePick {
            winner: Owner::Player,
            ..
        } if can_pick => pick4(
            locale,
            "■ 蓝方胜利！请选择 1 张战利品卡牌",
            "■ 藍方勝利！請選擇 1 張戰利品卡牌",
            "■ BLUE WINS! Choose 1 Prize Card",
            "■ 青の勝利！獲得カードを1枚選択",
        ),
        MatchOutcome::PrizePick {
            winner: Owner::Opponent,
            ..
        } if can_pick => pick4(
            locale,
            "◆ 红方胜利！请选择 1 张战利品卡牌",
            "◆ 紅方勝利！請選擇 1 張戰利品卡牌",
            "◆ RED WINS! Choose 1 Prize Card",
            "◆ 赤の勝利！獲得カードを1枚選択",
        ),
        MatchOutcome::PrizePick { .. } if claimed => pick4(
            locale,
            "战利品结算完成！",
            "戰利品結算完成！",
            "Prize Settled!",
            "カード獲得完了！",
        ),
        MatchOutcome::DrawRematch => pick4(
            locale,
            "平局 — 规则触发重赛！",
            "平局 — 規則觸發重賽！",
            "DRAW — Rematch Required!",
            "引き分け — 再戦！",
        ),
        _ => pick4(
            locale,
            "对局结束 — 败北",
            "對局結束 — 敗北",
            "Match Complete — Defeat",
            "対戦終了 — 敗北",
        ),
    };

    let buf = frame.buffer_mut();
    let inner = render_ff9_panel(buf, modal, Some(title), true, theme);
    let mut option_rects = Vec::new();

    let score_line = format!(
        "■ {}  {}  :  {}  {} ◆",
        pick4(locale, "蓝方", "藍方", "BLUE", "青"),
        score[0],
        score[1],
        pick4(locale, "红方", "紅方", "RED", "赤"),
    );
    draw_centered_text(
        buf,
        inner,
        inner.y,
        &score_line,
        Style::default()
            .fg(theme.arrow_gold)
            .bg(theme.panel_bg)
            .add_modifier(Modifier::BOLD),
    );

    let body_y = inner.y + 2;
    let footer_h = 3u16;
    let body_h = inner.height.saturating_sub(footer_h + 2);

    if !options.is_empty() && body_h >= 6 {
        let left_w = inner.width / 2;
        let left_rect = Rect::new(inner.x, body_y, left_w, body_h);
        let right_rect = Rect::new(
            inner.x + left_w + 1,
            body_y,
            inner.width.saturating_sub(left_w + 1),
            body_h,
        );

        let row_h: u16 = if body_h >= (options.len() as u16) * 3 {
            3
        } else {
            1
        };
        for (idx, opt) in options.iter().enumerate() {
            let y = left_rect.y + (idx as u16) * row_h;
            if y >= left_rect.y + left_rect.height {
                break;
            }
            let h = row_h.min((left_rect.y + left_rect.height).saturating_sub(y));
            let r = Rect::new(left_rect.x, y, left_rect.width, h);
            option_rects.push(r);

            let selected = idx == selected_idx;
            let bg = if selected {
                theme.select_bg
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
            let name = data.card_name(locale, opt.card.species_id);
            let code = opt.card.display_code();
            let compass = format_arrow_compass(opt.card.arrows);
            let mark = if selected { "☞" } else { " " };
            let st = Style::default()
                .fg(if selected {
                    theme.select_fg
                } else {
                    theme.text
                })
                .bg(bg)
                .add_modifier(if selected {
                    Modifier::BOLD
                } else {
                    Modifier::empty()
                });
            if h >= 3 {
                buf.set_string(r.x + 1, y, mark, st);
                buf.set_string(
                    r.x + 3,
                    y,
                    &compass[0],
                    Style::default().fg(theme.arrow_gold).bg(bg),
                );
                draw_text_clipped(
                    buf,
                    r,
                    r.x + 7,
                    y,
                    &format!("#{:03} {name}", opt.card.species_id + 1),
                    st,
                );
                buf.set_string(
                    r.x + 3,
                    y + 1,
                    &compass[1],
                    Style::default().fg(theme.arrow_gold).bg(bg),
                );
                draw_text_clipped(
                    buf,
                    r,
                    r.x + 7,
                    y + 1,
                    &format!("PTDM: {code}"),
                    Style::default().fg(theme.accent).bg(bg),
                );
                buf.set_string(
                    r.x + 3,
                    y + 2,
                    &compass[2],
                    Style::default().fg(theme.arrow_gold).bg(bg),
                );
            } else {
                draw_text_clipped(
                    buf,
                    r,
                    r.x + 1,
                    y,
                    &format!("{mark} #{:03} {name} [{code}]", opt.card.species_id + 1),
                    st,
                );
            }
        }

        if let Some(opt) = options.get(selected_idx) {
            let card_h = right_rect.height.min(16);
            let card_w = (card_h * 8 / 5).min(right_rect.width).max(10);
            let cx = right_rect.x + right_rect.width.saturating_sub(card_w) / 2;
            let cy = right_rect.y + right_rect.height.saturating_sub(card_h) / 2;
            let code = opt.card.display_code();
            let winner_is_red = matches!(
                outcome,
                MatchOutcome::PrizePick {
                    winner: Owner::Opponent,
                    ..
                }
            );
            render_showcase_card(
                buf,
                Rect::new(cx, cy, card_w, card_h),
                opt.card.species_id,
                opt.card.arrows,
                &code,
                if winner_is_red {
                    CardBackdrop::Blue
                } else {
                    CardBackdrop::Red
                },
                Some(if winner_is_red {
                    Owner::Player
                } else {
                    Owner::Opponent
                }),
                data,
                sprites,
                locale,
                theme,
                graphics_mode,
            );
        }
    }

    let footer_rect = Rect::new(
        inner.x,
        inner.y + inner.height.saturating_sub(footer_h),
        inner.width,
        footer_h,
    );

    let button_rects = if can_pick {
        let btns = [ButtonSpec::new(
            pick4(
                locale,
                "[Enter] 夺取此卡",
                "[Enter] 奪取此卡",
                "[Enter] Claim Card",
                "[Enter] このカードを獲得",
            ),
            theme.ok,
        )];
        render_button_bar(
            frame,
            footer_rect,
            &btns,
            0,
            true,
            ButtonOrientation::Horizontal,
            2,
            theme,
            glyphs,
        )
    } else {
        let back_lbl = if is_career {
            pick4(
                locale,
                "[Esc] 返回盖亚世界",
                "[Esc] 返回蓋亞世界",
                "[Esc] Return to Gaia",
                "[Esc] ガイアへ戻る",
            )
        } else {
            pick4(
                locale,
                "[Esc] 返回大厅",
                "[Esc] 返回大廳",
                "[Esc] Return to Hub",
                "[Esc] ハブへ戻る",
            )
        };
        let btns = [
            ButtonSpec::new(
                pick4(
                    locale,
                    "[Enter] 再来一局",
                    "[Enter] 再來一局",
                    "[Enter] Rematch",
                    "[Enter] もう一戦",
                ),
                theme.accent,
            ),
            ButtonSpec::new(back_lbl, theme.border),
        ];
        render_button_bar(
            frame,
            footer_rect,
            &btns,
            button_cursor,
            true,
            ButtonOrientation::Horizontal,
            2,
            theme,
            glyphs,
        )
    };

    PrizeRenderResult {
        option_rects,
        button_rects,
    }
}
