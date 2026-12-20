// SPDX-License-Identifier: GPL-3.0-only
//! Readable 5-slot hand strips with 3×3 mini 8-way arrow compasses (`widgets/hand.rs`)
//! and left-column opponent hand + live combat & battle log.

use crate::data::{Data, Locale, pick4};
use crate::renderer::halfblock::{CardBackdrop, GraphicsMode, render_sprite_halfblock};
use crate::renderer::sprite_loader::Sprites;
use crate::theme::ThemePalette;
use crate::widgets::{draw_text_clipped, render_ff9_panel};
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Modifier, Style},
};
use tmt_core::{Arrows, CardInstance, Direction, HAND_SIZE, Owner};

/// Format the 3 rows of a compact 3×3 8-way arrow compass (`↖↑↗` / `←·→` / `↙↓↘`).
pub fn format_arrow_compass(arrows: Arrows) -> [String; 3] {
    let g = |dir: Direction, ch: char| -> char { if arrows.contains(dir) { ch } else { '·' } };
    [
        format!(
            "{}{}{}",
            g(Direction::NW, '↖'),
            g(Direction::N, '↑'),
            g(Direction::NE, '↗')
        ),
        format!("{}·{}", g(Direction::W, '←'), g(Direction::E, '→')),
        format!(
            "{}{}{}",
            g(Direction::SW, '↙'),
            g(Direction::S, '↓'),
            g(Direction::SE, '↘')
        ),
    ]
}

