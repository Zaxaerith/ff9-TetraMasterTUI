// SPDX-License-Identifier: GPL-3.0-only
//! Modular TUI widgets, CJK-safe (`unicode-width`) text truncation & centering,
//! OSC 52 terminal clipboard encoding, FF9 classic stone/slate beveled menu panel framing,
//! and Contract 4 banned-symbol guard.

pub mod binder;
pub mod board;
pub mod button_bar;
pub mod card_detail;
pub mod hand;
pub mod prize;
pub mod world_map;

use crate::theme::ThemePalette;
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Modifier, Style},
};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// Characters banned by Contract 4 due to inconsistent width/overlap in Windows Terminal.
#[cfg(test)]
#[allow(dead_code)]
pub const BANNED_SYMBOLS: [char; 6] = ['♦', '♠', '♥', '♣', '❖', '✦'];

/// Truncate a UTF-8 string so its terminal display width never exceeds `max_width` columns.
pub fn truncate_width(s: &str, max_width: usize) -> String {
    if max_width == 0 {
        return String::new();
    }
    let mut out = String::new();
    let mut width = 0;
    for ch in s.chars() {
        let cw = ch.width().unwrap_or(0);
        if width + cw > max_width {
            break;
        }
        out.push(ch);
        width += cw;
    }
    out
}

/// Truncate a UTF-8 string with a trailing `…` if it exceeds `max_width` display columns.
pub fn truncate_ellipsis(s: &str, max_width: usize) -> String {
    if s.width() <= max_width {
        return s.to_string();
    }
    if max_width <= 1 {
        return truncate_width(s, max_width);
    }
    let mut out = truncate_width(s, max_width - 1);
    out.push('…');
    out
}

/// Draw a single line of text horizontally centered inside `area` at row `y`,
/// strictly clipped to `area.width` using `unicode-width`.
pub fn draw_centered_text(buf: &mut Buffer, area: Rect, y: u16, text: &str, style: Style) {
    if area.width == 0 || y < area.y || y >= area.y + area.height {
        return;
    }
    let clipped = truncate_width(text, area.width as usize);
    let text_w = clipped.width() as u16;
    let x = area.x + area.width.saturating_sub(text_w) / 2;
    buf.set_string(x, y, clipped, style);
}

/// Draw left-aligned clipped text inside `area` at `(x, y)`.
pub fn draw_text_clipped(buf: &mut Buffer, area: Rect, x: u16, y: u16, text: &str, style: Style) {
    if area.width == 0 || y < area.y || y >= area.y + area.height || x >= area.x + area.width {
        return;
    }
    let max_w = (area.x + area.width).saturating_sub(x) as usize;
    let clipped = truncate_ellipsis(text, max_w);
    buf.set_string(x, y, clipped, style);
}

/// Pure-Rust standard Base64 encoder (RFC 4648) for OSC 52 terminal clipboard copy.
#[allow(dead_code)]
pub fn encode_base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0];
        let b1 = if chunk.len() > 1 { chunk[1] } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] } else { 0 };
        let n = (u32::from(b0) << 16) | (u32::from(b1) << 8) | u32::from(b2);
        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Format an ANSI OSC 52 clipboard write sequence (`\x1b]52;c;<base64>\x07`).
pub fn format_osc52_clipboard(text: &str) -> String {
    format!("\x1b]52;c;{}\x07", encode_base64(text.as_bytes()))
}

/// Write `text` to the host terminal clipboard via OSC 52.
pub fn copy_to_clipboard(text: &str) -> std::io::Result<()> {
    use std::io::Write;
    let seq = format_osc52_clipboard(text);
    let mut out = std::io::stdout();
    out.write_all(seq.as_bytes())?;
    out.flush()
}

pub use crate::app::modes::wrap_text_width;

