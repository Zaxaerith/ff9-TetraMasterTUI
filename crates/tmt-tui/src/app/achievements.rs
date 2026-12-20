// SPDX-License-Identifier: GPL-3.0-only
//! 9-Achievement Trophy Wall (`app/achievements.rs`):
//! - Powered directly by `tmt_core::AchievementProgress` & `AchievementId::ALL`
//! - Uses all localized `achievement.*` titles and descriptions from `assets/i18n/i18n.v1.json`
//! - Displays live progress breakdown for Treno Cup, 5 Memoria Phantoms, 100-Card Collection,
//!   1700 Collector Points, Puzzles solved, and Daily wins

use crate::app::career::CareerProfile;
use crate::data::{Data, Locale, pick4};
use crate::input::PromptGlyphs;
use crate::storage::ProgressRecord;
use crate::theme::ThemePalette;
use crate::widgets::button_bar::{ButtonOrientation, ButtonSpec, HitRect, render_button_bar};
use crate::widgets::{
    draw_row_with_right_badge, draw_text_clipped, format_progress_bar, render_ff9_panel,
    render_royal_panel, wrap_text_width,
};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
};
use tmt_core::{ACHIEVEMENT_COUNT, AchievementId, CARD_COUNT, COLLECTOR_MAX};

#[derive(Debug, Clone, Default)]
pub struct AchievementsUi {
    pub cursor: usize,
}

pub struct AchievementsRenderOut {
    pub list_rects: Vec<(usize, HitRect)>,
    pub footer_buttons: Vec<HitRect>,
}

pub fn achievement_keys(id: AchievementId) -> (&'static str, &'static str) {
    match id {
        AchievementId::FirstWin => (
            "achievement.first_win.title",
            "achievement.first_win.description",
        ),
        AchievementId::FirstPerfect => (
            "achievement.first_perfect.title",
            "achievement.first_perfect.description",
        ),
        AchievementId::ComboFour => (
            "achievement.combo_four.title",
            "achievement.combo_four.description",
        ),
        AchievementId::FirstX => (
            "achievement.first_x.title",
            "achievement.first_x.description",
        ),
        AchievementId::FirstA => (
            "achievement.first_a.title",
            "achievement.first_a.description",
        ),
        AchievementId::TrenoChampion => (
            "achievement.treno_champion.title",
            "achievement.treno_champion.description",
        ),
        AchievementId::PhantomMasters => (
            "achievement.phantom_masters.title",
            "achievement.phantom_masters.description",
        ),
        AchievementId::FullCollection => (
            "achievement.full_collection.title",
            "achievement.full_collection.description",
        ),
        AchievementId::TheCollector => (
            "achievement.the_collector.title",
            "achievement.the_collector.description",
        ),
    }
}