/// Render the left column: PS1-homage opponent score + face-down `ui/card_back.px` strip
/// + optional mode guidance banner (Puzzle goal/hint or Tutorial instruction) + live battle log.
#[allow(clippy::too_many_arguments)]
pub fn render_left_column(
    buf: &mut Buffer,
    area: Rect,
    opp_owner: Owner,
    opp_score: u8,
    opp_hand_count: u8,
    opp_label: &str,
    mode_banner: Option<(&str, &[String])>,
    battle_log: &[String],
    thinking_msg: Option<&str>,
    sprites: &Sprites,
    graphics_mode: GraphicsMode,
    locale: Locale,
    theme: &ThemePalette,
) {
    if area.width < 10 || area.height < 8 {
        return;
    }

    let use_pixel_backs = graphics_mode == GraphicsMode::Halfblock
        && area.width >= 22
        && area.height >= 16
        && sprites.get("ui/card_back.px").is_some();

    let opp_h = if use_pixel_backs {
        8u16
    } else {
        (u16::from(opp_hand_count).max(1) + 4)
            .min(area.height / 2)
            .max(6)
    };
    let opp_rect = Rect::new(area.x, area.y, area.width, opp_h);
    let mut next_y = area.y + opp_h;

    let opp_glyph = match opp_owner {
        Owner::Player => "■",
        Owner::Opponent => "◆",
    };
    let opp_title = format!("{opp_glyph} {opp_label}");
    let opp_inner = render_ff9_panel(buf, opp_rect, Some(&opp_title), false, theme);
    let badge_color = match opp_owner {
        Owner::Player => theme.blue_accent,
        Owner::Opponent => theme.red_accent,
    };

    // PS1-style prominent opponent score + remaining hand count strip
    if opp_inner.height >= 1 {
        let score_line = format!(
            " {opp_glyph} {}: {opp_score}   {} {opp_hand_count}/5",
            pick4(locale, "比分", "比分", "SCORE", "得点"),
            pick4(locale, "手牌", "手牌", "Hand", "手札"),
        );
        for x in opp_inner.x..(opp_inner.x + opp_inner.width) {
            buf[(x, opp_inner.y)]
                .set_symbol(" ")
                .set_style(Style::default().bg(theme.panel_bg_alt));
        }
        draw_text_clipped(
            buf,
            opp_inner,
            opp_inner.x,
            opp_inner.y,
            &score_line,
            Style::default()
                .fg(badge_color)
                .bg(theme.panel_bg_alt)
                .add_modifier(Modifier::BOLD),
        );
    }

    let cards_area = Rect::new(
        opp_inner.x,
        opp_inner.y + 1,
        opp_inner.width,
        opp_inner.height.saturating_sub(1),
    );

    if use_pixel_backs
        && let Some(back_sprite) = sprites.get("ui/card_back.px")
        && cards_area.height >= 4
    {
        let slot_w = (cards_area.width / 5).clamp(4, 6);
        let total_w = slot_w * 5;
        let sx = cards_area.x + cards_area.width.saturating_sub(total_w) / 2;
        let card_h = cards_area.height.min(5);
        for i in 0..HAND_SIZE {
            let rx = sx + (i as u16) * slot_w;
            let r = Rect::new(rx, cards_area.y, slot_w.saturating_sub(1).max(3), card_h);
            if (i as u8) < opp_hand_count {
                render_sprite_halfblock(
                    buf,
                    r,
                    back_sprite,
                    CardBackdrop::from_owner(opp_owner),
                    theme,
                );
            } else {
                for y in r.y..(r.y + r.height) {
                    for x in r.x..(r.x + r.width) {
                        buf[(x, y)]
                            .set_symbol("·")
                            .set_style(Style::default().fg(theme.border_subtle).bg(theme.panel_bg));
                    }
                }
            }
        }
    } else {
        for i in 0..HAND_SIZE {
            let y = cards_area.y + i as u16;
            if y >= cards_area.y + cards_area.height {
                break;
            }
            let present = (i as u8) < opp_hand_count;
            let line = if present {
                format!(
                    " {} #{}  {}",
                    opp_glyph,
                    i + 1,
                    pick4(locale, "[暗牌]", "[暗牌]", "[Hidden]", "[伏せ札]")
                )
            } else {
                format!(" · #{}  ---", i + 1)
            };
            let style = if present {
                Style::default().fg(badge_color).bg(theme.panel_bg)
            } else {
                Style::default().fg(theme.text_dim).bg(theme.panel_bg)
            };
            draw_text_clipped(buf, cards_area, cards_area.x, y, &line, style);
        }
    }

    // Optional Puzzle / Tutorial / Daily mode guidance panel
    if let Some((banner_title, lines)) = mode_banner
        && !lines.is_empty()
    {
        let rem_h = (area.y + area.height).saturating_sub(next_y);
        if rem_h >= 8 {
            let bh = ((lines.len() as u16) + 2)
                .min(rem_h.saturating_sub(5))
                .max(4);
            let banner_rect = Rect::new(area.x, next_y, area.width, bh);
            next_y += bh;
            let bi = render_ff9_panel(buf, banner_rect, Some(banner_title), true, theme);
            for (i, line) in lines.iter().enumerate() {
                let y = bi.y + i as u16;
                if y >= bi.y + bi.height {
                    break;
                }
                let col = if line.starts_with('★') || line.starts_with('▸') {
                    theme.arrow_gold
                } else if line.starts_with('!') {
                    theme.warn
                } else {
                    theme.text
                };
                draw_text_clipped(
                    buf,
                    bi,
                    bi.x,
                    y,
                    line,
                    Style::default().fg(col).bg(theme.panel_bg),
                );
            }
        }
    }

    let log_rect = Rect::new(
        area.x,
        next_y,
        area.width,
        (area.y + area.height).saturating_sub(next_y),
    );
    if log_rect.height < 4 {
        return;
    }

    let log_title = pick4(
        locale,
        "实时战况日志",
        "即時戰況日誌",
        "Battle Log",
        "戦況ログ",
    );
    let log_inner = render_ff9_panel(buf, log_rect, Some(log_title), false, theme);
    if log_inner.height == 0 {
        return;
    }

    let reserve_status = u16::from(thinking_msg.is_some());
    let log_lines_avail = log_inner.height.saturating_sub(reserve_status) as usize;
    let start_idx = battle_log.len().saturating_sub(log_lines_avail);

    for (row_idx, entry) in battle_log[start_idx..].iter().enumerate() {
        let y = log_inner.y + row_idx as u16;
        let color = if entry.contains("COMBO") || entry.contains("TYPE UP") || entry.contains('★')
        {
            theme.arrow_gold
        } else if entry.contains("⚔") {
            theme.warn
        } else {
            theme.text
        };
        draw_text_clipped(
            buf,
            log_inner,
            log_inner.x,
            y,
            entry,
            Style::default().fg(color).bg(theme.panel_bg),
        );
    }

    if let Some(msg) = thinking_msg {
        let y = log_inner.y + log_inner.height.saturating_sub(1);
        draw_text_clipped(
            buf,
            log_inner,
            log_inner.x,
            y,
            msg,
            Style::default()
                .fg(theme.accent)
                .bg(theme.panel_bg_alt)
                .add_modifier(Modifier::BOLD),
        );
    }
}

