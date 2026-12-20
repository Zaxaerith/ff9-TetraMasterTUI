// SPDX-License-Identifier: GPL-3.0-only
//! 100-Card Multi-Copy Collection Binder & 32-Rank Collector Hall (`widgets/binder.rs`).
//!
//! Features:
//! - Left 10×10 species grid (#001..#100) showing owned count, filterable (`All` / `Uncollected` / `Owned`)
//! - Right `32×40` high-res card showcase with live multi-copy browser (`[Q/E]` / `[PgUp/PgDn]`)
//!   displaying every owned copy's unique 8-way arrows and `PTDM` (curing legacy defect #12!)
//! - Toggleable **32-Rank Collector Hall** (`[Tab]` / button): explicitly clears full area first
//!   (zero border bleed!), breaks down `0..=1700` = Species `/1000` + Unique Arrows `/500` +
//!   `X/A` Upgrades `/200`, highlights current rank & gap to next rank.

use crate::app::career::{BinderFilter, BinderUi, COLLECTOR_RANK_TABLE, CareerProfile};
use crate::data::{Data, Locale, pick4};
use crate::input::PromptGlyphs;
use crate::renderer::halfblock::{CardBackdrop, GraphicsMode};
use crate::renderer::sprite_loader::Sprites;
use crate::theme::ThemePalette;
use crate::widgets::button_bar::{ButtonOrientation, ButtonSpec, HitRect, render_button_bar};
use crate::widgets::card_detail::{card_type_hint, render_showcase_card};
use crate::widgets::hand::format_arrow_compass;
use crate::widgets::{draw_centered_text, draw_text_clipped, render_ff9_panel};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
};
use tmt_core::{Arrows, COLLECTOR_MAX, INVENTORY_CAP, Owner};

pub struct BinderRenderOut {
    pub grid_cells: [HitRect; 100],
    pub footer_buttons: Vec<HitRect>,
}

#[allow(clippy::too_many_arguments)]
pub fn render_binder(
    frame: &mut Frame,
    area: Rect,
    ui: &BinderUi,
    career: &CareerProfile,
    data: &Data,
    sprites: &Sprites,
    locale: Locale,
    theme: &ThemePalette,
    glyphs: &PromptGlyphs,
    graphics_mode: GraphicsMode,
) -> BinderRenderOut {
    // Explicit full-screen clear before drawing either sub-view (zero border bleed!)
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

    let footer_h = 3u16;
    let body_h = area.height.saturating_sub(footer_h);
    let body = Rect::new(area.x, area.y, area.width, body_h);
    let footer = Rect::new(area.x, area.y + body_h, area.width, footer_h);

    let mut grid_cells = [Rect::default(); 100];

    if ui.show_collector_hall {
        render_collector_hall_body(frame, body, ui, career, locale, theme);
    } else {
        render_binder_grid_body(
            frame,
            body,
            ui,
            career,
            data,
            sprites,
            locale,
            theme,
            graphics_mode,
            &mut grid_cells,
        );
    }

    let toggle_lbl = if ui.show_collector_hall {
        pick4(
            locale,
            "[Tab] 返回百卡收藏册",
            "[Tab] 返回百卡收藏冊",
            "[Tab] Back to 10×10 Binder",
            "[Tab] 10×10図鑑へ戻る",
        )
    } else {
        pick4(
            locale,
            "[Tab] 32 级收藏家馆",
            "[Tab] 32 級收藏家館",
            "[Tab] 32-Rank Collector Hall",
            "[Tab] 32段階コレクター館",
        )
    };

    let footer_specs = [
        ButtonSpec::new(toggle_lbl, theme.arrow_gold),
        ButtonSpec::new(
            pick4(
                locale,
                "[Q/E] 切同种副本",
                "[Q/E] 切同種副本",
                "[Q/E] Cycle Copy",
                "[Q/E] コピー切替",
            ),
            theme.blue_accent,
        )
        .enabled(!ui.show_collector_hall),
        ButtonSpec::new(
            pick4(locale, "[F] 筛选", "[F] 篩選", "[F] Filter", "[F] 絞込"),
            theme.accent,
        )
        .enabled(!ui.show_collector_hall),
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
        &footer_specs,
        0,
        false,
        ButtonOrientation::Horizontal,
        1,
        theme,
        glyphs,
    );

    BinderRenderOut {
        grid_cells,
        footer_buttons,
    }
}

