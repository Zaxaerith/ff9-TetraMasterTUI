// SPDX-License-Identifier: GPL-3.0-only
//! Zero-White-Bar 24-bit TrueColor Halfblock (`▀`) pixel renderer & FF9 Tetra Master card painter.
//!
//! Contract 4 invariants:
//! - ALL drawing writes directly to `ratatui::buffer::Buffer`. NEVER overlay `Paragraph` on top
//!   of Halfblock `▀` cells!
//! - Transparent `.` sprite pixels composite cleanly against 3-stop PS1 `CardGradient`
//!   (Blue / Red / Dimmed / NeutralMat) without tinting foreground pixels.
//! - 8-way golden edge arrows (`↖ ↑ ↗ / ← → / ↙ ↓ ↘`) use faction-matched dark backing
//!   (never navy blue blocks on red cards!).
//! - Bottom `PTDM` nameplate clears its row explicitly with dark backing + bold white text
//!   + colorblind-safe faction glyph (`■` Blue / `◆` Red).

use crate::data::{Locale, pick4};
use crate::renderer::px3::{Grid, Sprite};
use crate::theme::{CardGradient, Rgb, ThemePalette};
use crate::widgets::{draw_centered_text, truncate_width};
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
};
use serde::{Deserialize, Serialize};
use tmt_core::{Arrows, Direction, Owner};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GraphicsMode {
    #[default]
    Halfblock,
    TextOnly,
}

impl GraphicsMode {
    pub const fn toggle(self) -> Self {
        match self {
            GraphicsMode::Halfblock => GraphicsMode::TextOnly,
            GraphicsMode::TextOnly => GraphicsMode::Halfblock,
        }
    }

    pub const fn label(self, locale: Locale) -> &'static str {
        match self {
            GraphicsMode::Halfblock => pick4(
                locale,
                "像素 Halfblock",
                "像素 Halfblock",
                "Pixel Halfblock",
                "ピクセル Halfblock",
            ),
            GraphicsMode::TextOnly => pick4(
                locale,
                "纯字符 TextOnly",
                "純字元 TextOnly",
                "Text Only",
                "文字のみ TextOnly",
            ),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[allow(dead_code)]
pub enum CardBackdrop {
    #[default]
    Blue,
    Red,
    Dimmed,
    NeutralMat,
    Solid(Color),
    Transparent,
    CustomGradient(CardGradient),
}

#[allow(dead_code)]
impl CardBackdrop {
    pub const fn from_owner(owner: Owner) -> Self {
        match owner {
            Owner::Player => Self::Blue,
            Owner::Opponent => Self::Red,
        }
    }

    pub const fn next_preview(self) -> Self {
        match self {
            Self::Blue => Self::Red,
            Self::Red => Self::Dimmed,
            Self::Dimmed => Self::NeutralMat,
            _ => Self::Blue,
        }
    }

    pub const fn label(self, locale: Locale) -> &'static str {
        match self {
            Self::Blue => pick4(
                locale,
                "蓝方 Player",
                "藍方 Player",
                "Blue (Player)",
                "青 (プレイヤー)",
            ),
            Self::Red => pick4(
                locale,
                "红方 Opponent",
                "紅方 Opponent",
                "Red (Opponent)",
                "赤 (相手)",
            ),
            Self::Dimmed => pick4(locale, "暗化 Dimmed", "暗化 Dimmed", "Dimmed", "暗転"),
            Self::NeutralMat => pick4(
                locale,
                "桌垫 Neutral",
                "桌墊 Neutral",
                "Neutral Mat",
                "マット",
            ),
            Self::Solid(_) => pick4(locale, "纯色", "純色", "Solid", "単色"),
            Self::Transparent => pick4(locale, "透明", "透明", "Transparent", "透過"),
            Self::CustomGradient(_) => pick4(locale, "渐变", "漸層", "Gradient", "グラデ"),
        }
    }

    pub fn sample_color(self, py: usize, total_px_h: usize, theme: &ThemePalette) -> Color {
        match self {
            Self::Blue => theme.blue_gradient.sample_color(py, total_px_h),
            Self::Red => theme.red_gradient.sample_color(py, total_px_h),
            Self::Dimmed => theme.dim_gradient.sample_color(py, total_px_h),
            Self::NeutralMat => theme.neutral_gradient.sample_color(py, total_px_h),
            Self::Solid(c) => c,
            Self::Transparent => Color::Reset,
            Self::CustomGradient(g) => g.sample_color(py, total_px_h),
        }
    }

    pub const fn dark_backing(self, theme: &ThemePalette) -> Color {
        match self {
            Self::Blue => theme.blue_dark,
            Self::Red => theme.red_dark,
            Self::Dimmed | Self::NeutralMat | Self::Transparent => theme.panel_bg_alt,
            Self::Solid(c) => c,
            Self::CustomGradient(g) => g.bottom.to_color(),
        }
    }

    pub const fn frame_accent(self, theme: &ThemePalette) -> Color {
        match self {
            Self::Blue => theme.blue_accent,
            Self::Red => theme.red_accent,
            Self::Dimmed | Self::NeutralMat | Self::Transparent => theme.border,
            Self::Solid(c) => c,
            Self::CustomGradient(g) => g.top.to_color(),
        }
    }
}

/// Colorblind-safe faction symbol (`■` Player Blue / `◆` Opponent Red).
#[inline]
pub const fn owner_glyph(owner: Owner) -> &'static str {
    match owner {
        Owner::Player => "■",
        Owner::Opponent => "◆",
    }
}

