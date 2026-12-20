// SPDX-License-Identifier: GPL-3.0-only
//! 7 Gaia terminal themes (`ThemeId` + `ThemePalette`) and 3-stop PS1 `POLY_G4`
//! vertical card gradients (`CardGradient`), faithful to 2000 PS1 Final Fantasy IX.

use crate::data::{Locale, pick4};
use ratatui::style::Color;
use serde::{Deserialize, Serialize};

/// Pure RGB triple for pixel art and gradient interpolation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    #[inline]
    pub const fn to_color(self) -> Color {
        Color::Rgb(self.0, self.1, self.2)
    }

    #[inline]
    pub fn lerp(self, other: Self, num: usize, den: usize) -> Self {
        if den == 0 {
            return self;
        }
        let t = num.min(den);
        let inv = den - t;
        let r = (usize::from(self.0) * inv + usize::from(other.0) * t) / den;
        let g = (usize::from(self.1) * inv + usize::from(other.1) * t) / den;
        let b = (usize::from(self.2) * inv + usize::from(other.2) * t) / den;
        Self(r as u8, g as u8, b as u8)
    }
}

/// 3-stop vertical gradient replicating PS1 `POLY_G4` card backing plates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CardGradient {
    pub top: Rgb,
    pub mid: Rgb,
    pub bottom: Rgb,
}

impl CardGradient {
    pub const fn new(top: Rgb, mid: Rgb, bottom: Rgb) -> Self {
        Self { top, mid, bottom }
    }

    pub fn sample_rgb(self, py: usize, total_px_h: usize) -> Rgb {
        if total_px_h <= 1 {
            return self.mid;
        }
        let max_y = total_px_h - 1;
        let clamped = py.min(max_y);
        let half = max_y / 2;
        if clamped <= half {
            self.top.lerp(self.mid, clamped, half.max(1))
        } else {
            self.mid
                .lerp(self.bottom, clamped - half, (max_y - half).max(1))
        }
    }

    pub fn sample_color(self, py: usize, total_px_h: usize) -> Color {
        self.sample_rgb(py, total_px_h).to_color()
    }
}

/// Seven curated FF9 Gaia terminal themes (`docs/06-tui-and-visual-design.md` §2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ThemeId {
    #[default]
    FF9Classic,
    Alexandria,
    Treno,
    Lindblum,
    Memoria,
    AmberCrt,
    Mono,
}

impl ThemeId {
    #[allow(dead_code)]
    pub const ALL: [ThemeId; 7] = [
        ThemeId::FF9Classic,
        ThemeId::Alexandria,
        ThemeId::Treno,
        ThemeId::Lindblum,
        ThemeId::Memoria,
        ThemeId::AmberCrt,
        ThemeId::Mono,
    ];

