// SPDX-License-Identifier: GPL-3.0-only
//! Gaia World Tour (`ff9_world.px` full sea-blue HD map with collision-free 14-region name labels,
//! compact 2×7 region selector, right sublocation tabs + NPC star list + signature `16×20` card dossier),
//! Dual-Column Deck Select, Treno 3-Round Tournament Stadium (`ui/treno_trophy.px`), and
//! 100-Card Overflow Discard (`widgets/world_map.rs`). Zero Emoji — width-1 safe symbols only.

use crate::app::career::{CareerProfile, DeckSelectUi, PendingDiscard, WorldFocus, WorldTourUi};
use crate::app::modes::wrap_text_width;
use crate::data::{Data, Locale, pick4, region_available};
use crate::input::PromptGlyphs;
use crate::renderer::halfblock::{CardBackdrop, GraphicsMode, render_sprite_halfblock};
use crate::renderer::sprite_loader::Sprites;
use crate::theme::ThemePalette;
use crate::widgets::button_bar::{ButtonOrientation, ButtonSpec, HitRect, render_button_bar};
use crate::widgets::card_detail::render_showcase_card;
use crate::widgets::hand::format_arrow_compass;
use crate::widgets::{
    ai_stars, draw_centered_text, draw_row_with_right_badge, draw_text_clipped,
    format_progress_bar, render_ff9_panel, render_royal_panel, truncate_ellipsis,
};
use ratatui::{
    Frame,
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
};
use tmt_core::{Arrows, HAND_SIZE, INVENTORY_CAP, Owner, TournamentAdvance, WorldMapAnchor};
use unicode_width::UnicodeWidthStr;

const GAIA_SEA_BG: Color = Color::Rgb(0x16, 0x2C, 0x3E);
const GAIA_PLATE_BG: Color = Color::Rgb(0x12, 0x20, 0x30);

/// Map a canonical `WorldMapAnchor` (`160×90` / `96×54`) onto a cell `(x, y)` strictly
/// inside `map_area`, matching `render_grid_halfblock`'s aspect-ratio-preserving fit.
pub fn map_anchor_to_cell(anchor: WorldMapAnchor, map_area: Rect) -> Option<(u16, u16)> {
    if map_area.width == 0 || map_area.height == 0 {
        return None;
    }
    let grid_w: usize = 160;
    let grid_h: usize = 90;
    let area_px_w = usize::from(map_area.width);
    let area_px_h = usize::from(map_area.height) * 2;

    let (draw_px_w, draw_px_h) = if grid_w * area_px_h >= area_px_w * grid_h {
        let w = area_px_w;
        let h = (area_px_w * grid_h / grid_w).max(2);
        (w, h.min(area_px_h))
    } else {
        let h = area_px_h;
        let w = (area_px_h * grid_w / grid_h).max(1);
        (w.min(area_px_w), h)
    };

    let pad_x = (area_px_w - draw_px_w) / 2;
    let pad_y = (area_px_h - draw_px_h) / 2;

    let ax = usize::from(anchor.x160).min(grid_w - 1);
    let ay = usize::from(anchor.y90).min(grid_h - 1);
    let px = pad_x + (ax * draw_px_w / grid_w);
    let py = pad_y + (ay * draw_px_h / grid_h);

    let cx = map_area.x + (px as u16).min(map_area.width - 1);
    let cy = map_area.y + ((py / 2) as u16).min(map_area.height - 1);
    Some((cx, cy))
}

/// Greedy non-overlapping collision-avoiding label placement (aligned with TTT `widgets/world_map.rs`).
/// Prioritizes indices in `order` so the selected region always claims the nearest free slot.
pub fn place_non_overlapping_labels(
    map_rect: Rect,
    pins: &[Rect; 14],
    tag_widths: &[u16; 14],
    order: &[usize],
) -> [Rect; 14] {
    let mut labels = [Rect::default(); 14];
    if map_rect.width == 0 || map_rect.height == 0 {
        return labels;
    }
    for &idx in order {
        let pin = pins[idx];
        let tag_w = tag_widths[idx];
        if pin.width == 0 || tag_w == 0 || tag_w > map_rect.width {
            continue;
        }
        let best = (map_rect.y..map_rect.bottom())
            .flat_map(|y| {
                (map_rect.x..=(map_rect.right() - tag_w)).map(move |x| Rect::new(x, y, tag_w, 1))
            })
            .filter(|rect| {
                !pins
                    .iter()
                    .chain(labels.iter())
                    .filter(|o| o.width > 0 && o.height > 0)
                    .any(|other| rect.intersects(*other))
            })
            .min_by_key(|rect| {
                let dx = if pin.x < rect.x {
                    rect.x - pin.x
                } else {
                    pin.x.saturating_sub(rect.right() - 1)
                };
                let dy = pin.y.abs_diff(rect.y);
                (dx + dy * 2, dy, pin.x.abs_diff(rect.x + tag_w / 2))
            });
        if let Some(rect) = best {
            labels[idx] = rect;
        }
    }
    labels
}

fn render_unicode_gaia_backdrop(buf: &mut Buffer, area: Rect) {
    let wave_fg = Color::Rgb(0x28, 0x4A, 0x66);
    for y in area.y..(area.y + area.height) {
        for x in area.x..(area.x + area.width) {
            let sym = if (usize::from(x) + usize::from(y) * 2).is_multiple_of(7) {
                "~"
            } else {
                " "
            };
            buf[(x, y)]
                .set_symbol(sym)
                .set_style(Style::default().fg(wave_fg).bg(GAIA_SEA_BG));
        }
    }
}

pub struct WorldTourRenderOut {
    pub map_pins: [HitRect; 14],
    pub map_labels: [HitRect; 14],
    pub region_rects: Vec<HitRect>,
    pub subloc_tabs: Vec<HitRect>,
    pub npc_rects: Vec<HitRect>,
    pub footer_buttons: Vec<HitRect>,
}