/// Paint a vertical 3-stop gradient background across `area` directly into `buf`.
pub fn fill_backdrop(buf: &mut Buffer, area: Rect, backdrop: CardBackdrop, theme: &ThemePalette) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let total_px_h = usize::from(area.height) * 2;
    for dy in 0..area.height {
        let bg = backdrop.sample_color(usize::from(dy) * 2, total_px_h, theme);
        let style = Style::default().fg(theme.text).bg(bg);
        let y = area.y + dy;
        for dx in 0..area.width {
            buf[(area.x + dx, y)].set_symbol(" ").set_style(style);
        }
    }
}

/// Compute the tight non-transparent pixel bounding box `(x0, y0, crop_w, crop_h)` inside `grid`,
/// expanded by a 1px breathing margin on every side and clamped to grid bounds.
/// Eliminates wasted transparent padding so monster artwork fills 4×4 board cells sharply.
pub fn trim_transparent_bounds(grid: &Grid) -> (usize, usize, usize, usize) {
    if grid.width == 0 || grid.height == 0 {
        return (0, 0, 0, 0);
    }
    let mut min_x = grid.width;
    let mut min_y = grid.height;
    let mut max_x = 0usize;
    let mut max_y = 0usize;
    let mut found = false;

    for y in 0..grid.height {
        let row_off = y * grid.width;
        for x in 0..grid.width {
            if grid.pixels[row_off + x].is_some() {
                found = true;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }

    if !found {
        return (0, 0, grid.width, grid.height);
    }

    let x0 = min_x.saturating_sub(1);
    let y0 = min_y.saturating_sub(1);
    let x1 = (max_x + 2).min(grid.width);
    let y1 = (max_y + 2).min(grid.height);
    (x0, y0, x1.saturating_sub(x0), y1.saturating_sub(y0))
}

/// Render a `.px v3` `Sprite` into `area` using 24-bit TrueColor Halfblock (`▀`),
/// preserving pixel aspect ratio and compositing transparent `.` against `backdrop`.
pub fn render_sprite_halfblock(
    buf: &mut Buffer,
    area: Rect,
    sprite: &Sprite,
    backdrop: CardBackdrop,
    theme: &ThemePalette,
) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let grid = sprite.grid(area.width, area.height);
    render_grid_halfblock(buf, area, grid, backdrop, theme);
}

/// Render a card `Sprite` at maximum clarity:
/// - Forces highest-resolution grid (`32×40`) whenever `area.height >= 5` (10+ px tall)
/// - Automatically trims transparent margins via `trim_transparent_bounds` (+1px breathing room)
pub fn render_card_sprite_hd(
    buf: &mut Buffer,
    area: Rect,
    sprite: &Sprite,
    backdrop: CardBackdrop,
    theme: &ThemePalette,
) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let grid = if area.height >= 5 {
        sprite.highest_grid()
    } else {
        sprite.grid(area.width, area.height)
    };
    let crop = trim_transparent_bounds(grid);
    render_grid_halfblock_cropped(buf, area, grid, crop, backdrop, theme);
}