#[allow(clippy::too_many_arguments)]
fn render_binder_grid_body(
    frame: &mut Frame,
    body: Rect,
    ui: &BinderUi,
    career: &CareerProfile,
    data: &Data,
    sprites: &Sprites,
    locale: Locale,
    theme: &ThemePalette,
    graphics_mode: GraphicsMode,
    grid_cells: &mut [HitRect; 100],
) {
    let left_w = (body.width * 56 / 100).clamp(44, 76).min(body.width);
    let left_rect = Rect::new(body.x, body.y, left_w, body.height);
    let right_rect = Rect::new(
        body.x + left_w,
        body.y,
        body.width.saturating_sub(left_w),
        body.height,
    );

    let buf = frame.buffer_mut();
    let bd = career.collector_breakdown();
    let l_title = format!(
        "{} ({}/100 · {}/{} {} · Lv.{:02} {} · [F] {})",
        pick4(
            locale,
            "百卡收藏册",
            "百卡收藏冊",
            "100-Card Binder",
            "百カード図鑑"
        ),
        bd.unique_species,
        career.inventory.cards().len(),
        INVENTORY_CAP,
        pick4(locale, "张", "張", "cards", "枚"),
        bd.level.rank_number,
        bd.level.rank,
        ui.filter.label(locale),
    );
    let li = render_ff9_panel(buf, left_rect, Some(&l_title), true, theme);

    // 10×10 species grid
    let cell_w = (li.width / 10).max(4);
    let cell_h = (li.height / 10).clamp(1, 3);
    let grid_w = cell_w * 10;
    let grid_h = cell_h * 10;
    let start_x = li.x + li.width.saturating_sub(grid_w) / 2;
    let start_y = li.y + li.height.saturating_sub(grid_h) / 2;

    for (id, cell_slot) in grid_cells.iter_mut().enumerate() {
        let row = (id / 10) as u16;
        let col = (id % 10) as u16;
        let r = Rect::new(
            start_x + col * cell_w,
            start_y + row * cell_h,
            cell_w,
            cell_h,
        );
        if r.x + r.width > li.x + li.width || r.y + r.height > li.y + li.height {
            continue;
        }
        *cell_slot = r;

        let copies = career.copies_of_species(id as u8).len();
        let matches_filter = match ui.filter {
            BinderFilter::All => true,
            BinderFilter::Uncollected => copies == 0,
            BinderFilter::Owned => copies > 0,
        };
        let is_cur = id == ui.species_cursor;
        let bg = if is_cur {
            theme.select_bg
        } else if copies > 0 && matches_filter {
            theme.blue_dark
        } else {
            theme.panel_bg
        };
        let fg = if is_cur {
            theme.select_fg
        } else if !matches_filter {
            theme.border_subtle
        } else if copies > 0 {
            theme.text
        } else {
            theme.text_dim
        };

        for y in r.y..(r.y + r.height) {
            for x in r.x..(r.x + r.width) {
                buf[(x, y)]
                    .set_symbol(" ")
                    .set_style(Style::default().bg(bg));
            }
        }
        let label = if copies > 0 {
            format!("{:02}×{copies}", id + 1)
        } else {
            format!("{:02} ·", id + 1)
        };
        let st = Style::default().fg(fg).bg(bg).add_modifier(if is_cur {
            Modifier::BOLD
        } else {
            Modifier::empty()
        });
        draw_centered_text(buf, r, r.y + r.height / 2, &label, st);
    }

    // Right: High-Res 32×40 Showcase + Multi-Copy Arrow/PTDM Browser
    if right_rect.width >= 24 && right_rect.height >= 12 {
        let sid = ui.species_cursor.min(99) as u8;
        let sp = data.cards.get(sid);
        let name = data.card_name(locale, sid);
        let copies = career.copies_of_species(sid);
        let r_title = format!("#{:03} {name}  (×{})", sid + 1, copies.len());
        let ri = render_ff9_panel(buf, right_rect, Some(&r_title), false, theme);

        let active_copy = if copies.is_empty() {
            None
        } else {
            Some(copies[ui.copy_cursor % copies.len()])
        };

        let (arrows, code, backdrop, owner, card_type) = match active_copy {
            Some(c) => (
                c.arrows,
                c.display_code(),
                CardBackdrop::Blue,
                Some(Owner::Player),
                c.card_type,
            ),
            None => {
                let fallback_type = sp.map_or(tmt_core::CardType::P, |s| s.base_type);
                let fallback_code = sp
                    .map(|s| s.instantiate(Arrows(0)).display_code())
                    .unwrap_or_else(|| "0P00".into());
                (
                    Arrows(0),
                    fallback_code,
                    CardBackdrop::Dimmed,
                    None,
                    fallback_type,
                )
            }
        };

        let meta_rows = 7u16;
        let art_h = ri.height.saturating_sub(meta_rows).clamp(8, 20);
        let art_w = (art_h * 8 / 5).min(ri.width.saturating_sub(2)).max(14);
        let cx = ri.x + ri.width.saturating_sub(art_w) / 2;
        render_showcase_card(
            buf,
            Rect::new(cx, ri.y, art_w, art_h),
            sid,
            arrows,
            &code,
            backdrop,
            owner,
            data,
            sprites,
            locale,
            theme,
            graphics_mode,
        );

        let my = ri.y + art_h + 1;
        if my < ri.y + ri.height {
            let copy_hdr = if copies.is_empty() {
                pick4(
                    locale,
                    "未持有此物种（在盖亚世界挑战 NPC 夺取！）",
                    "未持有此物種（在蓋亞世界挑戰 NPC 奪取！）",
                    "Not yet owned — win from Gaia NPCs!",
                    "未所持（ガイア各地のNPCから獲得しよう！）",
                )
                .to_string()
            } else {
                let idx = (ui.copy_cursor % copies.len()) + 1;
                format!(
                    "◄  {} {idx}/{}  ►  [Q/E]",
                    pick4(locale, "持有副本", "持有副本", "Owned Copy", "所持コピー"),
                    copies.len()
                )
            };
            draw_centered_text(
                buf,
                ri,
                my,
                &copy_hdr,
                Style::default()
                    .fg(if copies.is_empty() {
                        theme.text_dim
                    } else {
                        theme.arrow_gold
                    })
                    .bg(theme.panel_bg)
                    .add_modifier(Modifier::BOLD),
            );

            if let Some(c) = active_copy {
                let compass = format_arrow_compass(c.arrows);
                draw_text_clipped(
                    buf,
                    ri,
                    ri.x + 2,
                    my + 2,
                    &format!(
                        "{}   PTDM: {}   ({}↗)",
                        compass[0],
                        code,
                        c.arrows.0.count_ones()
                    ),
                    Style::default().fg(theme.select_fg).bg(theme.panel_bg),
                );
                draw_text_clipped(
                    buf,
                    ri,
                    ri.x + 2,
                    my + 3,
                    &format!("{}   {}", compass[1], card_type_hint(card_type, locale)),
                    Style::default().fg(theme.text).bg(theme.panel_bg),
                );
                draw_text_clipped(
                    buf,
                    ri,
                    ri.x + 2,
                    my + 4,
                    &format!(
                        "{}   Raw: ATK {} · PDEF {} · MDEF {}",
                        compass[2], c.atk, c.pdef, c.mdef
                    ),
                    Style::default().fg(theme.text_dim).bg(theme.panel_bg),
                );
            } else if let Some(s) = sp {
                draw_centered_text(
                    buf,
                    ri,
                    my + 2,
                    &format!(
                        "Base: {} · Max {}/{}/{} · Tier {}",
                        s.base_type, s.max_atk, s.max_pdef, s.max_mdef, s.tier
                    ),
                    Style::default().fg(theme.text_dim).bg(theme.panel_bg),
                );
            }
        }
    }
}