    #[allow(dead_code)]
    pub const fn code(self) -> &'static str {
        match self {
            ThemeId::FF9Classic => "ff9-classic",
            ThemeId::Alexandria => "alexandria",
            ThemeId::Treno => "treno",
            ThemeId::Lindblum => "lindblum",
            ThemeId::Memoria => "memoria",
            ThemeId::AmberCrt => "amber",
            ThemeId::Mono => "mono",
        }
    }

    pub const fn cli_help_list() -> &'static str {
        "ff9-classic | alexandria | treno | lindblum | memoria | amber | mono"
    }

    pub fn from_code(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "ff9-classic" | "ff9" | "classic" => Some(ThemeId::FF9Classic),
            "alexandria" | "parchment" => Some(ThemeId::Alexandria),
            "treno" | "nocturne" => Some(ThemeId::Treno),
            "lindblum" | "steam" => Some(ThemeId::Lindblum),
            "memoria" | "crystal" => Some(ThemeId::Memoria),
            "amber" | "amber-crt" | "crt" => Some(ThemeId::AmberCrt),
            "mono" | "monochrome" => Some(ThemeId::Mono),
            _ => None,
        }
    }

    pub const fn next(self) -> Self {
        match self {
            ThemeId::FF9Classic => ThemeId::Alexandria,
            ThemeId::Alexandria => ThemeId::Treno,
            ThemeId::Treno => ThemeId::Lindblum,
            ThemeId::Lindblum => ThemeId::Memoria,
            ThemeId::Memoria => ThemeId::AmberCrt,
            ThemeId::AmberCrt => ThemeId::Mono,
            ThemeId::Mono => ThemeId::FF9Classic,
        }
    }

    pub const fn prev(self) -> Self {
        match self {
            ThemeId::FF9Classic => ThemeId::Mono,
            ThemeId::Alexandria => ThemeId::FF9Classic,
            ThemeId::Treno => ThemeId::Alexandria,
            ThemeId::Lindblum => ThemeId::Treno,
            ThemeId::Memoria => ThemeId::Lindblum,
            ThemeId::AmberCrt => ThemeId::Memoria,
            ThemeId::Mono => ThemeId::AmberCrt,
        }
    }

    pub const fn label(self, locale: Locale) -> &'static str {
        match self {
            ThemeId::FF9Classic => pick4(
                locale,
                "FF9 经典石板",
                "FF9 經典石板",
                "FF9 Classic",
                "FF9 クラシック",
            ),
            ThemeId::Alexandria => pick4(
                locale,
                "亚历山德里亚羊皮纸",
                "亞歷山德里亞羊皮紙",
                "Alexandria Parchment",
                "アレクサンドリア羊皮紙",
            ),
            ThemeId::Treno => pick4(
                locale,
                "特雷诺金夜",
                "特雷諾金夜",
                "Treno Nocturne",
                "トレノ金夜",
            ),
            ThemeId::Lindblum => pick4(
                locale,
                "林德布鲁姆蒸汽铜",
                "林德布魯姆蒸汽銅",
                "Lindblum Steam",
                "リンドブルム蒸気銅",
            ),
            ThemeId::Memoria => pick4(
                locale,
                "记忆晶界",
                "記憶晶界",
                "Memoria Crystal",
                "記憶の場所クリスタル",
            ),
            ThemeId::AmberCrt => pick4(
                locale,
                "琥珀复古终端",
                "琥珀復古終端",
                "Amber CRT",
                "アンバーCRT",
            ),
            ThemeId::Mono => pick4(
                locale,
                "无障碍高对比",
                "無障礙高對比",
                "Monochrome",
                "モノクロ高コントラスト",
            ),
        }
    }

    pub const fn palette(self) -> ThemePalette {
        match self {
            ThemeId::FF9Classic => ThemePalette {
                bg: Color::Rgb(0x11, 0x16, 0x22),
                panel_bg: Color::Rgb(0x26, 0x30, 0x44),
                panel_bg_alt: Color::Rgb(0x1D, 0x25, 0x36),
                board_bg: Color::Rgb(0x28, 0x2D, 0x35),
                board_bg_alt: Color::Rgb(0x20, 0x25, 0x2D),
                border: Color::Rgb(0x6E, 0x7E, 0x98),
                border_subtle: Color::Rgb(0x4E, 0x5C, 0x74),
                border_focus: Color::Rgb(0xEC, 0xC8, 0x6E),
                text: Color::Rgb(0xF2, 0xF5, 0xFA),
                text_dim: Color::Rgb(0xA0, 0xAE, 0xC4),
                accent: Color::Rgb(0xEC, 0xC8, 0x6E),
                arrow_gold: Color::Rgb(0xFF, 0xE2, 0x6A),
                select_bg: Color::Rgb(0x2B, 0x4E, 0x8C),
                select_fg: Color::Rgb(0xFF, 0xF7, 0xD2),
                blue_accent: Color::Rgb(0x78, 0xB2, 0xFA),
                blue_dark: Color::Rgb(0x18, 0x2E, 0x62),
                red_accent: Color::Rgb(0xF2, 0x7A, 0x8C),
                red_dark: Color::Rgb(0x60, 0x1A, 0x28),
                ok: Color::Rgb(0x76, 0xDF, 0x98),
                warn: Color::Rgb(0xF6, 0xC8, 0x5C),
                danger: Color::Rgb(0xEE, 0x68, 0x70),
                blue_gradient: CardGradient::new(
                    Rgb(0x7A, 0xB0, 0xF2),
                    Rgb(0x3C, 0x68, 0xB8),
                    Rgb(0x1A, 0x32, 0x6E),
                ),
                red_gradient: CardGradient::new(
                    Rgb(0xF0, 0x8A, 0x98),
                    Rgb(0xB8, 0x3E, 0x52),
                    Rgb(0x66, 0x1A, 0x28),
                ),
                dim_gradient: CardGradient::new(
                    Rgb(0x58, 0x62, 0x72),
                    Rgb(0x36, 0x3E, 0x4D),
                    Rgb(0x1C, 0x22, 0x2E),
                ),
                neutral_gradient: CardGradient::new(
                    Rgb(0x3E, 0x4A, 0x5E),
                    Rgb(0x2A, 0x33, 0x44),
                    Rgb(0x1A, 0x21, 0x2E),
                ),
            },
            ThemeId::Alexandria => ThemePalette {
                bg: Color::Rgb(0x1D, 0x17, 0x12),
                panel_bg: Color::Rgb(0x2E, 0x25, 0x1C),
                panel_bg_alt: Color::Rgb(0x26, 0x1E, 0x16),
                board_bg: Color::Rgb(0x26, 0x1E, 0x17),
                board_bg_alt: Color::Rgb(0x2D, 0x24, 0x1C),
                border: Color::Rgb(0xD8, 0xB8, 0x78),
                border_subtle: Color::Rgb(0x7E, 0x68, 0x4B),
                border_focus: Color::Rgb(0xF4, 0xD4, 0x84),
                text: Color::Rgb(0xF6, 0xEC, 0xDA),
                text_dim: Color::Rgb(0xB6, 0xA2, 0x86),
                accent: Color::Rgb(0xE8, 0xC2, 0x72),
                arrow_gold: Color::Rgb(0xFF, 0xE2, 0x70),
                select_bg: Color::Rgb(0x4C, 0x3A, 0x26),
                select_fg: Color::Rgb(0xFF, 0xF2, 0xC8),
                blue_accent: Color::Rgb(0x76, 0xA8, 0xF0),
                blue_dark: Color::Rgb(0x1E, 0x34, 0x66),
                red_accent: Color::Rgb(0xEC, 0x7A, 0x82),
                red_dark: Color::Rgb(0x64, 0x1E, 0x28),
                ok: Color::Rgb(0x84, 0xD4, 0x82),
                warn: Color::Rgb(0xF0, 0xC0, 0x5A),
                danger: Color::Rgb(0xE8, 0x68, 0x68),
                blue_gradient: CardGradient::new(
                    Rgb(0x82, 0xB2, 0xF2),
                    Rgb(0x46, 0x74, 0xC4),
                    Rgb(0x1E, 0x36, 0x70),
                ),
                red_gradient: CardGradient::new(
                    Rgb(0xF2, 0x90, 0x98),
                    Rgb(0xC4, 0x48, 0x54),
                    Rgb(0x6C, 0x1E, 0x28),
                ),
                dim_gradient: CardGradient::new(
                    Rgb(0x68, 0x5C, 0x4E),
                    Rgb(0x44, 0x3B, 0x30),
                    Rgb(0x26, 0x20, 0x1A),
                ),
                neutral_gradient: CardGradient::new(
                    Rgb(0x46, 0x39, 0x2B),
                    Rgb(0x31, 0x27, 0x1E),
                    Rgb(0x1F, 0x19, 0x13),
                ),
            },
            ThemeId::Treno => ThemePalette {
                bg: Color::Rgb(0x12, 0x10, 0x1A),
                panel_bg: Color::Rgb(0x20, 0x1B, 0x2E),
                panel_bg_alt: Color::Rgb(0x19, 0x15, 0x25),
                board_bg: Color::Rgb(0x19, 0x15, 0x24),
                board_bg_alt: Color::Rgb(0x21, 0x1B, 0x30),
                border: Color::Rgb(0xE8, 0xC0, 0x5A),
                border_subtle: Color::Rgb(0x7D, 0x65, 0x38),
                border_focus: Color::Rgb(0xFF, 0xDC, 0x76),
                text: Color::Rgb(0xF4, 0xEE, 0xFA),
                text_dim: Color::Rgb(0xA4, 0x9A, 0xBA),
                accent: Color::Rgb(0xF2, 0xC8, 0x5B),
                arrow_gold: Color::Rgb(0xFF, 0xE6, 0x70),
                select_bg: Color::Rgb(0x3C, 0x2E, 0x58),
                select_fg: Color::Rgb(0xFF, 0xF4, 0xC6),
                blue_accent: Color::Rgb(0x7A, 0xA8, 0xFF),
                blue_dark: Color::Rgb(0x1D, 0x2E, 0x6A),
                red_accent: Color::Rgb(0xF6, 0x74, 0x8A),
                red_dark: Color::Rgb(0x68, 0x18, 0x2C),
                ok: Color::Rgb(0x76, 0xDE, 0x9E),
                warn: Color::Rgb(0xF6, 0xC6, 0x58),
                danger: Color::Rgb(0xF2, 0x5E, 0x72),
                blue_gradient: CardGradient::new(
                    Rgb(0x88, 0xB4, 0xFA),
                    Rgb(0x4B, 0x76, 0xD8),
                    Rgb(0x1E, 0x32, 0x76),
                ),
                red_gradient: CardGradient::new(
                    Rgb(0xFA, 0x8E, 0xA0),
                    Rgb(0xD4, 0x44, 0x5C),
                    Rgb(0x6E, 0x18, 0x2B),
                ),
                dim_gradient: CardGradient::new(
                    Rgb(0x5E, 0x56, 0x74),
                    Rgb(0x3B, 0x35, 0x4D),
                    Rgb(0x20, 0x1C, 0x2C),
                ),
                neutral_gradient: CardGradient::new(
                    Rgb(0x36, 0x2E, 0x4A),
                    Rgb(0x24, 0x1E, 0x34),
                    Rgb(0x16, 0x12, 0x22),
                ),
            },
            ThemeId::Lindblum => ThemePalette {
                bg: Color::Rgb(0x16, 0x1B, 0x1E),
                panel_bg: Color::Rgb(0x25, 0x2E, 0x33),
                panel_bg_alt: Color::Rgb(0x1E, 0x26, 0x2A),
                board_bg: Color::Rgb(0x1E, 0x25, 0x29),
                board_bg_alt: Color::Rgb(0x24, 0x2D, 0x32),
                border: Color::Rgb(0xC8, 0xA2, 0x62),
                border_subtle: Color::Rgb(0x5B, 0x73, 0x75),
                border_focus: Color::Rgb(0xEC, 0xC2, 0x78),
                text: Color::Rgb(0xEC, 0xF2, 0xF0),
                text_dim: Color::Rgb(0x96, 0xA8, 0xAA),
                accent: Color::Rgb(0xD8, 0xB0, 0x6C),
                arrow_gold: Color::Rgb(0xFF, 0xDF, 0x6E),
                select_bg: Color::Rgb(0x2E, 0x4A, 0x54),
                select_fg: Color::Rgb(0xFF, 0xF2, 0xCE),
                blue_accent: Color::Rgb(0x72, 0xB8, 0xEC),
                blue_dark: Color::Rgb(0x1C, 0x3C, 0x5E),
                red_accent: Color::Rgb(0xEC, 0x80, 0x76),
                red_dark: Color::Rgb(0x64, 0x22, 0x1E),
                ok: Color::Rgb(0x74, 0xD8, 0x9C),
                warn: Color::Rgb(0xE8, 0xBC, 0x5C),
                danger: Color::Rgb(0xE6, 0x6A, 0x62),
                blue_gradient: CardGradient::new(
                    Rgb(0x84, 0xC4, 0xF2),
                    Rgb(0x4A, 0x8E, 0xC8),
                    Rgb(0x1D, 0x42, 0x68),
                ),
                red_gradient: CardGradient::new(
                    Rgb(0xF2, 0x96, 0x8C),
                    Rgb(0xC8, 0x50, 0x48),
                    Rgb(0x6A, 0x22, 0x1E),
                ),
                dim_gradient: CardGradient::new(
                    Rgb(0x58, 0x66, 0x6A),
                    Rgb(0x38, 0x43, 0x47),
                    Rgb(0x1E, 0x25, 0x28),
                ),
                neutral_gradient: CardGradient::new(
                    Rgb(0x38, 0x44, 0x4A),
                    Rgb(0x26, 0x30, 0x35),
                    Rgb(0x18, 0x1F, 0x23),
                ),
            },
            ThemeId::Memoria => ThemePalette {
                bg: Color::Rgb(0x10, 0x12, 0x22),
                panel_bg: Color::Rgb(0x1C, 0x21, 0x3D),
                panel_bg_alt: Color::Rgb(0x16, 0x1B, 0x33),
                board_bg: Color::Rgb(0x15, 0x1A, 0x30),
                board_bg_alt: Color::Rgb(0x1B, 0x21, 0x3C),
                border: Color::Rgb(0xA6, 0xC8, 0xF0),
                border_subtle: Color::Rgb(0x5D, 0x6B, 0xA0),
                border_focus: Color::Rgb(0xD4, 0xEA, 0xFF),
                text: Color::Rgb(0xEE, 0xF4, 0xFF),
                text_dim: Color::Rgb(0x94, 0xA4, 0xCE),
                accent: Color::Rgb(0x9C, 0xD2, 0xFF),
                arrow_gold: Color::Rgb(0xFF, 0xE8, 0x80),
                select_bg: Color::Rgb(0x2C, 0x3C, 0x70),
                select_fg: Color::Rgb(0xFF, 0xFA, 0xD8),
                blue_accent: Color::Rgb(0x88, 0xBE, 0xFF),
                blue_dark: Color::Rgb(0x1C, 0x36, 0x74),
                red_accent: Color::Rgb(0xF4, 0x86, 0xAE),
                red_dark: Color::Rgb(0x6A, 0x1E, 0x40),
                ok: Color::Rgb(0x7A, 0xE8, 0xB8),
                warn: Color::Rgb(0xF6, 0xD2, 0x70),
                danger: Color::Rgb(0xF2, 0x6C, 0x90),
                blue_gradient: CardGradient::new(
                    Rgb(0x98, 0xCA, 0xFF),
                    Rgb(0x5C, 0x9C, 0xF0),
                    Rgb(0x20, 0x40, 0x82),
                ),
                red_gradient: CardGradient::new(
                    Rgb(0xFA, 0x9C, 0xBE),
                    Rgb(0xDC, 0x5A, 0x8A),
                    Rgb(0x6E, 0x20, 0x42),
                ),
                dim_gradient: CardGradient::new(
                    Rgb(0x58, 0x62, 0x88),
                    Rgb(0x36, 0x3E, 0x5C),
                    Rgb(0x1C, 0x21, 0x36),
                ),
                neutral_gradient: CardGradient::new(
                    Rgb(0x30, 0x38, 0x5C),
                    Rgb(0x20, 0x26, 0x42),
                    Rgb(0x13, 0x17, 0x2A),
                ),
            },
            ThemeId::AmberCrt => ThemePalette {
                bg: Color::Rgb(0x18, 0x12, 0x0A),
                panel_bg: Color::Rgb(0x24, 0x1B, 0x0E),
                panel_bg_alt: Color::Rgb(0x1E, 0x16, 0x0B),
                board_bg: Color::Rgb(0x14, 0x0F, 0x08),
                board_bg_alt: Color::Rgb(0x1B, 0x14, 0x0A),
                border: Color::Rgb(0xE8, 0xA8, 0x38),
                border_subtle: Color::Rgb(0x88, 0x60, 0x20),
                border_focus: Color::Rgb(0xFF, 0xCF, 0x64),
                text: Color::Rgb(0xFF, 0xE2, 0xA4),
                text_dim: Color::Rgb(0xB4, 0x88, 0x48),
                accent: Color::Rgb(0xFF, 0xC4, 0x4A),
                arrow_gold: Color::Rgb(0xFF, 0xF0, 0x8A),
                select_bg: Color::Rgb(0x4E, 0x34, 0x12),
                select_fg: Color::Rgb(0xFF, 0xF6, 0xD2),
                blue_accent: Color::Rgb(0x7C, 0xC8, 0xDC),
                blue_dark: Color::Rgb(0x1E, 0x40, 0x4C),
                red_accent: Color::Rgb(0xF6, 0x8A, 0x52),
                red_dark: Color::Rgb(0x68, 0x2A, 0x10),
                ok: Color::Rgb(0xA6, 0xDC, 0x68),
                warn: Color::Rgb(0xFF, 0xC8, 0x48),
                danger: Color::Rgb(0xF0, 0x6C, 0x42),
                blue_gradient: CardGradient::new(
                    Rgb(0x8E, 0xD2, 0xE2),
                    Rgb(0x5C, 0xA8, 0xC0),
                    Rgb(0x22, 0x48, 0x58),
                ),
                red_gradient: CardGradient::new(
                    Rgb(0xFA, 0xA2, 0x68),
                    Rgb(0xE0, 0x68, 0x30),
                    Rgb(0x6E, 0x2B, 0x12),
                ),
                dim_gradient: CardGradient::new(
                    Rgb(0x66, 0x50, 0x32),
                    Rgb(0x42, 0x33, 0x1E),
                    Rgb(0x24, 0x1B, 0x0E),
                ),
                neutral_gradient: CardGradient::new(
                    Rgb(0x3A, 0x2B, 0x16),
                    Rgb(0x26, 0x1C, 0x0E),
                    Rgb(0x16, 0x10, 0x08),
                ),
            },
            ThemeId::Mono => ThemePalette {
                bg: Color::Rgb(0x00, 0x00, 0x00),
                panel_bg: Color::Rgb(0x12, 0x12, 0x12),
                panel_bg_alt: Color::Rgb(0x0A, 0x0A, 0x0A),
                board_bg: Color::Rgb(0x00, 0x00, 0x00),
                board_bg_alt: Color::Rgb(0x10, 0x10, 0x10),
                border: Color::Rgb(0xFF, 0xFF, 0xFF),
                border_subtle: Color::Rgb(0x99, 0x99, 0x99),
                border_focus: Color::Rgb(0xFF, 0xFF, 0x00),
                text: Color::Rgb(0xFF, 0xFF, 0xFF),
                text_dim: Color::Rgb(0xAA, 0xAA, 0xAA),
                accent: Color::Rgb(0xFF, 0xFF, 0x55),
                arrow_gold: Color::Rgb(0xFF, 0xFF, 0x00),
                select_bg: Color::Rgb(0x36, 0x36, 0x36),
                select_fg: Color::Rgb(0xFF, 0xFF, 0xFF),
                blue_accent: Color::Rgb(0x40, 0xA8, 0xFF),
                blue_dark: Color::Rgb(0x0E, 0x30, 0x5C),
                red_accent: Color::Rgb(0xFF, 0x60, 0x50),
                red_dark: Color::Rgb(0x5C, 0x14, 0x10),
                ok: Color::Rgb(0x60, 0xFF, 0x80),
                warn: Color::Rgb(0xFF, 0xE0, 0x40),
                danger: Color::Rgb(0xFF, 0x50, 0x50),
                blue_gradient: CardGradient::new(
                    Rgb(0x70, 0xC4, 0xFF),
                    Rgb(0x40, 0xA8, 0xFF),
                    Rgb(0x14, 0x3C, 0x70),
                ),
                red_gradient: CardGradient::new(
                    Rgb(0xFF, 0x8C, 0x7A),
                    Rgb(0xFF, 0x60, 0x50),
                    Rgb(0x6E, 0x18, 0x12),
                ),
                dim_gradient: CardGradient::new(
                    Rgb(0x55, 0x55, 0x55),
                    Rgb(0x33, 0x33, 0x33),
                    Rgb(0x16, 0x16, 0x16),
                ),
                neutral_gradient: CardGradient::new(
                    Rgb(0x2C, 0x2C, 0x2C),
                    Rgb(0x1A, 0x1A, 0x1A),
                    Rgb(0x0A, 0x0A, 0x0A),
                ),
            },
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub bg: Color,
    pub panel_bg: Color,
    pub panel_bg_alt: Color,
    pub board_bg: Color,
    pub board_bg_alt: Color,
    pub border: Color,
    pub border_subtle: Color,
    pub border_focus: Color,
    pub text: Color,
    pub text_dim: Color,
    pub accent: Color,
    pub arrow_gold: Color,
    pub select_bg: Color,
    pub select_fg: Color,
    pub blue_accent: Color,
    pub blue_dark: Color,
    pub red_accent: Color,
    pub red_dark: Color,
    pub ok: Color,
    pub warn: Color,
    pub danger: Color,
    pub blue_gradient: CardGradient,
    pub red_gradient: CardGradient,
    pub dim_gradient: CardGradient,
    pub neutral_gradient: CardGradient,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_seven_themes_roundtrip_and_cycle() {
        let mut cur = ThemeId::FF9Classic;
        for expected in ThemeId::ALL {
            assert_eq!(cur, expected);
            assert_eq!(ThemeId::from_code(cur.code()), Some(cur));
            let pal = cur.palette();
            assert_ne!(pal.blue_gradient.mid, pal.red_gradient.mid);
            cur = cur.next();
        }
        assert_eq!(cur, ThemeId::FF9Classic);
    }
}