/// Render a specific `Grid` into `area` using Halfblock (`▀`) with aspect-ratio-preserving fit.
pub fn render_grid_halfblock(
    buf: &mut Buffer,
    area: Rect,
    grid: &Grid,
    backdrop: CardBackdrop,
    theme: &ThemePalette,
) {
    render_grid_halfblock_cropped(
        buf,
        area,
        grid,
        (0, 0, grid.width, grid.height),
        backdrop,
        theme,
    );
}

/// Render a cropped sub-rectangle `(x0, y0, crop_w, crop_h)` of `Grid` into `area` via Halfblock.
pub fn render_grid_halfblock_cropped(
    buf: &mut Buffer,
    area: Rect,
    grid: &Grid,
    crop: (usize, usize, usize, usize),
    backdrop: CardBackdrop,
    theme: &ThemePalette,
) {
    let (crop_x, crop_y, crop_w, crop_h) = crop;
    if area.width == 0
        || area.height == 0
        || grid.width == 0
        || grid.height == 0
        || crop_w == 0
        || crop_h == 0
    {
        return;
    }

    let area_px_w = usize::from(area.width);
    let area_px_h = usize::from(area.height) * 2;

    // Fit cropped subject into (area_px_w, area_px_h) preserving aspect ratio
    let (draw_px_w, draw_px_h) = if crop_w * area_px_h >= area_px_w * crop_h {
        let w = area_px_w;
        let h = (area_px_w * crop_h / crop_w).max(2);
        (w, h.min(area_px_h))
    } else {
        let h = area_px_h;
        let w = (area_px_h * crop_w / crop_h).max(1);
        (w.min(area_px_w), h)
    };

    let pad_x = (area_px_w - draw_px_w) / 2;
    let pad_y = (area_px_h - draw_px_h) / 2;

    let sample_px = |px: usize, py: usize| -> Color {
        if px < pad_x || px >= pad_x + draw_px_w || py < pad_y || py >= pad_y + draw_px_h {
            return backdrop.sample_color(py, area_px_h, theme);
        }
        let sx = (crop_x + (px - pad_x) * crop_w / draw_px_w).min(grid.width - 1);
        let sy = (crop_y + (py - pad_y) * crop_h / draw_px_h).min(grid.height - 1);
        match grid.pixels[sy * grid.width + sx] {
            Some(Rgb(r, g, b)) => Color::Rgb(r, g, b),
            None => backdrop.sample_color(py, area_px_h, theme),
        }
    };

    for dy in 0..area.height {
        let py_top = usize::from(dy) * 2;
        let py_bot = py_top + 1;
        let y = area.y + dy;
        for dx in 0..area.width {
            let px = usize::from(dx);
            let top = sample_px(px, py_top);
            let bot = sample_px(px, py_bot);
            buf[(area.x + dx, y)]
                .set_symbol("▀")
                .set_style(Style::default().fg(top).bg(bot));
        }
    }
}

