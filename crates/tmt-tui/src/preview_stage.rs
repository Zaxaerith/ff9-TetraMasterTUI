// SPDX-License-Identifier: GPL-3.0-only
//! Standalone 112-asset `.px v3` Pixel Gallery (`preview_stage.rs`, accessible via
//! `tmt --preview` and the Title/Play Hub Gallery entry).
//!
//! Supports browsing:
//! - Tab 0: All 100 Tetra Master cards (with live Blue/Red/Dimmed/Neutral gradient toggle,
//!   sample 8-way arrows toggle, `Halfblock`/`TextOnly` toggle, and automatic DMCA fallback art)
//! - Tab 1: All 10 UI sprites (`coin_player`, `coin_enemy`, `treno_trophy`, `block`, `card_back`,
//!   `title_crest`, and the 4 original DMCA category fallbacks)
//! - Tab 2: Full `160×90` Gaia World Map (`maps/ff9_world.px`, auto-falling back to
//!   `maps/ff9_world_fallback.px` under `--original-art-only`)

use crate::data::{Data, Locale, pick4};
use crate::input::PromptGlyphs;
use crate::renderer::halfblock::{CardBackdrop, GraphicsMode, render_sprite_halfblock};
use crate::renderer::sprite_loader::Sprites;
use crate::theme::ThemePalette;
use crate::widgets::button_bar::HitRect;
use crate::widgets::card_detail::render_showcase_card;
use crate::widgets::{draw_centered_text, draw_text_clipped, render_ff9_panel};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
};
use tmt_core::{Arrows, Owner};