fn progress_metric(
    id: AchievementId,
    progress: &ProgressRecord,
    career: &CareerProfile,
) -> (usize, usize, String) {
    let ach = &progress.achievements;
    let unlocked = ach.is_unlocked(id);
    match id {
        AchievementId::FirstWin => (
            usize::from(unlocked || career.wins > 0),
            1,
            format!("{}/1", usize::from(unlocked || career.wins > 0)),
        ),
        AchievementId::FirstPerfect
        | AchievementId::ComboFour
        | AchievementId::FirstX
        | AchievementId::FirstA => (
            usize::from(unlocked),
            1,
            if unlocked { "1/1".into() } else { "0/1".into() },
        ),
        AchievementId::TrenoChampion => {
            let v = if unlocked || career.tournament_titles > 0 {
                3
            } else {
                ach.tournament_rounds_won()
                    .max(usize::from(career.tournament_round_wins))
                    .min(3)
            };
            (v, 3, format!("{v}/3"))
        }
        AchievementId::PhantomMasters => {
            let v = ach.defeated_phantoms().len().min(5);
            (v, 5, format!("{v}/5"))
        }
        AchievementId::FullCollection => {
            let v = career.unique_species_count().min(CARD_COUNT);
            (v, CARD_COUNT, format!("{v}/{CARD_COUNT}"))
        }
        AchievementId::TheCollector => {
            let v = usize::from(career.collector_breakdown().level.points)
                .min(usize::from(COLLECTOR_MAX));
            (
                v,
                usize::from(COLLECTOR_MAX),
                format!("{v}/{COLLECTOR_MAX}"),
            )
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn render_achievements_wall(
    frame: &mut Frame,
    area: Rect,
    ui: &AchievementsUi,
    progress: &ProgressRecord,
    career: &CareerProfile,
    data: &Data,
    locale: Locale,
    theme: &ThemePalette,
    glyphs: &PromptGlyphs,
) -> AchievementsRenderOut {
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

    let unlocked_cnt = progress.achievements.unlocked().len();
    let cur = ui.cursor.min(ACHIEVEMENT_COUNT.saturating_sub(1));

    let left_w = (body.width * 54 / 100).clamp(36, 70).min(body.width);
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
            Some(&format!(
                "{} · {}",
                data.text(locale, "ui.achievements"),
                pick4(
                    locale,
                    "盖亚四方大师荣誉殿堂",
                    "蓋亞四方大師榮譽殿堂",
                    "Gaia Tetra Master Trophy Hall",
                    "ガイア栄誉トロフィー殿堂"
                )
            )),
            theme.panel_bg,
            theme.border_focus,
            theme,
        );
        let pct = unlocked_cnt * 100 / ACHIEVEMENT_COUNT;
        let bar = format_progress_bar(unlocked_cnt, ACHIEVEMENT_COUNT, 18);
        draw_text_clipped(
            buf,
            hi,
            hi.x,
            hi.y,
            &format!(
                " ★ {}: {unlocked_cnt}/{ACHIEVEMENT_COUNT} ({pct}%)  {bar}  │  {}: {}/16  │  {}: {}",
                data.text(locale, "achievement.progress"),
                data.text(locale, "ui.puzzles"),
                progress.solved_puzzles.len(),
                data.text(locale, "ui.daily"),
                progress.daily_records.values().filter(|e| e.won).count(),
            ),
            Style::default()
                .fg(theme.arrow_gold)
                .bg(theme.panel_bg)
                .add_modifier(Modifier::BOLD),
        );

        // 2. Left Column: 9 Medal Cards
        let li = render_ff9_panel(
            buf,
            left_rect,
            Some(data.text(locale, "ui.achievements")),
            true,
            theme,
        );
        let row_h: u16 = if li.height >= 27 {
            3
        } else if li.height >= 18 {
            2
        } else {
            1
        };
        for (idx, &ach_id) in AchievementId::ALL.iter().enumerate() {
            let y = li.y + (idx as u16) * row_h;
            if y >= li.y + li.height {
                break;
            }
            let h = row_h.min((li.y + li.height).saturating_sub(y));
            let r = Rect::new(li.x, y, li.width, h);
            list_rects.push((idx, r));

            let is_cur = idx == cur;
            let unlocked = progress.achievements.is_unlocked(ach_id);
            let bg = if is_cur {
                theme.select_bg
            } else if idx % 2 == 1 {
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

            let (title_key, desc_key) = achievement_keys(ach_id);
            let title = data.text(locale, title_key);
            let desc = data.text(locale, desc_key);
            let (_, _, metric_txt) = progress_metric(ach_id, progress, career);
            let ptr = if is_cur { "☞" } else { " " };
            let glyph = if unlocked { "★" } else { "·" };
            let badge = if unlocked {
                format!("★ {}", data.text(locale, "achievement.unlocked"))
            } else {
                format!("[{metric_txt}]")
            };
            let st = Style::default()
                .fg(if is_cur {
                    theme.select_fg
                } else if unlocked {
                    theme.arrow_gold
                } else {
                    theme.text
                })
                .bg(bg)
                .add_modifier(if is_cur || unlocked {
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
                &badge,
                Style::default()
                    .fg(if unlocked { theme.ok } else { theme.text_dim })
                    .bg(bg)
                    .add_modifier(Modifier::BOLD),
            );
            if h >= 2 {
                draw_text_clipped(
                    buf,
                    Rect::new(r.x, y + 1, r.width, 1),
                    r.x + 5,
                    y + 1,
                    desc,
                    Style::default().fg(theme.text_dim).bg(bg),
                );
            }
        }

        // 3. Right Column: Focused Medal Dossier & Overall Career Milestones
        if let Some(&ach_id) = AchievementId::ALL.get(cur)
            && right_rect.width >= 24
            && right_rect.height >= 10
        {
            let (title_key, desc_key) = achievement_keys(ach_id);
            let unlocked = progress.achievements.is_unlocked(ach_id);
            let (cur_v, max_v, metric_txt) = progress_metric(ach_id, progress, career);
            let ri = render_ff9_panel(
                buf,
                right_rect,
                Some(data.text(locale, title_key)),
                false,
                theme,
            );

            let status_txt = if unlocked {
                format!("★ {}", data.text(locale, "achievement.unlocked"))
            } else {
                format!("· {}", data.text(locale, "achievement.locked"))
            };
            draw_text_clipped(
                buf,
                ri,
                ri.x + 1,
                ri.y,
                &status_txt,
                Style::default()
                    .fg(if unlocked { theme.ok } else { theme.warn })
                    .bg(theme.panel_bg)
                    .add_modifier(Modifier::BOLD),
            );

            let wrapped = wrap_text_width(
                data.text(locale, desc_key),
                ri.width.saturating_sub(2) as usize,
                4,
            );
            let mut ry = ri.y + 2;
            for line in wrapped {
                if ry >= ri.y + ri.height {
                    break;
                }
                draw_text_clipped(
                    buf,
                    ri,
                    ri.x + 1,
                    ry,
                    &line,
                    Style::default().fg(theme.text).bg(theme.panel_bg),
                );
                ry += 1;
            }
            ry += 1;
            if ry < ri.y + ri.height {
                let bar = format_progress_bar(cur_v, max_v.max(1), 16);
                draw_text_clipped(
                    buf,
                    ri,
                    ri.x + 1,
                    ry,
                    &format!("▸ {metric_txt}  {bar}"),
                    Style::default()
                        .fg(theme.arrow_gold)
                        .bg(theme.panel_bg)
                        .add_modifier(Modifier::BOLD),
                );
                ry += 2;
            }

            // Overall lifetime snapshot across Career + R2B modes
            if ry + 5 < ri.y + ri.height {
                draw_text_clipped(
                    buf,
                    ri,
                    ri.x + 1,
                    ry,
                    pick4(
                        locale,
                        "── 全模式大师里程碑 ──",
                        "── 全模式大師里程碑 ──",
                        "── Lifetime Milestones ──",
                        "── 全モード戦績サマリー ──",
                    ),
                    Style::default()
                        .fg(theme.accent)
                        .bg(theme.panel_bg)
                        .add_modifier(Modifier::BOLD),
                );
                let cb = career.collector_breakdown();
                let summary_rows = [
                    format!(
                        "▸ {}: {}W / {}L / {}D",
                        pick4(locale, "生涯战绩", "生涯戰績", "Career W/L/D", "生涯戦績"),
                        career.wins,
                        career.losses,
                        career.draws
                    ),
                    format!(
                        "▸ {}: {} / 5",
                        pick4(
                            locale,
                            "记忆幻影大师",
                            "記憶幻影大師",
                            "Memoria Phantoms",
                            "幻影マスター"
                        ),
                        progress.achievements.defeated_phantoms().len()
                    ),
                    format!(
                        "▸ {}: {} ({} / 1700)",
                        data.text(locale, "ui.collector_level"),
                        cb.level.rank_number,
                        cb.level.points
                    ),
                    format!(
                        "▸ {}: {}/16  │  {}: {}/5",
                        data.text(locale, "ui.puzzles"),
                        progress.solved_puzzles.len(),
                        data.text(locale, "ui.tutorial"),
                        crate::app::tutorial::completed_lesson_count(progress),
                    ),
                ];
                for (i, line) in summary_rows.iter().enumerate() {
                    let y = ry + 1 + i as u16;
                    if y >= ri.y + ri.height {
                        break;
                    }
                    draw_text_clipped(
                        buf,
                        ri,
                        ri.x + 1,
                        y,
                        line,
                        Style::default().fg(theme.text).bg(theme.panel_bg),
                    );
                }
            }
        }
    }

    // 4. Bottom Clickable ButtonBar
    let specs = [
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
        1,
        false,
        ButtonOrientation::Horizontal,
        1,
        theme,
        glyphs,
    );

    AchievementsRenderOut {
        list_rects,
        footer_buttons,
    }
}