/// Render the full TTT-aligned Gaia Career World Tour screen (0% dead black void, zero emojis!):
/// - Top: 3-row Royal Double-Bordered Status Overview Header
/// - Left (58%): Top ~64% HD sea-blue Gaia Map with non-overlapping region tags + legend;
///   Bottom ~36% compact 2×7 14-region quick selector
/// - Right (42%): Top 3-row sublocation tabs + Middle NPC list with AI stars + Bottom mounted
///   3-section NPC Dossier Card with signature `16×20` card face & story chapter progress bar
/// - Bottom: 3-row clickable `ButtonBar`
#[allow(clippy::too_many_arguments)]
pub fn render_world_tour(
    frame: &mut Frame,
    area: Rect,
    ui: &WorldTourUi,
    career: &CareerProfile,
    data: &Data,
    sprites: &Sprites,
    locale: Locale,
    theme: &ThemePalette,
    glyphs: &PromptGlyphs,
    graphics_mode: GraphicsMode,
    pulse_on: bool,
) -> WorldTourRenderOut {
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

    let hdr_h = 3u16;
    let footer_h = 3u16;
    let body_h = area.height.saturating_sub(hdr_h + footer_h);
    let hdr_rect = Rect::new(area.x, area.y, area.width, hdr_h);
    let body = Rect::new(area.x, area.y + hdr_h, area.width, body_h);
    let footer = Rect::new(area.x, area.y + hdr_h + body_h, area.width, footer_h);

    let left_w = (body.width * 58 / 100).clamp(46, 98).min(body.width);
    let right_w = body.width.saturating_sub(left_w);
    let left_col = Rect::new(body.x, body.y, left_w, body.height);
    let right_col = Rect::new(body.x + left_w, body.y, right_w, body.height);

    // Left split: ~64% huge HD Gaia map + ~36% compact 2×7 14-region selector (min 9 rows for 7 rows + border)
    let reg_h = if left_col.width >= 38 { 9u16 } else { 11u16 }
        .min(left_col.height.saturating_sub(8))
        .max(5);
    let map_panel = Rect::new(
        left_col.x,
        left_col.y,
        left_col.width,
        left_col.height.saturating_sub(reg_h),
    );
    let reg_panel = Rect::new(
        left_col.x,
        left_col.y + map_panel.height,
        left_col.width,
        reg_h,
    );

    let mut map_pins = [Rect::default(); 14];
    let map_labels;
    let mut region_rects = Vec::with_capacity(14);
    let mut subloc_tabs = Vec::new();
    let mut npc_rects = Vec::new();
    let can_advance = career.can_advance_chapter(data);

    {
        let buf = frame.buffer_mut();
        let region = ui.current_region(data);
        let reg_name = data.text(locale, &region.name_key);
        let bd = career.collector_breakdown();

        // 1. Top 3-Row Royal Double-Bordered Career Status Overview Header
        let hi = render_royal_panel(
            buf,
            hdr_rect,
            Some(pick4(
                locale,
                "盖亚世界巡礼 · Gaia World Tour",
                "蓋亞世界巡禮 · Gaia World Tour",
                "Gaia World Tour · Career",
                "ガイア世界巡礼 · キャリア",
            )),
            theme.panel_bg,
            theme.border_focus,
            theme,
        );
        let chap_tag = match career.next_unlockable_chapter(data) {
            Some(node) => format!("Disc {} · {}", node.disc, data.text(locale, &node.name_key)),
            None => pick4(
                locale,
                "Disc 4 · 全区域解锁",
                "Disc 4 · 全區域解鎖",
                "Disc 4 · All Unlocked",
                "Disc 4 · 全解放",
            )
            .to_string(),
        };
        let hdr_line = format!(
            " ★ Lv.{:02} {} ({}/1700) │ {}/100 {} │ {}/{} {} │ {}W/{}L/{}D │ {} │ {} ",
            bd.level.rank_number,
            bd.level.rank,
            bd.level.points,
            bd.unique_species,
            pick4(locale, "物种", "物種", "Sp", "種"),
            career.inventory.cards().len(),
            INVENTORY_CAP,
            pick4(locale, "库存", "庫存", "Cards", "所持"),
            career.wins,
            career.losses,
            career.draws,
            reg_name,
            chap_tag,
        );
        draw_text_clipped(
            buf,
            hi,
            hi.x,
            hi.y,
            &hdr_line,
            Style::default()
                .fg(theme.select_fg)
                .bg(theme.panel_bg)
                .add_modifier(Modifier::BOLD),
        );

        // 2. Left-Top: Huge Sea-Blue Full-Bleed Gaia World Map + Non-Overlapping 14-Region Labels
        let map_title = format!(
            "{} · 14 {} / 75 NPC",
            pick4(
                locale,
                "盖亚大陆地图",
                "蓋亞大陸地圖",
                "Gaia World Map",
                "ガイア世界地図"
            ),
            pick4(locale, "地区", "地區", "Regions", "地域")
        );
        let map_inner = render_ff9_panel(buf, map_panel, Some(&map_title), false, theme);
        let show_legend = map_inner.height >= 8;
        let map_h = if show_legend {
            map_inner.height.saturating_sub(1)
        } else {
            map_inner.height
        };
        let map_rect = Rect::new(map_inner.x, map_inner.y, map_inner.width, map_h);

        // Fill entire map_rect with deep maritime Gaia sea blue (eliminates black sidebars!)
        for y in map_rect.y..(map_rect.y + map_rect.height) {
            for x in map_rect.x..(map_rect.x + map_rect.width) {
                buf[(x, y)]
                    .set_symbol(" ")
                    .set_style(Style::default().bg(GAIA_SEA_BG));
            }
        }

        if graphics_mode == GraphicsMode::Halfblock
            && let Some(map_sprite) = sprites.world_map()
            && map_rect.width >= 20
            && map_rect.height >= 8
        {
            render_sprite_halfblock(
                buf,
                map_rect,
                map_sprite,
                CardBackdrop::Solid(GAIA_SEA_BG),
                theme,
            );
        } else {
            render_unicode_gaia_backdrop(buf, map_rect);
        }

        // Compute pin rects and tag strings for all 14 regions
        let mut tags: Vec<String> = Vec::with_capacity(14);
        let mut tag_widths = [0u16; 14];
        for (idx, reg) in data.world.regions.iter().enumerate().take(14) {
            let unlocked = region_available(reg, &career.progress_flags);
            let is_sel = idx == ui.region_idx;
            let show_tag = is_sel
                || unlocked
                || matches!(
                    reg.id.as_str(),
                    "alexandria" | "lindblum" | "treno" | "daguerreo" | "memoria"
                );
            let name = data.text(locale, &reg.name_key);
            let tag = if show_tag {
                let suffix = if reg.id == "treno" {
                    "★"
                } else if reg.id == "memoria" {
                    "◆"
                } else {
                    ""
                };
                format!("{name}{suffix}")
            } else {
                String::new()
            };
            tag_widths[idx] = tag.width() as u16;
            tags.push(tag);

            if let Some(anchor) = reg.map_anchor
                && let Some((ax, ay)) = map_anchor_to_cell(anchor, map_rect)
            {
                map_pins[idx] = Rect::new(ax, ay, 1, 1);
            }
        }

        // Placement priority: selected region FIRST, then unlocked regions, then key landmarks
        let mut order = Vec::with_capacity(14);
        order.push(ui.region_idx.min(13));
        for (idx, reg) in data.world.regions.iter().enumerate().take(14) {
            if idx != ui.region_idx && region_available(reg, &career.progress_flags) {
                order.push(idx);
            }
        }
        for (idx, _) in data.world.regions.iter().enumerate().take(14) {
            if !order.contains(&idx) && tag_widths[idx] > 0 {
                order.push(idx);
            }
        }
        map_labels = place_non_overlapping_labels(map_rect, &map_pins, &tag_widths, &order);

        // Draw pins and non-overlapping labels cleanly onto Buffer
        for (idx, reg) in data.world.regions.iter().enumerate().take(14) {
            let pin = map_pins[idx];
            if pin.width == 0 {
                continue;
            }
            let unlocked = region_available(reg, &career.progress_flags);
            let is_sel = idx == ui.region_idx;

            let (pin_sym, pin_style, label_style) = if is_sel {
                (
                    if pulse_on { "◎" } else { "◉" },
                    Style::default()
                        .fg(Color::Black)
                        .bg(theme.arrow_gold)
                        .add_modifier(Modifier::BOLD),
                    Style::default()
                        .fg(Color::Black)
                        .bg(theme.arrow_gold)
                        .add_modifier(Modifier::BOLD),
                )
            } else if reg.id == "treno" {
                (
                    "★",
                    Style::default()
                        .fg(theme.arrow_gold)
                        .bg(GAIA_PLATE_BG)
                        .add_modifier(Modifier::BOLD),
                    Style::default()
                        .fg(if unlocked {
                            theme.arrow_gold
                        } else {
                            theme.text_dim
                        })
                        .bg(GAIA_PLATE_BG),
                )
            } else if reg.id == "memoria" {
                (
                    "◆",
                    Style::default()
                        .fg(theme.red_accent)
                        .bg(GAIA_PLATE_BG)
                        .add_modifier(Modifier::BOLD),
                    Style::default()
                        .fg(if unlocked {
                            theme.red_accent
                        } else {
                            theme.text_dim
                        })
                        .bg(GAIA_PLATE_BG),
                )
            } else if unlocked {
                (
                    "●",
                    Style::default().fg(theme.ok).bg(GAIA_PLATE_BG),
                    Style::default().fg(theme.text).bg(GAIA_PLATE_BG),
                )
            } else {
                (
                    "·",
                    Style::default().fg(theme.text_dim).bg(GAIA_SEA_BG),
                    Style::default().fg(theme.text_dim).bg(GAIA_PLATE_BG),
                )
            };

            buf[(pin.x, pin.y)].set_symbol(pin_sym).set_style(pin_style);
            let lr = map_labels[idx];
            if lr.width > 0 {
                buf.set_string(lr.x, lr.y, &tags[idx], label_style);
            }
        }

        if show_legend {
            let ly = map_inner.y + map_h;
            for x in map_inner.x..(map_inner.x + map_inner.width) {
                buf[(x, ly)]
                    .set_symbol(" ")
                    .set_style(Style::default().bg(theme.panel_bg_alt));
            }
            draw_text_clipped(
                buf,
                map_inner,
                map_inner.x + 1,
                ly,
                pick4(
                    locale,
                    "◎选中  ●已解锁  ★特雷诺斗技场  ◆记忆之场所  ·未解锁  (支持鼠标点击地图切换)",
                    "◎選中  ●已解鎖  ★特雷諾鬥技場  ◆記憶之場所  ·未解鎖  (支援滑鼠點擊地圖切換)",
                    "◎Selected  ●Unlocked  ★Treno Stadium  ◆Memoria  ·Locked  (Click map pins!)",
                    "◎選択中  ●解放済  ★トレノ大会  ◆記憶の場所  ·未解放  (地図クリック切替)",
                ),
                Style::default().fg(theme.text_dim).bg(theme.panel_bg_alt),
            );
        }

        // 3. Left-Bottom: Compact 2-Column × 7-Row 14-Region Quick Selector (ZERO emojis!)
        let reg_title = pick4(
            locale,
            "14 地区快速切换 (点击或 ←/→ 切栏)",
            "14 地區快速切換 (點擊或 ←/→ 切欄)",
            "14 Regions Quick Selector",
            "全14地域クイック選択",
        );
        let ri_box = render_ff9_panel(
            buf,
            reg_panel,
            Some(reg_title),
            ui.focus == WorldFocus::Regions,
            theme,
        );
        let two_col = ri_box.width >= 36;
        let rows_per_col = if two_col { 7 } else { 14 };
        let col_w = if two_col {
            ri_box.width / 2
        } else {
            ri_box.width
        };

        for (idx, reg) in data.world.regions.iter().enumerate().take(14) {
            let col = idx / rows_per_col;
            let row = idx % rows_per_col;
            let rx = ri_box.x + (col as u16) * col_w;
            let ry = ri_box.y + row as u16;
            if ry >= ri_box.y + ri_box.height {
                region_rects.push(Rect::default());
                continue;
            }
            let rw = if two_col && col == 0 {
                col_w.saturating_sub(1)
            } else {
                (ri_box.x + ri_box.width).saturating_sub(rx)
            };
            let r = Rect::new(rx, ry, rw, 1);
            region_rects.push(r);

            let unlocked = region_available(reg, &career.progress_flags);
            let beaten = reg
                .npcs
                .iter()
                .filter(|n| career.defeated_npcs.contains_key(&n.id))
                .count();
            let all_beaten = !reg.npcs.is_empty() && beaten == reg.npcs.len();
            let sel = idx == ui.region_idx;

            let bg = if sel { theme.select_bg } else { theme.panel_bg };
            let fg = if sel {
                theme.select_fg
            } else if all_beaten {
                theme.ok
            } else if unlocked {
                theme.text
            } else {
                theme.text_dim
            };
            let st = Style::default().fg(fg).bg(bg).add_modifier(if sel {
                Modifier::BOLD
            } else {
                Modifier::empty()
            });
            for x in r.x..(r.x + r.width) {
                buf[(x, ry)].set_symbol(" ").set_style(st);
            }
            let ptr = if sel { "☞" } else { " " };
            let icon = if all_beaten {
                "★"
            } else if unlocked {
                "●"
            } else {
                "×"
            };
            let name = data.text(locale, &reg.name_key);
            let badge = format!("{beaten}/{}", reg.npcs.len());
            draw_row_with_right_badge(
                buf,
                r,
                r.x + 1,
                &format!("{ptr} {icon} {name}"),
                st,
                &badge,
                Style::default()
                    .fg(if sel {
                        theme.arrow_gold
                    } else {
                        theme.text_dim
                    })
                    .bg(bg),
            );
        }

        // 4. Right Column (42%): Sublocation Tabs + NPC List + Signature Card Dossier (0% void!)
        if right_col.width >= 26 && right_col.height >= 14 {
            let sub_h = 3u16;
            let dossier_h = (right_col.height * 46 / 100)
                .clamp(12, 17)
                .min(right_col.height.saturating_sub(sub_h + 4));
            let npc_h = right_col.height.saturating_sub(sub_h + dossier_h);

            let sub_rect = Rect::new(right_col.x, right_col.y, right_col.width, sub_h);
            let npc_rect = Rect::new(right_col.x, right_col.y + sub_h, right_col.width, npc_h);
            let dos_rect = Rect::new(
                right_col.x,
                right_col.y + sub_h + npc_h,
                right_col.width,
                dossier_h,
            );

            // 4A. Right-Top: Horizontal Sublocation Tab Bar + `[F]` Filter Badge
            let sub_title = format!("{reg_name} · [F] {}", ui.filter.label(locale));
            let sub_inner = render_ff9_panel(
                buf,
                sub_rect,
                Some(&sub_title),
                ui.focus == WorldFocus::Locations,
                theme,
            );
            let n_locs = region.locations.len();
            if sub_inner.height >= 1 && n_locs > 0 {
                let tab_w = (sub_inner.width / n_locs as u16).max(6);
                for (i, loc) in region.locations.iter().enumerate() {
                    let tx = sub_inner.x + (i as u16) * tab_w;
                    if tx >= sub_inner.x + sub_inner.width {
                        break;
                    }
                    let tw = tab_w.min((sub_inner.x + sub_inner.width).saturating_sub(tx));
                    let tr = Rect::new(tx, sub_inner.y, tw, 1);
                    subloc_tabs.push(tr);
                    let active = i == ui.location_idx;
                    let st = if active {
                        Style::default()
                            .fg(theme.select_fg)
                            .bg(theme.select_bg)
                            .add_modifier(Modifier::BOLD)
                    } else {
                        Style::default().fg(theme.text_dim).bg(theme.panel_bg)
                    };
                    for x in tr.x..(tr.x + tr.width) {
                        buf[(x, tr.y)].set_symbol(" ").set_style(st);
                    }
                    let lname = data.text(locale, &loc.name_key);
                    let lbl = if active {
                        format!(
                            "[{}]",
                            truncate_ellipsis(lname, tw.saturating_sub(2) as usize)
                        )
                    } else {
                        format!(
                            " {}",
                            truncate_ellipsis(lname, tw.saturating_sub(1) as usize)
                        )
                    };
                    buf.set_string(tr.x, tr.y, lbl, st);
                }
            }

            // 4B. Right-Middle: NPC Challengers List with AI Stars
            let npcs = ui.filtered_npcs(data, career);
            let clamped_npc = ui.npc_idx.min(npcs.len().saturating_sub(1));
            let npc_title = format!(
                "{} ({}/{})",
                pick4(
                    locale,
                    "可挑战牌手",
                    "可挑戰牌手",
                    "NPC Challengers",
                    "対戦NPC"
                ),
                if npcs.is_empty() { 0 } else { clamped_npc + 1 },
                npcs.len(),
            );
            let nl_inner = render_ff9_panel(
                buf,
                npc_rect,
                Some(&npc_title),
                ui.focus == WorldFocus::Npcs,
                theme,
            );
            let unlocked = region_available(region, &career.progress_flags);
            if npcs.is_empty() {
                draw_text_clipped(
                    buf,
                    nl_inner,
                    nl_inner.x + 1,
                    nl_inner.y + 1,
                    pick4(
                        locale,
                        "当前子地点无符合条件牌手（按 [ / ] 切子地点或 [F] 切筛选）",
                        "目前子地點無符合條件牌手（按 [ / ] 切子地點或 [F] 切篩選）",
                        "No NPCs here (use [ / ] for locations or [F] for filter).",
                        "この拠点に該当NPCなし（[ / ]または[F]で切替）。",
                    ),
                    Style::default().fg(theme.text_dim).bg(theme.panel_bg),
                );
            } else {
                let max_rows = nl_inner.height as usize;
                let scroll = clamped_npc
                    .saturating_sub(max_rows / 2)
                    .min(npcs.len().saturating_sub(max_rows));
                for (row_idx, npc) in npcs.iter().skip(scroll).take(max_rows).enumerate() {
                    let real_idx = scroll + row_idx;
                    let y = nl_inner.y + row_idx as u16;
                    let r = Rect::new(nl_inner.x, y, nl_inner.width, 1);
                    npc_rects.push(r);
                    let sel = real_idx == clamped_npc;
                    let wins = career.defeated_npcs.get(&npc.id).copied().unwrap_or(0);
                    let avail = unlocked && npc.is_available(&career.progress_flags);

                    let bg = if sel { theme.select_bg } else { theme.panel_bg };
                    let fg = if sel {
                        theme.select_fg
                    } else if wins > 0 {
                        theme.ok
                    } else if avail {
                        theme.text
                    } else {
                        theme.text_dim
                    };
                    let st = Style::default().fg(fg).bg(bg).add_modifier(if sel {
                        Modifier::BOLD
                    } else {
                        Modifier::empty()
                    });
                    for x in r.x..(r.x + r.width) {
                        buf[(x, y)].set_symbol(" ").set_style(st);
                    }
                    let ptr = if sel { "☞" } else { " " };
                    let icon = if wins > 0 {
                        "★"
                    } else if avail {
                        "●"
                    } else {
                        "×"
                    };
                    let name = data.text(locale, &npc.name_key);
                    let badge = format!("{} {}W", ai_stars(npc.ai_level), wins);
                    draw_row_with_right_badge(
                        buf,
                        r,
                        r.x + 1,
                        &format!("{ptr} {icon} {name}"),
                        st,
                        &badge,
                        Style::default()
                            .fg(if sel { theme.arrow_gold } else { theme.accent })
                            .bg(bg),
                    );
                }
            }

            // 4C. Right-Bottom: Mounted 3-Section NPC Dossier + Signature `16×20` Card + Chapter Progress Bar
            let selected_npc = npcs
                .get(clamped_npc)
                .copied()
                .or_else(|| region.npcs.first());
            let dos_title = pick4(
                locale,
                "牌手档案 · 招牌卡牌与章节进度",
                "牌手檔案 · 招牌卡牌與章節進度",
                "NPC Dossier · Ace Card & Story",
                "NPC詳細 · エースカード＆物語",
            );
            let di = render_ff9_panel(buf, dos_rect, Some(dos_title), false, theme);

            let show_ace_card = di.width >= 38 && di.height >= 9;
            let card_w = if show_ace_card { 14u16 } else { 0 };
            let text_x = di.x + if show_ace_card { card_w + 2 } else { 1 };
            let text_w = (di.x + di.width).saturating_sub(text_x);
            let text_area = Rect::new(text_x, di.y, text_w, di.height);

            if let Some(npc) = selected_npc {
                // Signature Ace card (highest species ID in NPC's 16-slot PS1 pool)
                let ace_id = npc.card_pool.iter().copied().max().unwrap_or(0);
                if show_ace_card {
                    let ch = di.height.saturating_sub(2).clamp(8, 11);
                    let card_rect = Rect::new(di.x + 1, di.y, card_w, ch);
                    let code = data
                        .cards
                        .get(ace_id)
                        .map(|s| s.instantiate(Arrows(0b1111_0101)).display_code())
                        .unwrap_or_else(|| "0P00".into());
                    render_showcase_card(
                        buf,
                        card_rect,
                        ace_id,
                        Arrows(0b1111_0101),
                        &code,
                        CardBackdrop::Red,
                        Some(Owner::Opponent),
                        data,
                        sprites,
                        locale,
                        theme,
                        graphics_mode,
                    );
                    draw_centered_text(
                        buf,
                        Rect::new(di.x + 1, di.y + ch, card_w, 1),
                        di.y + ch,
                        &truncate_ellipsis(data.card_name(locale, ace_id), card_w as usize),
                        Style::default().fg(theme.red_accent).bg(theme.panel_bg),
                    );
                }

                let npc_name = data.text(locale, &npc.name_key);
                let wins = career.defeated_npcs.get(&npc.id).copied().unwrap_or(0);
                draw_text_clipped(
                    buf,
                    text_area,
                    text_x,
                    di.y,
                    &format!("{npc_name}  {}  ({wins}W)", ai_stars(npc.ai_level)),
                    Style::default()
                        .fg(theme.select_fg)
                        .bg(theme.panel_bg)
                        .add_modifier(Modifier::BOLD),
                );

                // Personality dialogue (post-match win/lose/draw or pre-match challenge)
                let dialogue_txt = match &ui.last_dialogue {
                    Some((id, text)) if id == &npc.id => text.as_str(),
                    _ => CareerProfile::npc_dialogue(data, npc, "challenge", locale),
                };
                let wrapped = wrap_text_width(&format!("「{dialogue_txt}」"), text_w as usize, 3);
                for (i, line) in wrapped.iter().enumerate() {
                    draw_text_clipped(
                        buf,
                        text_area,
                        text_x,
                        di.y + 1 + i as u16,
                        line,
                        Style::default().fg(theme.arrow_gold).bg(theme.panel_bg),
                    );
                }

                // Notable cards from 16-slot PS1 pool
                let mut pool = npc.card_pool.clone();
                pool.sort_unstable();
                pool.dedup();
                let pool_names: Vec<String> = pool
                    .iter()
                    .rev()
                    .take(4)
                    .map(|&id| {
                        let stars = data.cards.get(id).map_or(1, |s| (s.rarity / 2).clamp(1, 5));
                        format!(
                            "{}({})",
                            data.card_name(locale, id),
                            "★".repeat(usize::from(stars.min(3)))
                        )
                    })
                    .collect();
                let pool_y = di.y + 1 + (wrapped.len() as u16).max(1) + 1;
                if pool_y + 2 < di.y + di.height {
                    draw_text_clipped(
                        buf,
                        text_area,
                        text_x,
                        pool_y,
                        &format!(
                            "{}: {}",
                            pick4(locale, "招牌卡池", "招牌卡池", "Ace Pool", "使用カード"),
                            pool_names.join(" · ")
                        ),
                        Style::default().fg(theme.text).bg(theme.panel_bg),
                    );
                }
            }

            // Story Chapter Progress Bar pinned cleanly at bottom of Dossier
            let chap_y = di.y + di.height.saturating_sub(2);
            if chap_y > di.y {
                let (chap_line, chap_color) =
                    if let Some(next_node) = career.next_unlockable_chapter(data) {
                        let cname = data.text(locale, &next_node.name_key);
                        let bar = format_progress_bar(usize::from(can_advance), 1, 8);
                        if can_advance {
                            (
                                format!(
                                    "★ Disc {} · {cname} {bar} {}",
                                    next_node.disc,
                                    pick4(
                                        locale,
                                        "按 [F5] 启程！",
                                        "按 [F5] 啟程！",
                                        "[F5] Embark!",
                                        "[F5] 進む！"
                                    )
                                ),
                                theme.ok,
                            )
                        } else {
                            (
                                format!(
                                    "▸ Disc {} · {cname} {bar} {}",
                                    next_node.disc,
                                    pick4(
                                        locale,
                                        "赢 1 局解锁",
                                        "贏 1 局解鎖",
                                        "Win 1 match",
                                        "1勝で解放"
                                    )
                                ),
                                theme.text_dim,
                            )
                        }
                    } else {
                        (
                            pick4(
                                locale,
                                "★ 全 14 地区与记忆之场所已全部解锁！",
                                "★ 全 14 地區與記憶之場所已全部解鎖！",
                                "★ All 14 Regions & Memoria unlocked!",
                                "★ 全14地域・記憶の場所すべて解放済み！",
                            )
                            .to_string(),
                            theme.arrow_gold,
                        )
                    };
                draw_text_clipped(
                    buf,
                    di,
                    di.x + 1,
                    chap_y + 1,
                    &chap_line,
                    Style::default()
                        .fg(chap_color)
                        .bg(theme.panel_bg)
                        .add_modifier(Modifier::BOLD),
                );
            }
        }
    }

    // 5. Bottom 3-Row Clickable ButtonBar
    let adv_spec = ButtonSpec::new(
        pick4(
            locale,
            "[F5] ★ 推进章节",
            "[F5] ★ 推進章節",
            "[F5] ★ Next Chapter",
            "[F5] ★ 章を進める",
        ),
        theme.ok,
    )
    .enabled(can_advance);

    let footer_specs = [
        ButtonSpec::new(
            pick4(
                locale,
                "[Enter] 组牌挑战",
                "[Enter] 組牌挑戰",
                "[Enter] Duel NPC",
                "[Enter] 対戦開始",
            ),
            theme.accent,
        ),
        ButtonSpec::new(
            pick4(locale, "[F] 筛选", "[F] 篩選", "[F] Filter", "[F] 絞込"),
            theme.blue_accent,
        ),
        adv_spec,
        ButtonSpec::new(
            pick4(
                locale,
                "[C] 特雷诺锦标赛",
                "[C] 特雷諾錦標賽",
                "[C] Treno Cup",
                "[C] トレノ大会",
            ),
            theme.arrow_gold,
        ),
        ButtonSpec::new(
            pick4(
                locale,
                "[B] 百卡收藏册",
                "[B] 百卡收藏冊",
                "[B] Binder",
                "[B] 図鑑",
            ),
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
        &footer_specs,
        0,
        false,
        ButtonOrientation::Horizontal,
        1,
        theme,
        glyphs,
    );

    WorldTourRenderOut {
        map_pins,
        map_labels,
        region_rects,
        subloc_tabs,
        npc_rects,
        footer_buttons,
    }
}

pub struct DeckSelectRenderOut {
    pub list_rects: Vec<(usize, HitRect)>,
    pub selected_slots: [HitRect; HAND_SIZE],
    pub footer_buttons: Vec<HitRect>,
}

/// Format an inline compact 8-way arrow string (e.g. `↖↑·←→··↘`).
pub fn format_arrows_inline(arrows: Arrows) -> String {
    const DIRS: [(tmt_core::Direction, char); 8] = [
        (tmt_core::Direction::NW, '↖'),
        (tmt_core::Direction::N, '↑'),
        (tmt_core::Direction::NE, '↗'),
        (tmt_core::Direction::W, '←'),
        (tmt_core::Direction::E, '→'),
        (tmt_core::Direction::SW, '↙'),
        (tmt_core::Direction::S, '↓'),
        (tmt_core::Direction::SE, '↘'),
    ];
    DIRS.iter()
        .map(|&(d, ch)| if arrows.contains(d) { ch } else { '·' })
        .collect()
}

/// QBT-Grade 3-Column Career Deck Select (0% dead whitespace!):
/// - Top 3-row royal overview header (NPC, AI stars, Ace card, X/5, sort & type filter)
/// - Left ~34%: 2-row compact inventory table with PTDM + inline arrows + owned copies
/// - Center ~32%: Upper clickable 5-card battle slots + Lower 8-way Arrow Tactical Radar & P/M/X/A balance
/// - Right ~34%: Permanent `32×40` HD showcase + rarity stars + P/M/X/A combat explanation
/// - Bottom 3-row clickable `ButtonBar`
#[allow(clippy::too_many_arguments)]
pub fn render_deck_select(
    frame: &mut Frame,
    area: Rect,
    deck: &DeckSelectUi,
    career: &CareerProfile,
    data: &Data,
    sprites: &Sprites,
    locale: Locale,
    theme: &ThemePalette,
    glyphs: &PromptGlyphs,
    graphics_mode: GraphicsMode,
) -> DeckSelectRenderOut {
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

    let left_w = (body.width * 34 / 100).max(26).min(body.width);
    let mid_w = (body.width * 32 / 100)
        .max(24)
        .min(body.width.saturating_sub(left_w));
    let right_w = body.width.saturating_sub(left_w + mid_w);
    let left_rect = Rect::new(body.x, body.y, left_w, body.height);
    let mid_rect = Rect::new(body.x + left_w, body.y, mid_w, body.height);
    let right_rect = Rect::new(body.x + left_w + mid_w, body.y, right_w, body.height);

    let npc = data.world.npc(&deck.npc_id);
    let ai_lvl = npc.map_or(1, |n| n.ai_level);
    let ace_id = npc
        .and_then(|n| n.card_pool.iter().copied().max())
        .unwrap_or(0);
    let ace_name = data.card_name(locale, ace_id);

    let sorted = deck.sorted_inventory_indices(career, data);
    let clamped_cursor = deck.cursor.min(sorted.len().saturating_sub(1));
    let mut list_rects = Vec::new();
    let mut selected_slots = [Rect::default(); HAND_SIZE];

    {
        let buf = frame.buffer_mut();

        // 1. Top 3-row Royal Overview Bar
        let hi = render_royal_panel(
            buf,
            header,
            Some(pick4(
                locale,
                "出战卡组构筑 · 三栏战术视图",
                "出戰卡組構築 · 三欄戰術視圖",
                "Deck Builder · 3-Column Tactical View",
                "出撃デッキ編成 · 3カラム戦術ビュー",
            )),
            theme.panel_bg,
            theme.border_focus,
            theme,
        );
        let head_line = format!(
            " vs {}  {}  │  {}: {}  │  {}: {}/{}  │  [O] {}  │  [F] {}",
            deck.npc_name,
            ai_stars(ai_lvl),
            pick4(locale, "招牌卡", "招牌卡", "Ace", "切札"),
            ace_name,
            pick4(locale, "已选", "已選", "Picked", "選択"),
            deck.selected_indices.len(),
            HAND_SIZE,
            deck.sort.label(locale),
            deck.type_filter.label(locale),
        );
        draw_text_clipped(
            buf,
            hi,
            hi.x,
            hi.y,
            &head_line,
            Style::default()
                .fg(theme.arrow_gold)
                .bg(theme.panel_bg)
                .add_modifier(Modifier::BOLD),
        );

        // 2. Left Column (~34%): High-density 2-row Inventory Table
        let l_title = format!(
            "{} ({}/{})",
            pick4(locale, "卡牌库存", "卡牌庫存", "Inventory", "所持カード"),
            sorted.len(),
            career.inventory.cards().len()
        );
        let li = render_ff9_panel(buf, left_rect, Some(&l_title), true, theme);
        let row_h: u16 = if li.height >= 12 { 2 } else { 1 };
        let vis = (li.height / row_h).max(1) as usize;
        let scroll = clamped_cursor
            .saturating_sub(vis / 2)
            .min(sorted.len().saturating_sub(vis));

        if sorted.is_empty() {
            draw_text_clipped(
                buf,
                li,
                li.x + 1,
                li.y + 1,
                pick4(
                    locale,
                    "当前类型筛选下无卡牌，按 [F] 切换筛选",
                    "目前類型篩選下無卡牌，按 [F] 切換篩選",
                    "No cards match filter — press [F] to cycle.",
                    "該当カードなし（[F]でフィルタ切替）",
                ),
                Style::default().fg(theme.text_dim).bg(theme.panel_bg),
            );
        } else {
            for row in 0..vis {
                let pos = scroll + row;
                if pos >= sorted.len() {
                    break;
                }
                let inv_idx = sorted[pos];
                let card = career.inventory.cards()[inv_idx];
                let y = li.y + (row as u16) * row_h;
                let r = Rect::new(li.x, y, li.width, row_h);
                list_rects.push((pos, r));

                let is_cur = pos == clamped_cursor;
                let pick_slot = deck
                    .selected_indices
                    .iter()
                    .position(|&i| i == inv_idx)
                    .map(|s| s + 1);
                let bg = if is_cur {
                    theme.select_bg
                } else if pick_slot.is_some() {
                    theme.blue_dark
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
                let badge = match pick_slot {
                    Some(n) => format!("[{n}]"),
                    None => " · ".to_string(),
                };
                let name = data.card_name(locale, card.species_id);
                let code = card.display_code();
                let st = Style::default()
                    .fg(if is_cur { theme.select_fg } else { theme.text })
                    .bg(bg)
                    .add_modifier(if is_cur || pick_slot.is_some() {
                        Modifier::BOLD
                    } else {
                        Modifier::empty()
                    });
                draw_row_with_right_badge(
                    buf,
                    Rect::new(r.x, y, r.width, 1),
                    r.x + 1,
                    &format!("{ptr}{badge} #{:03} {name}", card.species_id + 1),
                    st,
                    &code,
                    Style::default()
                        .fg(if is_cur {
                            theme.arrow_gold
                        } else {
                            theme.accent
                        })
                        .bg(bg)
                        .add_modifier(Modifier::BOLD),
                );
                if row_h >= 2 {
                    let inline_arrows = format_arrows_inline(card.arrows);
                    let copies = career.copies_of_species(card.species_id).len();
                    draw_row_with_right_badge(
                        buf,
                        Rect::new(r.x, y + 1, r.width, 1),
                        r.x + 3,
                        &format!("{inline_arrows}  ({}↗)", card.arrows.0.count_ones()),
                        Style::default().fg(theme.arrow_gold).bg(bg),
                        &format!("{} ×{copies}", card.card_type.as_char()),
                        Style::default().fg(theme.text_dim).bg(bg),
                    );
                }
            }
        }

        // 3. Center Column (~32%): Upper Selected 5-Card Slots + Lower 8-Way Tactical Radar
        if mid_rect.width >= 20 && mid_rect.height >= 12 {
            let slots_h = ((mid_rect.height * 54) / 100)
                .clamp(7, 18)
                .min(mid_rect.height.saturating_sub(6));
            let slots_rect = Rect::new(mid_rect.x, mid_rect.y, mid_rect.width, slots_h);
            let radar_rect = Rect::new(
                mid_rect.x,
                mid_rect.y + slots_h,
                mid_rect.width,
                mid_rect.height.saturating_sub(slots_h),
            );

            // 3A. Selected 5-Card Battle Roster (clickable to remove)
            let s_title = format!(
                "{} ({}/{})",
                pick4(
                    locale,
                    "已选出战 5 卡",
                    "已選出戰 5 卡",
                    "Selected 5-Card Hand",
                    "出撃 5 枚デッキ"
                ),
                deck.selected_indices.len(),
                HAND_SIZE
            );
            let si = render_ff9_panel(buf, slots_rect, Some(&s_title), false, theme);
            let slot_row_h: u16 = if si.height >= 15 {
                3
            } else if si.height >= 10 {
                2
            } else {
                1
            };
            for (s, slot_rect_out) in selected_slots.iter_mut().enumerate() {
                let sy = si.y + (s as u16) * slot_row_h;
                if sy >= si.y + si.height {
                    break;
                }
                let sh = slot_row_h.min((si.y + si.height).saturating_sub(sy));
                let sr = Rect::new(si.x, sy, si.width, sh);
                *slot_rect_out = sr;

                let has_card = deck.selected_indices.get(s).copied();
                let sbg = if has_card.is_some() {
                    if s % 2 == 0 {
                        theme.blue_dark
                    } else {
                        theme.panel_bg_alt
                    }
                } else {
                    theme.panel_bg
                };
                for ry in sr.y..(sr.y + sr.height) {
                    for rx in sr.x..(sr.x + sr.width) {
                        buf[(rx, ry)]
                            .set_symbol(" ")
                            .set_style(Style::default().bg(sbg));
                    }
                }

                if let Some(inv_idx) = has_card
                    && let Some(card) = career.inventory.cards().get(inv_idx)
                {
                    let name = data.card_name(locale, card.species_id);
                    let code = card.display_code();
                    let compass = format_arrow_compass(card.arrows);
                    if sh >= 3 {
                        buf.set_string(
                            sr.x + 1,
                            sy,
                            &compass[0],
                            Style::default()
                                .fg(theme.arrow_gold)
                                .bg(sbg)
                                .add_modifier(Modifier::BOLD),
                        );
                        draw_row_with_right_badge(
                            buf,
                            Rect::new(sr.x, sy, sr.width, 1),
                            sr.x + 5,
                            &format!("[{}] {}", s + 1, name),
                            Style::default()
                                .fg(theme.select_fg)
                                .bg(sbg)
                                .add_modifier(Modifier::BOLD),
                            &code,
                            Style::default()
                                .fg(theme.ok)
                                .bg(sbg)
                                .add_modifier(Modifier::BOLD),
                        );
                        buf.set_string(
                            sr.x + 1,
                            sy + 1,
                            &compass[1],
                            Style::default().fg(theme.arrow_gold).bg(sbg),
                        );
                        draw_text_clipped(
                            buf,
                            sr,
                            sr.x + 5,
                            sy + 1,
                            &format!(
                                "#{:03} · {} · {}↗",
                                card.species_id + 1,
                                card.card_type.as_char(),
                                card.arrows.0.count_ones()
                            ),
                            Style::default().fg(theme.text_dim).bg(sbg),
                        );
                        buf.set_string(
                            sr.x + 1,
                            sy + 2,
                            &compass[2],
                            Style::default().fg(theme.arrow_gold).bg(sbg),
                        );
                    } else {
                        draw_row_with_right_badge(
                            buf,
                            Rect::new(sr.x, sy, sr.width, 1),
                            sr.x + 1,
                            &format!("[{}] {name}", s + 1),
                            Style::default()
                                .fg(theme.ok)
                                .bg(sbg)
                                .add_modifier(Modifier::BOLD),
                            &code,
                            Style::default().fg(theme.arrow_gold).bg(sbg),
                        );
                        if sh >= 2 {
                            draw_text_clipped(
                                buf,
                                sr,
                                sr.x + 2,
                                sy + 1,
                                &format!(
                                    "{} · {}",
                                    format_arrows_inline(card.arrows),
                                    card.card_type.as_char()
                                ),
                                Style::default().fg(theme.text_dim).bg(sbg),
                            );
                        }
                    }
                } else {
                    draw_text_clipped(
                        buf,
                        sr,
                        sr.x + 1,
                        sy,
                        &format!(
                            "[{}] {}",
                            s + 1,
                            pick4(
                                locale,
                                "空槽位 — 左侧点选",
                                "空槽位 — 左側點選",
                                "Empty slot",
                                "空きスロット"
                            )
                        ),
                        Style::default().fg(theme.text_dim).bg(sbg),
                    );
                }
            }

            // 3B. Lower Center: Tetra Master 8-Way Tactical Radar + Type & Stat Balance
            if radar_rect.height >= 6 {
                let r_title = pick4(
                    locale,
                    "战术雷达 · 8向箭头与均衡",
                    "戰術雷達 · 8向箭頭與均衡",
                    "Tactical Radar · Arrows & Balance",
                    "戦術レーダー · 矢印＆攻防",
                );
                let ri = render_ff9_panel(buf, radar_rect, Some(r_title), false, theme);
                let radar = deck.tactical_radar(career);

                // 3×3 8-Way Coverage Compass (Left side of radar)
                let cell_st = |cnt: u8| {
                    if cnt == 0 {
                        Style::default()
                            .fg(theme.danger)
                            .bg(theme.panel_bg)
                            .add_modifier(Modifier::BOLD)
                    } else if cnt >= 3 {
                        Style::default()
                            .fg(theme.ok)
                            .bg(theme.panel_bg)
                            .add_modifier(Modifier::BOLD)
                    } else {
                        Style::default()
                            .fg(theme.arrow_gold)
                            .bg(theme.panel_bg)
                            .add_modifier(Modifier::BOLD)
                    }
                };
                if ri.height >= 4 {
                    let c = radar.arrow_counts;
                    let compass_rows: [(&str, u8, &str, u8, &str, u8); 3] = [
                        ("↖", c[0], "↑", c[1], "↗", c[2]),
                        ("←", c[3], "·", 99, "→", c[4]),
                        ("↙", c[5], "↓", c[6], "↘", c[7]),
                    ];
                    for (idx, (g0, v0, g1, v1, g2, v2)) in compass_rows.iter().enumerate() {
                        let ry = ri.y + idx as u16;
                        if ry >= ri.y + ri.height {
                            break;
                        }
                        let rx = ri.x + 1;
                        buf.set_string(rx, ry, format!("{g0}{v0}"), cell_st(*v0));
                        if *v1 == 99 {
                            buf.set_string(
                                rx + 3,
                                ry,
                                " ·",
                                Style::default().fg(theme.border_focus).bg(theme.panel_bg),
                            );
                        } else {
                            buf.set_string(rx + 3, ry, format!("{g1}{v1}"), cell_st(*v1));
                        }
                        buf.set_string(rx + 6, ry, format!("{g2}{v2}"), cell_st(*v2));
                    }

                    // Right of compass: P/M/X/A distribution + coverage warning
                    let info_x = ri.x + 11;
                    if info_x + 8 < ri.x + ri.width {
                        let [cp, cm, cx, ca] = radar.type_counts;
                        draw_text_clipped(
                            buf,
                            ri,
                            info_x,
                            ri.y,
                            &format!("P:{cp} M:{cm} X:{cx} A:{ca}"),
                            Style::default()
                                .fg(theme.accent)
                                .bg(theme.panel_bg)
                                .add_modifier(Modifier::BOLD),
                        );
                        let cov_msg = if radar.uncovered_dirs == 0 {
                            pick4(
                                locale,
                                "★ 全8向覆盖！",
                                "★ 全8向覆蓋！",
                                "★ All 8 dirs!",
                                "★ 全8方向網羅！",
                            )
                            .to_string()
                        } else {
                            format!(
                                "! {} {}",
                                radar.uncovered_dirs,
                                pick4(
                                    locale,
                                    "个方向无覆盖",
                                    "個方向無覆蓋",
                                    "uncovered",
                                    "方向未カバー"
                                )
                            )
                        };
                        draw_text_clipped(
                            buf,
                            ri,
                            info_x,
                            ri.y + 1,
                            &cov_msg,
                            Style::default()
                                .fg(if radar.uncovered_dirs == 0 {
                                    theme.ok
                                } else {
                                    theme.warn
                                })
                                .bg(theme.panel_bg),
                        );
                        let tip = if ai_lvl >= 3 {
                            pick4(
                                locale,
                                "高阶强敌：优先X/A防反杀",
                                "高階強敵：優先X/A防反殺",
                                "Boss AI: favor X/A",
                                "強敵：X/A型推奨",
                            )
                        } else {
                            pick4(
                                locale,
                                "平衡8向箭头防连锁",
                                "平衡8向箭頭防連鎖",
                                "Balance arrows",
                                "矢印バランス重視",
                            )
                        };
                        draw_text_clipped(
                            buf,
                            ri,
                            info_x,
                            ri.y + 2,
                            tip,
                            Style::default().fg(theme.text_dim).bg(theme.panel_bg),
                        );
                    }
                }

                // Avg ATK / PDEF / MDEF bars below compass
                let bar_w = ri.width.saturating_sub(14).clamp(4, 12) as usize;
                let stats = [
                    ("ATK ", radar.avg_atk, theme.red_accent),
                    ("PDEF", radar.avg_pdef, theme.blue_accent),
                    ("MDEF", radar.avg_mdef, theme.accent),
                ];
                for (i, (lbl, val, col)) in stats.iter().enumerate() {
                    let sy = ri.y + 4 + i as u16;
                    if sy >= ri.y + ri.height {
                        break;
                    }
                    let hex_n = (*val >> 4) as usize;
                    let line = format!(
                        " {lbl} {:X} {}",
                        hex_n,
                        format_progress_bar(hex_n, 15, bar_w)
                    );
                    draw_text_clipped(
                        buf,
                        ri,
                        ri.x,
                        sy,
                        &line,
                        Style::default().fg(*col).bg(theme.panel_bg),
                    );
                }
            }
        }

        // 4. Right Column (~34%): Permanent `32×40` HD Card Showcase & Species Dossier
        if right_rect.width >= 20 && right_rect.height >= 12 {
            let ri = render_ff9_panel(
                buf,
                right_rect,
                Some(pick4(
                    locale,
                    "高清卡面展柜与详情",
                    "高清卡面展櫃與詳情",
                    "HD Card Showcase & Specs",
                    "HDカード詳細",
                )),
                false,
                theme,
            );
            if let Some(&inv_idx) = sorted.get(clamped_cursor) {
                let card = career.inventory.cards()[inv_idx];
                let code = card.display_code();
                let art_h = ri.height.saturating_sub(9).clamp(8, 20);
                let art_w = (art_h * 8 / 5).min(ri.width.saturating_sub(2)).max(12);
                let cx = ri.x + ri.width.saturating_sub(art_w) / 2;
                render_showcase_card(
                    buf,
                    Rect::new(cx, ri.y, art_w, art_h),
                    card.species_id,
                    card.arrows,
                    &code,
                    CardBackdrop::Blue,
                    Some(Owner::Player),
                    data,
                    sprites,
                    locale,
                    theme,
                    graphics_mode,
                );

                let sy0 = ri.y + art_h + 1;
                let name = data.card_name(locale, card.species_id);
                let rarity = data
                    .cards
                    .get(card.species_id)
                    .map_or(1, |s| (s.rarity / 2).clamp(1, 5));
                let copies = career.copies_of_species(card.species_id).len();
                let type_rule = match card.card_type {
                    tmt_core::CardType::P => pick4(
                        locale,
                        "P 物理：攻方 ATK 对抗守方 PDEF",
                        "P 物理：攻方 ATK 對抗守方 PDEF",
                        "P Physical: ATK vs defender PDEF",
                        "P 物理：攻撃力 vs 相手の物理防御",
                    ),
                    tmt_core::CardType::M => pick4(
                        locale,
                        "M 魔法：攻方 ATK 对抗守方 MDEF",
                        "M 魔法：攻方 ATK 對抗守方 MDEF",
                        "M Magical: ATK vs defender MDEF",
                        "M 魔法：攻撃力 vs 相手の魔法防御",
                    ),
                    tmt_core::CardType::X => pick4(
                        locale,
                        "X 灵活：ATK 对抗守方 PDEF/MDEF 较低值",
                        "X 靈活：ATK 對抗守方 PDEF/MDEF 較低值",
                        "X Flexible: ATK vs min(PDEF, MDEF)",
                        "X 柔軟：攻撃力 vs 相手の低い方の防御",
                    ),
                    tmt_core::CardType::A => pick4(
                        locale,
                        "A 袭杀：己方最高值对抗守方最低值",
                        "A 襲殺：己方最高值對抗守方最低值",
                        "A Assault: max(own) vs min(defender)",
                        "A 強襲：自分の最大値 vs 相手の最小値",
                    ),
                };
                let details = [
                    (
                        format!(
                            "#{:03} {name}  {}",
                            card.species_id + 1,
                            "★".repeat(usize::from(rarity))
                        ),
                        theme.select_fg,
                        true,
                    ),
                    (
                        format!(
                            "PTDM: {code}  │  {}: {copies}",
                            pick4(locale, "持有副本", "持有副本", "Owned", "所持枚数")
                        ),
                        theme.arrow_gold,
                        true,
                    ),
                    (
                        format!(
                            "ATK {:03}  PDEF {:03}  MDEF {:03}",
                            card.atk, card.pdef, card.mdef
                        ),
                        theme.accent,
                        false,
                    ),
                    (type_rule.to_string(), theme.text, false),
                    (
                        format!(
                            "{}: {} ({}↗)",
                            pick4(locale, "箭头", "箭頭", "Arrows", "矢印"),
                            format_arrows_inline(card.arrows),
                            card.arrows.0.count_ones()
                        ),
                        theme.text_dim,
                        false,
                    ),
                ];
                for (i, (txt, col, bold)) in details.iter().enumerate() {
                    let dy = sy0 + i as u16;
                    if dy >= ri.y + ri.height {
                        break;
                    }
                    let mut st = Style::default().fg(*col).bg(theme.panel_bg);
                    if *bold {
                        st = st.add_modifier(Modifier::BOLD);
                    }
                    draw_text_clipped(buf, ri, ri.x + 1, dy, txt, st);
                }
            }
        }
    }

    // 5. Bottom 3-row Clickable ButtonBar
    let ready = deck.ready_hand().is_some();
    let specs = [
        ButtonSpec::new(
            pick4(
                locale,
                "[Enter] 选/移出",
                "[Enter] 選/移出",
                "[Enter] Toggle",
                "[Enter] 選択/解除",
            ),
            theme.accent,
        ),
        ButtonSpec::new(
            pick4(
                locale,
                "[A] 自动最强5卡",
                "[A] 自動最強5卡",
                "[A] Auto Top 5",
                "[A] 最強5枚",
            ),
            theme.blue_accent,
        ),
        ButtonSpec::new(
            pick4(locale, "[O] 排序", "[O] 排序", "[O] Sort", "[O] 並替"),
            theme.border_focus,
        ),
        ButtonSpec::new(
            pick4(
                locale,
                "[F] 类型筛选",
                "[F] 類型篩選",
                "[F] Filter Type",
                "[F] 型絞込",
            ),
            theme.arrow_gold,
        ),
        ButtonSpec::new(
            pick4(
                locale,
                "[F5] ★ 开战",
                "[F5] ★ 開戰",
                "[F5] ★ Start Duel",
                "[F5] ★ 対戦開始",
            ),
            theme.ok,
        )
        .enabled(ready),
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
        if ready { 4 } else { 0 },
        ready,
        ButtonOrientation::Horizontal,
        1,
        theme,
        glyphs,
    );

    DeckSelectRenderOut {
        list_rects,
        selected_slots,
        footer_buttons,
    }
}

pub struct TrenoRenderOut {
    pub footer_buttons: Vec<HitRect>,
}

/// Render the dedicated Treno 3-Round Card Tournament panel with `ui/treno_trophy.px` (zero emoji!).
#[allow(clippy::too_many_arguments)]
pub fn render_treno_tournament(
    frame: &mut Frame,
    area: Rect,
    career: &CareerProfile,
    data: &Data,
    sprites: &Sprites,
    locale: Locale,
    theme: &ThemePalette,
    glyphs: &PromptGlyphs,
    graphics_mode: GraphicsMode,
) -> TrenoRenderOut {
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

    let left_w = (body.width * 56 / 100).clamp(38, 70).min(body.width);
    let left_rect = Rect::new(body.x, body.y, left_w, body.height);
    let right_rect = Rect::new(
        body.x + left_w,
        body.y,
        body.width.saturating_sub(left_w),
        body.height,
    );

    let unlocked = career.is_tournament_unlocked(data);
    let cur_round = career.current_tournament_round(data);

    {
        let buf = frame.buffer_mut();
        let title = pick4(
            locale,
            "特雷诺卡牌斗技场 · 三轮锦标赛",
            "特雷諾卡牌鬥技場 · 三輪錦標賽",
            "Treno Card Stadium — 3-Round Tournament",
            "トレノ・カードスタジアム三回戦",
        );
        let li = render_ff9_panel(buf, left_rect, Some(title), true, theme);

        let status_line = if unlocked {
            format!(
                "★ {} — {} {}/3",
                pick4(
                    locale,
                    "锦标赛已开放",
                    "錦標賽已開放",
                    "Tournament Open",
                    "大会開催中"
                ),
                pick4(locale, "当前轮次", "目前輪次", "Active Round", "現在の回戦"),
                cur_round,
            )
        } else {
            pick4(
                locale,
                "× 尚未解锁（推进盖亚生涯至 Disc 3 或按 [F5] 领取斗技场邀请函）",
                "× 尚未解鎖（推進蓋亞生涯至 Disc 3 或按 [F5] 領取鬥技場邀請函）",
                "× Locked — reach Disc 3 in Career or press [F5] to claim Stadium Pass!",
                "× 未解放 — Disc 3 到達または [F5] で招待券を解放可能！",
            )
            .to_string()
        };
        draw_text_clipped(
            buf,
            li,
            li.x + 1,
            li.y,
            &status_line,
            Style::default()
                .fg(if unlocked { theme.ok } else { theme.warn })
                .bg(theme.panel_bg)
                .add_modifier(Modifier::BOLD),
        );

        for (i, round) in data.world.tournament.rounds.iter().enumerate() {
            let y = li.y + 3 + (i as u16) * 5;
            if y + 3 >= li.y + li.height {
                break;
            }
            let cleared = career.progress_flags.contains(&round.completion);
            let is_cur = unlocked && round.round == cur_round;
            let rbox = Rect::new(li.x + 1, y, li.width.saturating_sub(2), 4);
            let r_title = format!(
                "Round {} {}",
                round.round,
                if cleared {
                    "★ CLEARED"
                } else if is_cur {
                    "☞ ACTIVE"
                } else {
                    ""
                }
            );
            let ri = render_ff9_panel(buf, rbox, Some(&r_title), is_cur, theme);

            let opp_name = career
                .tournament_round_npc(data, round.round)
                .map(|n| data.text(locale, &n.name_key))
                .unwrap_or("???");
            let rule_str = match round.advance_on {
                TournamentAdvance::Win => pick4(
                    locale,
                    "晋级条件：必须获胜（战败重置本轮）",
                    "晉級條件：必須獲勝（戰敗重設本輪）",
                    "Advance: Win required (Loss resets run)",
                    "進出条件：勝利必須（敗北でリセット）",
                ),
                TournamentAdvance::DecisiveResult => pick4(
                    locale,
                    "决赛规则：分出胜负即完赛（获胜夺冠！）",
                    "決賽規則：分出勝負即完賽（獲勝奪冠！）",
                    "Final: Decisive result completes cup (Win = Champion!)",
                    "決勝：勝敗決定で終了（勝利で優勝！）",
                ),
            };
            let branch_hint = if round.opponent_ids.len() > 1 {
                pick4(
                    locale,
                    "  [←/→ 切换分支对手]",
                    "  [←/→ 切換分支對手]",
                    "  [←/→ Switch R2 Branch]",
                    "  [←/→ 2回戦分岐切替]",
                )
            } else {
                ""
            };
            draw_text_clipped(
                buf,
                ri,
                ri.x + 1,
                ri.y,
                &format!("⚔ {opp_name}{branch_hint}"),
                Style::default()
                    .fg(if is_cur { theme.select_fg } else { theme.text })
                    .bg(theme.panel_bg)
                    .add_modifier(Modifier::BOLD),
            );
            draw_text_clipped(
                buf,
                ri,
                ri.x + 1,
                ri.y + 1,
                rule_str,
                Style::default().fg(theme.text_dim).bg(theme.panel_bg),
            );
        }

        if right_rect.width >= 22 && right_rect.height >= 12 {
            let ri = render_ff9_panel(
                buf,
                right_rect,
                Some(pick4(
                    locale,
                    "特雷诺冠军奖杯",
                    "特雷諾冠軍獎盃",
                    "Treno Champion Trophy",
                    "トレノ優勝トロフィー",
                )),
                false,
                theme,
            );
            let art_h = ri.height.saturating_sub(5).clamp(8, 20);
            let art_w = (art_h * 8 / 5).min(ri.width.saturating_sub(2)).max(12);
            let cx = ri.x + ri.width.saturating_sub(art_w) / 2;
            if graphics_mode == GraphicsMode::Halfblock
                && let Some(trophy) = sprites.get("ui/treno_trophy.px")
            {
                render_sprite_halfblock(
                    buf,
                    Rect::new(cx, ri.y, art_w, art_h),
                    trophy,
                    CardBackdrop::NeutralMat,
                    theme,
                );
            }
            let ty = ri.y + art_h + 1;
            draw_centered_text(
                buf,
                ri,
                ty,
                &format!(
                    "★ {}: {}",
                    pick4(
                        locale,
                        "夺冠次数",
                        "奪冠次數",
                        "Championship Titles",
                        "優勝回数"
                    ),
                    career.tournament_titles
                ),
                Style::default()
                    .fg(theme.arrow_gold)
                    .bg(theme.panel_bg)
                    .add_modifier(Modifier::BOLD),
            );
            draw_centered_text(
                buf,
                ri,
                ty + 1,
                &format!(
                    "{}: {}/3",
                    pick4(locale, "当前连胜", "目前連勝", "Active Streak", "現在連勝"),
                    career.tournament_round_wins
                ),
                Style::default().fg(theme.text).bg(theme.panel_bg),
            );
        }
    }

    let specs = [
        ButtonSpec::new(
            if unlocked {
                pick4(
                    locale,
                    "[Enter] ★ 挑战当前轮次",
                    "[Enter] ★ 挑戰目前輪次",
                    "[Enter] ★ Challenge Round",
                    "[Enter] ★ 現回戦に挑戦",
                )
            } else {
                pick4(
                    locale,
                    "[F5] 领取斗技场邀请函",
                    "[F5] 領取鬥技場邀請函",
                    "[F5] Unlock Stadium Pass",
                    "[F5] 大会招待券を解放",
                )
            },
            theme.ok,
        ),
        ButtonSpec::new(
            pick4(
                locale,
                "[←/→] 切换第2轮分支",
                "[←/→] 切換第2輪分支",
                "[←/→] R2 Branch",
                "[←/→] 2回戦分岐",
            ),
            theme.accent,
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

    TrenoRenderOut { footer_buttons }
}

pub struct DiscardRenderOut {
    pub list_rects: Vec<(usize, HitRect)>,
    pub footer_buttons: Vec<HitRect>,
}

/// Dual-Column 100-Card Overflow Discard modal/screen.
#[allow(clippy::too_many_arguments)]
pub fn render_discard_overflow(
    frame: &mut Frame,
    area: Rect,
    pending: &PendingDiscard,
    data: &Data,
    sprites: &Sprites,
    locale: Locale,
    theme: &ThemePalette,
    glyphs: &PromptGlyphs,
    graphics_mode: GraphicsMode,
) -> DiscardRenderOut {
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

    let left_w = (body.width * 56 / 100).clamp(40, 72).min(body.width);
    let left_rect = Rect::new(body.x, body.y, left_w, body.height);
    let right_rect = Rect::new(
        body.x + left_w,
        body.y,
        body.width.saturating_sub(left_w),
        body.height,
    );

    let mut list_rects = Vec::new();
    let clamped = pending
        .cursor
        .min(pending.candidates.len().saturating_sub(1));

    {
        let buf = frame.buffer_mut();
        let l_title = format!(
            "⚠ {} ({}/{} {} · {} {}/{})",
            pick4(
                locale,
                "库存超过 100 张！请选择弃卡",
                "庫存超過 100 張！請選擇棄卡",
                "Inventory > 100! Select Cards to Discard",
                "所持上限100枚超過！破棄カードを選択",
            ),
            pending.candidates.len(),
            INVENTORY_CAP,
            pick4(locale, "张", "張", "cards", "枚"),
            pick4(locale, "已选", "已選", "Marked", "選択"),
            pending.selected.len(),
            pending.required_discards,
        );
        let li = render_ff9_panel(buf, left_rect, Some(&l_title), true, theme);
        let row_h: u16 = if li.height >= 15 { 3 } else { 1 };
        let vis = (li.height / row_h).max(1) as usize;
        let scroll = clamped
            .saturating_sub(vis / 2)
            .min(pending.candidates.len().saturating_sub(vis));

        for row in 0..vis {
            let idx = scroll + row;
            if idx >= pending.candidates.len() {
                break;
            }
            let card = pending.candidates[idx];
            let y = li.y + (row as u16) * row_h;
            let r = Rect::new(li.x, y, li.width, row_h);
            list_rects.push((idx, r));

            let is_cur = idx == clamped;
            let marked = pending.selected.contains(&idx);
            let (uniq_sp, uniq_arr) = pending.collector_impact(idx);
            let bg = if is_cur {
                theme.select_bg
            } else if marked {
                theme.red_dark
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
            let mark = if marked { "[×]" } else { "[ ]" };
            let name = data.card_name(locale, card.species_id);
            let code = card.display_code();
            let compass = format_arrow_compass(card.arrows);
            let warn = match (uniq_sp, uniq_arr) {
                (true, true) => pick4(
                    locale,
                    "⚠唯一物种+箭头",
                    "⚠唯一物種+箭頭",
                    "⚠Unique Sp+Arr",
                    "⚠唯一種+矢印",
                ),
                (true, false) => pick4(
                    locale,
                    "⚠唯一物种(-10)",
                    "⚠唯一物種(-10)",
                    "⚠Unique Sp(-10)",
                    "⚠唯一種(-10)",
                ),
                (false, true) => pick4(
                    locale,
                    "⚠唯一箭头(-5)",
                    "⚠唯一箭頭(-5)",
                    "⚠Unique Arr(-5)",
                    "⚠唯一矢印(-5)",
                ),
                (false, false) => "",
            };
            let st = Style::default()
                .fg(if is_cur { theme.select_fg } else { theme.text })
                .bg(bg)
                .add_modifier(if is_cur {
                    Modifier::BOLD
                } else {
                    Modifier::empty()
                });

            if row_h >= 3 {
                buf.set_string(r.x + 1, y, ptr, st);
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
                    &format!("{mark} #{:03} {name} [{code}]", card.species_id + 1),
                    st,
                );
                buf.set_string(
                    r.x + 3,
                    y + 1,
                    &compass[1],
                    Style::default().fg(theme.arrow_gold).bg(bg),
                );
                if !warn.is_empty() {
                    draw_text_clipped(
                        buf,
                        r,
                        r.x + 7,
                        y + 1,
                        warn,
                        Style::default()
                            .fg(theme.warn)
                            .bg(bg)
                            .add_modifier(Modifier::BOLD),
                    );
                }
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
                    &format!(
                        "{ptr} {mark} #{:03} {name} [{code}] {warn}",
                        card.species_id + 1
                    ),
                    st,
                );
            }
        }

        if right_rect.width >= 22
            && right_rect.height >= 10
            && let Some(&card) = pending.candidates.get(clamped)
        {
            let ri = render_ff9_panel(
                buf,
                right_rect,
                Some(pick4(
                    locale,
                    "弃卡预览",
                    "棄卡預覽",
                    "Discard Preview",
                    "破棄プレビュー",
                )),
                false,
                theme,
            );
            let code = card.display_code();
            let art_h = ri.height.saturating_sub(4).clamp(8, 18);
            let art_w = (art_h * 8 / 5).min(ri.width.saturating_sub(2)).max(12);
            let cx = ri.x + ri.width.saturating_sub(art_w) / 2;
            render_showcase_card(
                buf,
                Rect::new(cx, ri.y, art_w, art_h),
                card.species_id,
                card.arrows,
                &code,
                CardBackdrop::Blue,
                Some(Owner::Player),
                data,
                sprites,
                locale,
                theme,
                graphics_mode,
            );
            let (uniq_sp, uniq_arr) = pending.collector_impact(clamped);
            let impact = if uniq_sp || uniq_arr {
                pick4(
                    locale,
                    "⚠ 注意：丢弃此卡将降低收藏家积分！",
                    "⚠ 注意：丟棄此卡將降低收藏家積分！",
                    "⚠ Warning: Discarding lowers Collector Points!",
                    "⚠ 注意：破棄するとコレクター点が減少します！",
                )
            } else {
                pick4(
                    locale,
                    "★ 安全可弃：不会影响收藏家积分",
                    "★ 安全可棄：不會影響收藏家積分",
                    "★ Safe to discard (no Collector score loss)",
                    "★ 安全に破棄可能（スコア減少なし）",
                )
            };
            draw_centered_text(
                buf,
                ri,
                ri.y + art_h + 1,
                &truncate_ellipsis(impact, ri.width as usize),
                Style::default()
                    .fg(if uniq_sp || uniq_arr {
                        theme.warn
                    } else {
                        theme.ok
                    })
                    .bg(theme.panel_bg),
            );
        }
    }

    let can_ok = pending.can_confirm();
    let specs = [
        ButtonSpec::new(
            pick4(
                locale,
                "[Enter] 标记/取消弃卡",
                "[Enter] 標記/取消棄卡",
                "[Enter] Toggle Mark",
                "[Enter] 破棄マーク",
            ),
            theme.accent,
        ),
        ButtonSpec::new(
            pick4(
                locale,
                "[F5] 确认弃卡并保存",
                "[F5] 確認棄卡並儲存",
                "[F5] Confirm Discard",
                "[F5] 破棄確定",
            ),
            theme.danger,
        )
        .enabled(can_ok),
    ];
    let footer_buttons = render_button_bar(
        frame,
        footer,
        &specs,
        usize::from(can_ok),
        can_ok,
        ButtonOrientation::Horizontal,
        2,
        theme,
        glyphs,
    );

    DiscardRenderOut {
        list_rects,
        footer_buttons,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_14_world_anchors_and_non_overlapping_labels_stay_in_bounds() {
        let data = Data::load(None).expect("data");
        assert_eq!(data.world.regions.len(), 14);
        for area in [
            Rect::new(2, 2, 58, 22),
            Rect::new(0, 0, 80, 26),
            Rect::new(4, 3, 28, 12),
        ] {
            let mut pins = [Rect::default(); 14];
            let mut widths = [0u16; 14];
            for (idx, region) in data.world.regions.iter().enumerate() {
                let anchor = region.map_anchor.expect("all 14 regions have anchors");
                let (cx, cy) = map_anchor_to_cell(anchor, area).expect("valid cell");
                assert!(cx >= area.x && cx < area.x + area.width);
                assert!(cy >= area.y && cy < area.y + area.height);
                pins[idx] = Rect::new(cx, cy, 1, 1);
                widths[idx] = 8;
            }
            let order: Vec<usize> = (0..14).collect();
            let labels = place_non_overlapping_labels(area, &pins, &widths, &order);
            for (i, lr) in labels.iter().enumerate() {
                if lr.width == 0 {
                    continue;
                }
                assert!(lr.x >= area.x && lr.right() <= area.right());
                assert!(lr.y >= area.y && lr.bottom() <= area.bottom());
                for (j, other) in labels.iter().enumerate() {
                    if i != j && other.width > 0 {
                        assert!(
                            !lr.intersects(*other),
                            "labels {i} and {j} must not overlap"
                        );
                    }
                }
            }
        }
    }
}