/// Draw an FF9 PS1-inspired classic slate/parchment beveled menu panel directly into `buf`
/// and return the usable inner `Rect`.
pub fn render_ff9_panel(
    buf: &mut Buffer,
    area: Rect,
    title: Option<&str>,
    focused: bool,
    theme: &ThemePalette,
) -> Rect {
    if area.width == 0 || area.height == 0 {
        return Rect::default();
    }

    let hi_border = if focused {
        theme.border_focus
    } else {
        theme.border
    };
    let lo_border = if focused {
        theme.border
    } else {
        theme.border_subtle
    };

    let fill = Style::default().fg(theme.text).bg(theme.panel_bg);
    for y in area.y..(area.y + area.height) {
        for x in area.x..(area.x + area.width) {
            buf[(x, y)].set_symbol(" ").set_style(fill);
        }
    }

    if area.width < 2 || area.height < 2 {
        return area;
    }

    let x0 = area.x;
    let x1 = area.x + area.width - 1;
    let y0 = area.y;
    let y1 = area.y + area.height - 1;

    let top_style = Style::default().fg(hi_border).bg(theme.panel_bg);
    let bot_style = Style::default().fg(lo_border).bg(theme.panel_bg);

    let (tl, tr, bl, br) = if focused {
        ("╔", "╗", "╚", "╝")
    } else {
        ("┌", "┐", "└", "┘")
    };
    let hz = if focused { "═" } else { "─" };
    let vt = if focused { "║" } else { "│" };

    buf[(x0, y0)].set_symbol(tl).set_style(top_style);
    buf[(x1, y0)].set_symbol(tr).set_style(top_style);
    buf[(x0, y1)].set_symbol(bl).set_style(bot_style);
    buf[(x1, y1)].set_symbol(br).set_style(bot_style);

    for x in (x0 + 1)..x1 {
        buf[(x, y0)].set_symbol(hz).set_style(top_style);
        buf[(x, y1)].set_symbol(hz).set_style(bot_style);
    }

    for y in (y0 + 1)..y1 {
        buf[(x0, y)].set_symbol(vt).set_style(top_style);
        buf[(x1, y)].set_symbol(vt).set_style(bot_style);
    }

    if let Some(title) = title
        && area.width >= 6
    {
        let max_t = area.width.saturating_sub(6) as usize;
        let label = if focused {
            format!(" ╡ {} ╞ ", truncate_ellipsis(title, max_t))
        } else {
            format!(" {} ", truncate_ellipsis(title, max_t + 2))
        };
        let title_style = Style::default()
            .fg(if focused { theme.accent } else { theme.text })
            .bg(theme.panel_bg)
            .add_modifier(Modifier::BOLD);
        buf.set_string(x0 + 2, y0, label, title_style);
    }

    Rect::new(
        x0 + 1,
        y0 + 1,
        area.width.saturating_sub(2),
        area.height.saturating_sub(2),
    )
}

/// Draw a royal double-bordered (`╔═╗║╚═╝`) header/banner frame with engraved `╡ Title ╞`
/// ornament directly into `buf` and return the inner `Rect`.
pub fn render_royal_panel(
    buf: &mut Buffer,
    area: Rect,
    title: Option<&str>,
    bg_color: ratatui::style::Color,
    border_color: ratatui::style::Color,
    theme: &ThemePalette,
) -> Rect {
    if area.width == 0 || area.height == 0 {
        return Rect::default();
    }
    let fill = Style::default().fg(theme.text).bg(bg_color);
    for y in area.y..(area.y + area.height) {
        for x in area.x..(area.x + area.width) {
            buf[(x, y)].set_symbol(" ").set_style(fill);
        }
    }
    if area.width < 2 || area.height < 2 {
        return area;
    }
    let x0 = area.x;
    let x1 = area.x + area.width - 1;
    let y0 = area.y;
    let y1 = area.y + area.height - 1;
    let b_style = Style::default().fg(border_color).bg(bg_color);

    buf[(x0, y0)].set_symbol("╔").set_style(b_style);
    buf[(x1, y0)].set_symbol("╗").set_style(b_style);
    buf[(x0, y1)].set_symbol("╚").set_style(b_style);
    buf[(x1, y1)].set_symbol("╝").set_style(b_style);
    for x in (x0 + 1)..x1 {
        buf[(x, y0)].set_symbol("═").set_style(b_style);
        buf[(x, y1)].set_symbol("═").set_style(b_style);
    }
    for y in (y0 + 1)..y1 {
        buf[(x0, y)].set_symbol("║").set_style(b_style);
        buf[(x1, y)].set_symbol("║").set_style(b_style);
    }
    if let Some(title) = title
        && area.width >= 8
    {
        let lbl = format!(
            " ╡ {} ╞ ",
            truncate_ellipsis(title, area.width.saturating_sub(8) as usize)
        );
        buf.set_string(
            x0 + 2,
            y0,
            lbl,
            Style::default()
                .fg(theme.border_focus)
                .bg(bg_color)
                .add_modifier(Modifier::BOLD),
        );
    }
    Rect::new(
        x0 + 1,
        y0 + 1,
        area.width.saturating_sub(2),
        area.height.saturating_sub(2),
    )
}