/// Complete rendering parameters for a Tetra Master card face.
#[derive(Debug, Clone, Copy)]
pub struct CardFaceSpec<'a> {
    pub sprite: Option<&'a Sprite>,
    pub backdrop: CardBackdrop,
    pub arrows: Arrows,
    pub code: &'a str,
    pub label: &'a str,
    pub owner: Option<Owner>,
    pub highlight_border: Option<Color>,
    pub double_border: bool,
    pub graphics_mode: GraphicsMode,
    /// Optional horizontal flip squeeze ratio `0.15..=1.0` (1.0 = full width).
    pub squeeze: f32,
}

/// Render a complete FF9 Tetra Master card directly into `buf` with:
/// - Zero white bars (no `Paragraph` ever overlaid on `▀`)
/// - 8-way golden edge arrows with faction-matched backing
/// - Crisp dark-backed bottom `PTDM` nameplate + colorblind-safe `■`/`◆` badge
/// - Automatic `TextOnly` crisp degradation for small cells or `GraphicsMode::TextOnly`.
pub fn render_card_face(
    buf: &mut Buffer,
    area: Rect,
    spec: &CardFaceSpec<'_>,
    theme: &ThemePalette,
) {
    if area.width < 3 || area.height < 3 {
        return;
    }

    // Apply optional horizontal flip squeeze
    let draw_area = if spec.squeeze < 0.99 {
        let clamped = spec.squeeze.clamp(0.15, 1.0);
        let w = ((f32::from(area.width) * clamped).round() as u16)
            .max(3)
            .min(area.width);
        let x = area.x + (area.width - w) / 2;
        Rect::new(x, area.y, w, area.height)
    } else {
        area
    };

    let border_fg = spec
        .highlight_border
        .unwrap_or_else(|| spec.backdrop.frame_accent(theme));
    let dark_bg = spec.backdrop.dark_backing(theme);

    let x0 = draw_area.x;
    let x1 = draw_area.x + draw_area.width - 1;
    let y0 = draw_area.y;
    let y1 = draw_area.y + draw_area.height - 1;
    let xm = x0 + draw_area.width / 2;
    let ym = y0 + draw_area.height / 2;

    let (tl, tr, bl, br, hz, vt) = if spec.double_border {
        ("╔", "╗", "╚", "╝", "═", "║")
    } else {
        ("┌", "┐", "└", "┘", "─", "│")
    };

    let border_style = Style::default().fg(border_fg).bg(dark_bg);
    let arrow_style = Style::default()
        .fg(theme.arrow_gold)
        .bg(dark_bg)
        .add_modifier(Modifier::BOLD);

    // Draw top & bottom rails
    for x in (x0 + 1)..x1 {
        buf[(x, y0)].set_symbol(hz).set_style(border_style);
        buf[(x, y1)].set_symbol(hz).set_style(border_style);
    }
    // Draw left & right rails
    for y in (y0 + 1)..y1 {
        buf[(x0, y)].set_symbol(vt).set_style(border_style);
        buf[(x1, y)].set_symbol(vt).set_style(border_style);
    }
    // Draw corners
    buf[(x0, y0)].set_symbol(tl).set_style(border_style);
    buf[(x1, y0)].set_symbol(tr).set_style(border_style);
    buf[(x0, y1)].set_symbol(bl).set_style(border_style);
    buf[(x1, y1)].set_symbol(br).set_style(border_style);

    // Overlay 8-way golden edge arrows on frame perimeter with faction-matched dark backing
    let arrow_positions: [(Direction, u16, u16, &str); 8] = [
        (Direction::NW, x0, y0, "↖"),
        (Direction::N, xm, y0, "↑"),
        (Direction::NE, x1, y0, "↗"),
        (Direction::W, x0, ym, "←"),
        (Direction::E, x1, ym, "→"),
        (Direction::SW, x0, y1, "↙"),
        (Direction::S, xm, y1, "↓"),
        (Direction::SE, x1, y1, "↘"),
    ];
    for (dir, ax, ay, sym) in arrow_positions {
        if spec.arrows.contains(dir) {
            buf[(ax, ay)].set_symbol(sym).set_style(arrow_style);
        }
    }

    let inner = Rect::new(
        x0 + 1,
        y0 + 1,
        draw_area.width.saturating_sub(2),
        draw_area.height.saturating_sub(2),
    );
    if inner.width == 0 || inner.height == 0 {
        return;
    }

    let use_halfblock =
        spec.graphics_mode == GraphicsMode::Halfblock && spec.sprite.is_some() && inner.height >= 4;

    if use_halfblock {
        let sprite = spec.sprite.expect("checked is_some");
        // Full-bleed HD art across the entire `inner` height (never sacrifice a bottom art row!)
        render_card_sprite_hd(buf, inner, sprite, spec.backdrop, theme);

        // PS1-style floating bottom PTDM badge: overwrite ONLY the centered 4–6 cols with solid
        // `dark_bg` + bold ivory white text (zero `Paragraph`, zero `▀` white-bar artifacts!).
        let footer_y = inner.y + inner.height - 1;
        let plate_style = Style::default()
            .fg(Color::Rgb(0xFF, 0xFA, 0xE6))
            .bg(dark_bg)
            .add_modifier(Modifier::BOLD);
        let code_len = spec.code.chars().count() as u16;
        let pad_span = if inner.width >= code_len + 4 {
            code_len + 2
        } else {
            code_len.min(inner.width)
        };
        let span_x = inner.x + inner.width.saturating_sub(pad_span) / 2;
        let span_rect = Rect::new(span_x, footer_y, pad_span, 1);
        for x in span_rect.x..(span_rect.x + span_rect.width) {
            buf[(x, footer_y)].set_symbol(" ").set_style(plate_style);
        }
        draw_centered_text(buf, span_rect, footer_y, spec.code, plate_style);

        // Colorblind-safe faction glyph tucked tightly into bottom-right inner corner
        if let Some(owner) = spec.owner
            && inner.width >= 6
        {
            let glyph_color = match owner {
                Owner::Player => theme.blue_accent,
                Owner::Opponent => theme.red_accent,
            };
            buf[(inner.x + inner.width - 1, footer_y)]
                .set_symbol(owner_glyph(owner))
                .set_style(Style::default().fg(glyph_color).bg(dark_bg));
        }
    } else {
        // High-readability TextOnly / L0 compact card face
        fill_backdrop(buf, inner, spec.backdrop, theme);
        let code_y = inner.y + inner.height / 2;
        let code_bg = spec.backdrop.sample_color(
            usize::from(inner.height / 2) * 2,
            usize::from(inner.height) * 2,
            theme,
        );
        let code_style = Style::default()
            .fg(Color::Rgb(0xFF, 0xFA, 0xE6))
            .bg(code_bg)
            .add_modifier(Modifier::BOLD);

        if inner.height >= 3 && !spec.label.is_empty() {
            let name_bg = spec
                .backdrop
                .sample_color(0, usize::from(inner.height) * 2, theme);
            let name_style = Style::default().fg(theme.text).bg(name_bg);
            draw_centered_text(
                buf,
                inner,
                inner.y,
                &truncate_width(spec.label, inner.width as usize),
                name_style,
            );
        }

        draw_centered_text(buf, inner, code_y, spec.code, code_style);

        if let Some(owner) = spec.owner {
            let gy = inner.y + inner.height - 1;
            let gbg = spec.backdrop.sample_color(
                usize::from(inner.height.saturating_sub(1)) * 2,
                usize::from(inner.height) * 2,
                theme,
            );
            let gfg = match owner {
                Owner::Player => theme.blue_accent,
                Owner::Opponent => theme.red_accent,
            };
            buf[(inner.x + inner.width - 1, gy)]
                .set_symbol(owner_glyph(owner))
                .set_style(Style::default().fg(gfg).bg(gbg));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::ThemeId;

    #[test]
    fn red_card_uses_red_dark_backing_and_zero_white_bars() {
        let theme = ThemeId::FF9Classic.palette();
        let sprite = Sprite::parse(
            "format: px3\nsource: original-tmt\n---palette---\nA=#FFFFFF\n---4x4---\n.AA.\nAAAA\nAAAA\n.AA.\n",
        )
        .unwrap();
        let area = Rect::new(0, 0, 14, 9);
        let mut buf = Buffer::empty(area);
        render_card_face(
            &mut buf,
            area,
            &CardFaceSpec {
                sprite: Some(&sprite),
                backdrop: CardBackdrop::Red,
                arrows: Arrows(0b1111_1111),
                code: "3P10",
                label: "Goblin",
                owner: Some(Owner::Opponent),
                highlight_border: None,
                double_border: false,
                graphics_mode: GraphicsMode::Halfblock,
                squeeze: 1.0,
            },
            &theme,
        );

        // Top-left arrow must have red_dark backing, NEVER blue_dark!
        assert_eq!(buf[(0, 0)].symbol(), "↖");
        assert_eq!(buf[(0, 0)].bg, theme.red_dark);
        assert_ne!(buf[(0, 0)].bg, theme.blue_dark);

        // Centered PTDM badge cells on bottom inner row (y = 7) must use `red_dark` and zero `▀`
        // (14 wide -> inner x=1..13 width 12 -> code_len 4 -> pad_span 6 -> span_x = 1 + 3 = 4..10)
        for x in 4..10 {
            assert_ne!(buf[(x, 7)].symbol(), "▀");
            assert_eq!(buf[(x, 7)].bg, theme.red_dark);
        }
        // Bottom-right owner glyph cleanly overwrites corner with red_dark
        assert_eq!(buf[(12, 7)].symbol(), "◆");
        assert_eq!(buf[(12, 7)].bg, theme.red_dark);
        // Side columns of row 7 retain full-bleed Halfblock art (not chopped off!)
        assert_eq!(buf[(1, 7)].symbol(), "▀");
    }

    #[test]
    fn trim_transparent_bounds_and_hd_32x40_sampling_work() {
        let theme = ThemeId::FF9Classic.palette();
        // Build a synthetic 2-grid sprite: 16×20 painted pure red, 32×40 painted pure green in center
        let mut text = String::from(
            "format: px3\nsource: original-tmt\n---palette---\nR=#FF0000\nG=#00FF00\n---16x20---\n",
        );
        for _ in 0..20 {
            text.push_str(&"R".repeat(16));
            text.push('\n');
        }
        text.push_str("---32x40---\n");
        for y in 0..40 {
            for x in 0..32 {
                if (10..22).contains(&x) && (12..28).contains(&y) {
                    text.push('G');
                } else {
                    text.push('.');
                }
            }
            text.push('\n');
        }
        let sprite = Sprite::parse(&text).unwrap();

        // Check trim_transparent_bounds on the 32×40 grid: subject [10..22) × [12..28) + 1px margin
        let hd = sprite.highest_grid();
        assert_eq!((hd.width, hd.height), (32, 40));
        assert_eq!(trim_transparent_bounds(hd), (9, 11, 14, 18));

        // When area.height >= 5 (e.g. inner 14×7 on L2 board), render_card_sprite_hd MUST sample
        // the 32×40 green grid rather than the 16×20 red grid!
        let area = Rect::new(0, 0, 14, 7);
        let mut buf = Buffer::empty(area);
        render_card_sprite_hd(&mut buf, area, &sprite, CardBackdrop::Blue, &theme);
        let center_cell = &buf[(7, 3)];
        assert_eq!(center_cell.fg, Color::Rgb(0x00, 0xFF, 0x00));
        assert_ne!(center_cell.fg, Color::Rgb(0xFF, 0x00, 0x00));
    }
}