/// Render the player's 5-slot readable hand strip with 3×3 mini arrow compasses and return `[Rect; 5]`.
#[allow(clippy::too_many_arguments)]
pub fn render_player_hand(
    buf: &mut Buffer,
    area: Rect,
    owner: Owner,
    hand: &[Option<CardInstance>; HAND_SIZE],
    selected_slot: usize,
    hand_focused: bool,
    locked_slot: Option<usize>,
    guide_slot: Option<usize>,
    data: &Data,
    locale: Locale,
    theme: &ThemePalette,
) -> [Rect; HAND_SIZE] {
    let mut rects = [Rect::default(); HAND_SIZE];
    if area.width < 12 || area.height < 6 {
        return rects;
    }

    let glyph = match owner {
        Owner::Player => "■",
        Owner::Opponent => "◆",
    };
    let rem = hand.iter().flatten().count();
    let title = format!(
        "{} {} ({})",
        glyph,
        pick4(locale, "手牌", "手牌", "Hand", "手札"),
        rem
    );
    let inner = render_ff9_panel(buf, area, Some(&title), hand_focused, theme);
    if inner.height < 5 {
        return rects;
    }

    // Use 3 rows per slot when inner.height >= 15 (showing full 3×3 arrow compass!), else 1-2 rows
    let slot_h: u16 = if inner.height >= 15 {
        3
    } else if inner.height >= 10 {
        2
    } else {
        1
    };

    for (slot, maybe_card) in hand.iter().enumerate() {
        let y0 = inner.y + (slot as u16) * slot_h;
        if y0 >= inner.y + inner.height {
            break;
        }
        let h = slot_h.min((inner.y + inner.height).saturating_sub(y0));
        let slot_rect = Rect::new(inner.x, y0, inner.width, h);
        rects[slot] = slot_rect;

        let is_selected = slot == selected_slot;
        let is_locked = locked_slot == Some(slot);
        let is_guided = guide_slot == Some(slot);
        let bg = if is_locked || (is_selected && hand_focused) {
            theme.select_bg
        } else if is_guided {
            theme.blue_dark
        } else if slot.is_multiple_of(2) {
            theme.panel_bg
        } else {
            theme.panel_bg_alt
        };

        for y in slot_rect.y..(slot_rect.y + slot_rect.height) {
            for x in slot_rect.x..(slot_rect.x + slot_rect.width) {
                buf[(x, y)]
                    .set_symbol(" ")
                    .set_style(Style::default().bg(bg));
            }
        }

        let cursor_mark = if is_locked || is_guided {
            "★"
        } else if is_selected && hand_focused {
            "☞"
        } else if is_selected {
            "▸"
        } else {
            " "
        };

        match maybe_card {
            None => {
                let empty_str = format!("  {} [---]", slot + 1);
                draw_text_clipped(
                    buf,
                    slot_rect,
                    slot_rect.x,
                    y0,
                    &empty_str,
                    Style::default().fg(theme.text_dim).bg(bg),
                );
            }
            Some(card) => {
                let name = data.card_name(locale, card.species_id);
                let code = card.display_code();
                let compass = format_arrow_compass(card.arrows);

                let name_style = Style::default()
                    .fg(if is_selected {
                        theme.select_fg
                    } else {
                        theme.text
                    })
                    .bg(bg)
                    .add_modifier(if is_selected {
                        Modifier::BOLD
                    } else {
                        Modifier::empty()
                    });
                let arrow_style = Style::default()
                    .fg(theme.arrow_gold)
                    .bg(bg)
                    .add_modifier(Modifier::BOLD);
                let code_style = Style::default()
                    .fg(match owner {
                        Owner::Player => theme.blue_accent,
                        Owner::Opponent => theme.red_accent,
                    })
                    .bg(bg)
                    .add_modifier(Modifier::BOLD);

                if h >= 3 {
                    // Row 0: cursor + compass top + name
                    buf.set_string(slot_rect.x, y0, cursor_mark, name_style);
                    buf.set_string(slot_rect.x + 2, y0, &compass[0], arrow_style);
                    draw_text_clipped(
                        buf,
                        slot_rect,
                        slot_rect.x + 6,
                        y0,
                        &format!("{:03} {}", card.species_id + 1, name),
                        name_style,
                    );
                    // Row 1: compass mid + PTDM code
                    buf.set_string(slot_rect.x + 2, y0 + 1, &compass[1], arrow_style);
                    draw_text_clipped(
                        buf,
                        slot_rect,
                        slot_rect.x + 6,
                        y0 + 1,
                        &format!("[{code}]  {}", if is_locked { "LOCKED" } else { "" }),
                        code_style,
                    );
                    // Row 2: compass bottom
                    buf.set_string(slot_rect.x + 2, y0 + 2, &compass[2], arrow_style);
                } else if h == 2 {
                    draw_text_clipped(
                        buf,
                        slot_rect,
                        slot_rect.x,
                        y0,
                        &format!("{cursor_mark} {} {name}", slot + 1),
                        name_style,
                    );
                    draw_text_clipped(
                        buf,
                        slot_rect,
                        slot_rect.x + 2,
                        y0 + 1,
                        &format!("{code} {}", compass[0]),
                        code_style,
                    );
                } else {
                    draw_text_clipped(
                        buf,
                        slot_rect,
                        slot_rect.x,
                        y0,
                        &format!("{cursor_mark}{} {code} {name}", slot + 1),
                        name_style,
                    );
                }
            }
        }
    }

    rects
}