/// Format an ASCII/Unicode visual progress bar `[██████░░░░]` of `slots` inner width.
pub fn format_progress_bar(current: usize, total: usize, slots: usize) -> String {
    let slots = slots.max(1);
    let filled = (current.min(total) * slots + total / 2)
        .checked_div(total)
        .unwrap_or(0)
        .min(slots);
    format!(
        "[{}{}]",
        "█".repeat(filled),
        "░".repeat(slots.saturating_sub(filled))
    )
}

/// Format a width-1 safe 5-star AI difficulty rating (`★☆☆☆☆` .. `★★★★★`).
pub const fn ai_stars(ai_level: u8) -> &'static str {
    match ai_level {
        0 => "★☆☆☆☆",
        1 => "★★☆☆☆",
        2 => "★★★☆☆",
        3 => "★★★★☆",
        _ => "★★★★★",
    }
}

/// Draw left-aligned text and right-aligned badge cleanly on the same row without collision.
#[allow(clippy::too_many_arguments)]
pub fn draw_row_with_right_badge(
    buf: &mut Buffer,
    row_rect: Rect,
    left_x: u16,
    left_text: &str,
    left_style: Style,
    badge: &str,
    badge_style: Style,
) {
    if row_rect.width == 0 || row_rect.height == 0 {
        return;
    }
    let badge_w = unicode_width::UnicodeWidthStr::width(badge) as u16;
    let right_margin = 1u16;
    let avail_total = (row_rect.x + row_rect.width).saturating_sub(left_x);
    if !badge.is_empty() && badge_w + right_margin + 4 < avail_total {
        let bx = (row_rect.x + row_rect.width).saturating_sub(badge_w + right_margin);
        let left_max = bx.saturating_sub(left_x + 1) as usize;
        buf.set_string(
            left_x,
            row_rect.y,
            truncate_ellipsis(left_text, left_max),
            left_style,
        );
        buf.set_string(bx, row_rect.y, badge, badge_style);
    } else {
        draw_text_clipped(buf, row_rect, left_x, row_rect.y, left_text, left_style);
    }
}

/// Center a modal rectangle of `(w, h)` inside `area`.
pub fn centered_rect(area: Rect, w: u16, h: u16) -> Rect {
    let cw = w.min(area.width);
    let ch = h.min(area.height);
    let x = area.x + area.width.saturating_sub(cw) / 2;
    let y = area.y + area.height.saturating_sub(ch) / 2;
    Rect::new(x, y, cw, ch)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cjk_truncation_and_osc52_work() {
        assert_eq!(truncate_width("巴哈姆特Bahamut", 6), "巴哈姆");
        assert_eq!(truncate_ellipsis("亚历山德里亚", 7), "亚历山…");
        assert_eq!(encode_base64(b"tmt"), "dG10");
        assert_eq!(format_osc52_clipboard("tmt"), "\x1b]52;c;dG10\x07");
    }
}