fn render_collector_hall_body(
    frame: &mut Frame,
    body: Rect,
    ui: &BinderUi,
    career: &CareerProfile,
    locale: Locale,
    theme: &ThemePalette,
) {
    let buf = frame.buffer_mut();
    let bd = career.collector_breakdown();
    let title = format!(
        "★ {}  —  Lv.{:02}/32 {} ({}/{COLLECTOR_MAX} pts)",
        pick4(
            locale,
            "32 阶盖亚收藏家荣誉馆",
            "32 階蓋亞收藏家榮譽館",
            "32-Rank Gaia Collector Hall",
            "32段階ガイアコレクター館",
        ),
        bd.level.rank_number,
        bd.level.rank,
        bd.level.points,
    );
    let inner = render_ff9_panel(buf, body, Some(&title), true, theme);

    // Top Score Breakdown Panel (5 rows)
    let gap_txt = match bd.next_rank_points {
        Some(next) => format!(
            "{}: +{} pts",
            pick4(
                locale,
                "距下一阶还差",
                "距下一階還差",
                "To Next Rank",
                "次のランクまで"
            ),
            next.saturating_sub(bd.level.points)
        ),
        None => pick4(
            locale,
            "★ 已达成 1700 满分·终极收藏家！",
            "★ 已達成 1700 滿分·終極收藏家！",
            "★ MAX 1700 — THE COLLECTOR!",
            "★ 1700点満点・究極のコレクター！",
        )
        .to_string(),
    };

    draw_text_clipped(
        buf,
        inner,
        inner.x + 1,
        inner.y,
        &format!(
            "① {}: {:4} / 1000  ({}/100 × 10)",
            pick4(
                locale,
                "物种收集分",
                "物種收集分",
                "Species Score",
                "カード種スコア"
            ),
            bd.species_points,
            bd.unique_species
        ),
        Style::default()
            .fg(theme.blue_accent)
            .bg(theme.panel_bg)
            .add_modifier(Modifier::BOLD),
    );
    draw_text_clipped(
        buf,
        inner,
        inner.x + 1,
        inner.y + 1,
        &format!(
            "② {}: {:4} / 500   ({} unique arrow masks × 5)",
            pick4(
                locale,
                "独特箭头形态分",
                "獨特箭頭形態分",
                "Unique Arrow Score",
                "固有矢印スコア"
            ),
            bd.arrow_points,
            bd.unique_arrows
        ),
        Style::default().fg(theme.arrow_gold).bg(theme.panel_bg),
    );
    draw_text_clipped(
        buf,
        inner,
        inner.x + 1,
        inner.y + 2,
        &format!(
            "③ {}: {:4} / 200   (X: +1, A: +2)   |   {gap_txt}",
            pick4(
                locale,
                "进化类型加分",
                "進化類型加分",
                "X/A Upgrade Bonus",
                "X/A進化ボーナス"
            ),
            bd.upgrade_points
        ),
        Style::default().fg(theme.ok).bg(theme.panel_bg),
    );

    // 32-Rank Two-Column Table
    let table_y = inner.y + 4;
    let table_h = inner.height.saturating_sub(4);
    if table_h < 4 {
        return;
    }

    let col_w = inner.width / 2;
    let rows_per_col = (table_h as usize).min(16);
    let scroll = ui.hall_scroll.min(16usize.saturating_sub(rows_per_col));

    for row in 0..rows_per_col {
        for half in 0..2 {
            let rank_idx = half * 16 + scroll + row;
            if rank_idx >= COLLECTOR_RANK_TABLE.len() {
                continue;
            }
            let (pts, name) = COLLECTOR_RANK_TABLE[rank_idx];
            let rank_num = (rank_idx + 1) as u8;
            let achieved = bd.level.points >= pts;
            let is_cur = rank_num == bd.level.rank_number;

            let rx = inner.x + (half as u16) * col_w;
            let ry = table_y + row as u16;
            let r = Rect::new(rx, ry, col_w.saturating_sub(1), 1);

            let bg = if is_cur {
                theme.select_bg
            } else {
                theme.panel_bg
            };
            let fg = if is_cur {
                theme.select_fg
            } else if achieved {
                theme.ok
            } else {
                theme.text_dim
            };
            let st = Style::default().fg(fg).bg(bg).add_modifier(if is_cur {
                Modifier::BOLD
            } else {
                Modifier::empty()
            });
            for x in r.x..(r.x + r.width) {
                buf[(x, ry)].set_symbol(" ").set_style(st);
            }
            let mark = if is_cur {
                "☞"
            } else if achieved {
                "✓"
            } else {
                "·"
            };
            draw_text_clipped(
                buf,
                r,
                r.x + 1,
                ry,
                &format!("{mark} Lv.{rank_num:02}  {name:<16}  {pts:4} pts"),
                st,
            );
        }
    }
}