pub const UI_SPRITE_KEYS: [(&str, &str); 10] = [
    ("ui/coin_player.px", "Player Coin (coin_player)"),
    ("ui/coin_enemy.px", "Enemy Coin (coin_enemy)"),
    ("ui/treno_trophy.px", "Treno Trophy (treno_trophy)"),
    ("ui/block.px", "Stone Block (block)"),
    ("ui/card_back.px", "Card Back (card_back)"),
    ("ui/title_crest.px", "Title Crest (title_crest)"),
    ("ui/fallback_monster.px", "Fallback: Monster"),
    ("ui/fallback_summon.px", "Fallback: Summon"),
    ("ui/fallback_weapon.px", "Fallback: Weapon"),
    ("ui/fallback_airship.px", "Fallback: Airship/Misc"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GalleryTab {
    Cards,
    UiSprites,
    WorldMap,
}

impl GalleryTab {
    pub const ALL: [GalleryTab; 3] = [
        GalleryTab::Cards,
        GalleryTab::UiSprites,
        GalleryTab::WorldMap,
    ];

    pub const fn next(self) -> Self {
        match self {
            Self::Cards => Self::UiSprites,
            Self::UiSprites => Self::WorldMap,
            Self::WorldMap => Self::Cards,
        }
    }

    pub const fn prev(self) -> Self {
        match self {
            Self::Cards => Self::WorldMap,
            Self::UiSprites => Self::Cards,
            Self::WorldMap => Self::UiSprites,
        }
    }

    pub const fn label(self, locale: Locale) -> &'static str {
        match self {
            Self::Cards => pick4(locale, "100 卡牌", "100 卡牌", "100 Cards", "100 カード"),
            Self::UiSprites => pick4(
                locale,
                "10 UI 精灵",
                "10 UI 精靈",
                "10 UI Sprites",
                "10 UI スプライト",
            ),
            Self::WorldMap => pick4(
                locale,
                "盖亚世界地图 (160×90)",
                "蓋亞世界地圖 (160×90)",
                "Gaia World Map (160×90)",
                "ガイア世界地図 (160×90)",
            ),
        }
    }
}

#[derive(Debug, Clone)]
pub struct GalleryState {
    pub tab: GalleryTab,
    pub card_idx: usize,
    pub ui_idx: usize,
    pub backdrop: CardBackdrop,
    pub arrow_preset: usize,
    pub standalone: bool,
}

const ARROW_PRESETS: [u8; 5] = [
    0b0101_0101, // N, E, S, W
    0b1010_1010, // NE, SE, SW, NW
    0b1111_1111, // All 8
    0b0000_0111, // N, NE, E
    0b0000_0000, // None
];

impl GalleryState {
    pub fn new(standalone: bool) -> Self {
        Self {
            tab: GalleryTab::Cards,
            card_idx: 65, // Bahamut (#066) as iconic default
            ui_idx: 0,
            backdrop: CardBackdrop::Blue,
            arrow_preset: 2,
            standalone,
        }
    }

    pub fn move_up(&mut self) {
        match self.tab {
            GalleryTab::Cards => self.card_idx = (self.card_idx + 99) % 100,
            GalleryTab::UiSprites => {
                self.ui_idx = (self.ui_idx + UI_SPRITE_KEYS.len() - 1) % UI_SPRITE_KEYS.len();
            }
            GalleryTab::WorldMap => {}
        }
    }

    pub fn move_down(&mut self) {
        match self.tab {
            GalleryTab::Cards => self.card_idx = (self.card_idx + 1) % 100,
            GalleryTab::UiSprites => self.ui_idx = (self.ui_idx + 1) % UI_SPRITE_KEYS.len(),
            GalleryTab::WorldMap => {}
        }
    }

    pub fn cycle_backdrop(&mut self) {
        self.backdrop = self.backdrop.next_preview();
    }

    pub fn cycle_arrows(&mut self) {
        self.arrow_preset = (self.arrow_preset + 1) % ARROW_PRESETS.len();
    }

    pub fn current_arrows(&self) -> Arrows {
        Arrows(ARROW_PRESETS[self.arrow_preset])
    }
}

pub struct GalleryHitRects {
    pub tab_rects: [HitRect; 3],
    pub list_rects: Vec<(usize, HitRect)>,
}

#[allow(clippy::too_many_arguments)]
pub fn render_gallery(
    frame: &mut Frame,
    area: Rect,
    state: &GalleryState,
    data: &Data,
    sprites: &Sprites,
    locale: Locale,
    theme: &ThemePalette,
    glyphs: &PromptGlyphs,
    graphics_mode: GraphicsMode,
) -> GalleryHitRects {
    let buf = frame.buffer_mut();
    for y in area.y..(area.y + area.height) {
        for x in area.x..(area.x + area.width) {
            buf[(x, y)]
                .set_symbol(" ")
                .set_style(Style::default().bg(theme.bg));
        }
    }

    let mut tab_rects = [Rect::default(); 3];
    let mut list_rects = Vec::new();
    if area.width < 60 || area.height < 16 {
        draw_centered_text(
            buf,
            area,
            area.y + area.height / 2,
            "Terminal too small for Pixel Gallery (need 80×24+)",
            Style::default().fg(theme.warn).bg(theme.bg),
        );
        return GalleryHitRects {
            tab_rects,
            list_rects,
        };
    }

    // Header + Tab bar (3 rows)
    let header_rect = Rect::new(area.x, area.y, area.width, 3);
    let header_title = format!(
        "{} ({}/112)",
        pick4(
            locale,
            "像素美术画廊 (.px v3)",
            "像素美術畫廊 (.px v3)",
            "Pixel Art Gallery (.px v3)",
            "ピクセルアート画廊 (.px v3)",
        ),
        sprites.len()
    );
    let header_inner = render_ff9_panel(buf, header_rect, Some(&header_title), false, theme);
    let tab_w = (header_inner.width / 3).max(12);
    for (i, tab) in GalleryTab::ALL.iter().enumerate() {
        let r = Rect::new(
            header_inner.x + (i as u16) * tab_w,
            header_inner.y,
            tab_w,
            1,
        );
        tab_rects[i] = r;
        let active = state.tab == *tab;
        let style = if active {
            Style::default()
                .fg(theme.select_fg)
                .bg(theme.select_bg)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme.text_dim).bg(theme.panel_bg)
        };
        for x in r.x..(r.x + r.width).min(header_inner.x + header_inner.width) {
            buf[(x, r.y)].set_symbol(" ").set_style(style);
        }
        draw_centered_text(buf, r, r.y, tab.label(locale), style);
    }

    let footer_rect = Rect::new(area.x, area.y + area.height - 1, area.width, 1);
    let body_rect = Rect::new(
        area.x,
        area.y + 3,
        area.width,
        area.height.saturating_sub(4),
    );

    match state.tab {
        GalleryTab::Cards => {
            let list_w = (body_rect.width / 3).clamp(24, 38);
            let list_rect = Rect::new(body_rect.x, body_rect.y, list_w, body_rect.height);
            let view_rect = Rect::new(
                body_rect.x + list_w,
                body_rect.y,
                body_rect.width.saturating_sub(list_w),
                body_rect.height,
            );

            let list_title = pick4(locale, "卡牌目录", "卡牌目錄", "Card Roster", "カード一覧");
            let list_inner = render_ff9_panel(buf, list_rect, Some(list_title), true, theme);
            let visible_rows = list_inner.height as usize;
            let scroll = state.card_idx.saturating_sub(visible_rows / 2);
            let max_scroll = 100usize.saturating_sub(visible_rows);
            let start = scroll.min(max_scroll);

            for row in 0..visible_rows {
                let idx = start + row;
                if idx >= 100 {
                    break;
                }
                let y = list_inner.y + row as u16;
                let r = Rect::new(list_inner.x, y, list_inner.width, 1);
                list_rects.push((idx, r));
                let selected = idx == state.card_idx;
                let bg = if selected {
                    theme.select_bg
                } else {
                    theme.panel_bg
                };
                for x in r.x..(r.x + r.width) {
                    buf[(x, y)]
                        .set_symbol(" ")
                        .set_style(Style::default().bg(bg));
                }
                let name = data.card_name(locale, idx as u8);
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
                draw_text_clipped(
                    buf,
                    r,
                    r.x + 1,
                    y,
                    &format!("{mark} #{:03} {name}", idx + 1),
                    st,
                );
            }

            let view_inner = render_ff9_panel(
                buf,
                view_rect,
                Some(state.backdrop.label(locale)),
                false,
                theme,
            );
            let species_id = state.card_idx as u8;
            if let Some(sp) = data.cards.get(species_id) {
                let sample = sp.instantiate(state.current_arrows());
                let code = sample.display_code();
                let max_h = view_inner.height.saturating_sub(4).max(3);
                let art_h = max_h.min(22);
                let art_w = (art_h * 8 / 5)
                    .min(view_inner.width.saturating_sub(4))
                    .max(10)
                    .min(view_inner.width);
                let cx = view_inner.x + view_inner.width.saturating_sub(art_w) / 2;
                let cy = view_inner.y;
                let owner = match state.backdrop {
                    CardBackdrop::Blue => Some(Owner::Player),
                    CardBackdrop::Red => Some(Owner::Opponent),
                    _ => None,
                };
                render_showcase_card(
                    buf,
                    Rect::new(cx, cy, art_w, art_h),
                    species_id,
                    state.current_arrows(),
                    &code,
                    state.backdrop,
                    owner,
                    data,
                    sprites,
                    locale,
                    theme,
                    graphics_mode,
                );

                let info_y =
                    (cy + art_h + 1).min(view_inner.y + view_inner.height.saturating_sub(2));
                let name = data.card_name(locale, species_id);
                let stars = "★".repeat(usize::from((sp.rarity / 2).clamp(1, 5)));
                draw_centered_text(
                    buf,
                    view_inner,
                    info_y,
                    &format!(
                        "#{:03}  {}  ({} / {})  {}",
                        species_id + 1,
                        name,
                        sp.slug,
                        code,
                        stars
                    ),
                    Style::default()
                        .fg(theme.select_fg)
                        .bg(theme.panel_bg_alt)
                        .add_modifier(Modifier::BOLD),
                );
                let src = sprites
                    .card_or_fallback(species_id, &sp.sprite_key)
                    .map(|s| s.source.as_str())
                    .unwrap_or("text-only");
                draw_centered_text(
                    buf,
                    view_inner,
                    (info_y + 1).min(view_inner.y + view_inner.height.saturating_sub(1)),
                    &format!("{}  |  source: {}", sp.sprite_key, src),
                    Style::default().fg(theme.text_dim).bg(theme.panel_bg_alt),
                );
            }
        }
        GalleryTab::UiSprites => {
            let list_w = (body_rect.width / 3).clamp(24, 38);
            let list_rect = Rect::new(body_rect.x, body_rect.y, list_w, body_rect.height);
            let view_rect = Rect::new(
                body_rect.x + list_w,
                body_rect.y,
                body_rect.width.saturating_sub(list_w),
                body_rect.height,
            );
            let list_inner = render_ff9_panel(buf, list_rect, Some("UI Sprites"), true, theme);
            for (idx, &(_, label)) in UI_SPRITE_KEYS.iter().enumerate() {
                let y = list_inner.y + idx as u16;
                if y >= list_inner.y + list_inner.height {
                    break;
                }
                let r = Rect::new(list_inner.x, y, list_inner.width, 1);
                list_rects.push((idx, r));
                let selected = idx == state.ui_idx;
                let bg = if selected {
                    theme.select_bg
                } else {
                    theme.panel_bg
                };
                for x in r.x..(r.x + r.width) {
                    buf[(x, y)]
                        .set_symbol(" ")
                        .set_style(Style::default().bg(bg));
                }
                let mark = if selected { "☞" } else { " " };
                draw_text_clipped(
                    buf,
                    r,
                    r.x + 1,
                    y,
                    &format!("{mark} {label}"),
                    Style::default()
                        .fg(if selected {
                            theme.select_fg
                        } else {
                            theme.text
                        })
                        .bg(bg),
                );
            }

            let (key, label) = UI_SPRITE_KEYS[state.ui_idx.min(UI_SPRITE_KEYS.len() - 1)];
            let view_inner = render_ff9_panel(buf, view_rect, Some(label), false, theme);
            if let Some(sprite) = sprites.get(key) {
                let art_h = view_inner.height.saturating_sub(2).clamp(3, 22);
                let art_w = (art_h * 8 / 5)
                    .min(view_inner.width.saturating_sub(4))
                    .max(8)
                    .min(view_inner.width);
                let cx = view_inner.x + view_inner.width.saturating_sub(art_w) / 2;
                let cy = view_inner.y;
                render_sprite_halfblock(
                    buf,
                    Rect::new(cx, cy, art_w, art_h),
                    sprite,
                    CardBackdrop::NeutralMat,
                    theme,
                );
                draw_centered_text(
                    buf,
                    view_inner,
                    view_inner.y + view_inner.height.saturating_sub(1),
                    &format!("{key}  |  source: {}", sprite.source),
                    Style::default().fg(theme.text_dim).bg(theme.panel_bg_alt),
                );
            }
        }
        GalleryTab::WorldMap => {
            let map_inner = render_ff9_panel(
                buf,
                body_rect,
                Some("Gaia World Map — 160×90 / Fallback"),
                true,
                theme,
            );
            if let Some(sprite) = sprites.world_map() {
                let art_rect = Rect::new(
                    map_inner.x,
                    map_inner.y,
                    map_inner.width,
                    map_inner.height.saturating_sub(1),
                );
                render_sprite_halfblock(
                    buf,
                    art_rect,
                    sprite,
                    CardBackdrop::Solid(theme.bg),
                    theme,
                );
                let map_label = if sprite.is_original() {
                    "maps/ff9_world_fallback.px"
                } else {
                    "maps/ff9_world.px"
                };
                draw_centered_text(
                    buf,
                    map_inner,
                    map_inner.y + map_inner.height.saturating_sub(1),
                    &format!(
                        "{map_label}  |  14 Regions / 75 NPCs  |  source: {}",
                        sprite.source
                    ),
                    Style::default().fg(theme.accent).bg(theme.panel_bg_alt),
                );
            }
        }
    }

    // Footer prompt bar
    let hint = format!(
        " {} {}  {} {}  [Enter] {}  [I] {}  {} {}  {} {}  {} {}",
        glyphs.dir_ud(),
        pick4(locale, "切换", "切換", "Browse", "選択"),
        glyphs.prev_next_tab(),
        pick4(locale, "分类", "分類", "Category", "カテゴリ"),
        pick4(locale, "蓝/红渐变", "藍/紅漸層", "Backdrop", "背景切替"),
        pick4(locale, "箭头样式", "箭頭樣式", "Arrows", "矢印切替"),
        glyphs.render_mode(),
        pick4(locale, "像素/字符", "像素/字元", "Pixel/Text", "表示切替"),
        glyphs.theme(),
        pick4(locale, "主题", "主題", "Theme", "テーマ"),
        glyphs.cancel(),
        if state.standalone {
            pick4(locale, "退出", "退出", "Quit", "終了")
        } else {
            pick4(locale, "返回", "返回", "Back", "戻る")
        },
    );
    for x in footer_rect.x..(footer_rect.x + footer_rect.width) {
        buf[(x, footer_rect.y)]
            .set_symbol(" ")
            .set_style(Style::default().bg(theme.panel_bg_alt));
    }
    draw_text_clipped(
        buf,
        footer_rect,
        footer_rect.x,
        footer_rect.y,
        &hint,
        Style::default().fg(theme.text_dim).bg(theme.panel_bg_alt),
    );

    GalleryHitRects {
        tab_rects,
        list_rects,
    }
}
