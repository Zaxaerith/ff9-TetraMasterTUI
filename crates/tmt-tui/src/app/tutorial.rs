// SPDX-License-Identifier: GPL-3.0-only
//! 5-Lesson / 16-Exercise Interactive Tutorial Selector (`app/tutorial.rs`):
//! - Powered directly by `data.tutorials` (5 lessons, 16 exercises) & `tmt_core::TutorialSession`
//! - Uses all 84 localized `tutorial.*` entries from `assets/i18n/i18n.v1.json`
//! - Displays per-lesson completion status, exercise syllabus, and graduation badge -> Gaia Career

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
use tmt_core::{TUTORIAL_LESSON_COUNT, TutorialLesson};

#[derive(Debug, Clone, Default)]
pub struct TutorialMenuUi {
    pub cursor: usize,
}

pub struct TutorialMenuRenderOut {
    pub list_rects: Vec<(usize, HitRect)>,
    pub footer_buttons: Vec<HitRect>,
}

pub fn completed_lesson_count(progress: &ProgressRecord) -> usize {
    TutorialLesson::ALL
        .iter()
        .filter(|&&lesson| progress.tutorial_progress.is_complete(lesson))
        .count()
}

#[allow(clippy::too_many_arguments)]
pub fn render_tutorial_menu(
    frame: &mut Frame,
    area: Rect,
    ui: &TutorialMenuUi,
    progress: &ProgressRecord,
    data: &Data,
    locale: Locale,
    theme: &ThemePalette,
    glyphs: &PromptGlyphs,
) -> TutorialMenuRenderOut {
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

    let done_count = completed_lesson_count(progress);
    let all_done = done_count == TUTORIAL_LESSON_COUNT;
    let total_exercises: usize = data.tutorials.lessons.iter().map(|l| l.steps.len()).sum();
    let cur = ui.cursor.min(TUTORIAL_LESSON_COUNT.saturating_sub(1));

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
            Some(&format!(
                "{} · {}",
                data.text(locale, "tutorial.select_lesson"),
                pick4(
                    locale,
                    "PS1 四方大师 5 课 16 练实操学院",
                    "PS1 四方大師 5 課 16 練實操學院",
                    "PS1 Tetra Master 5-Lesson Academy",
                    "PS1 クアッドミスト 5講座・16演習"
                )
            )),
            theme.panel_bg,
            theme.border_focus,
            theme,
        );
        let bar = format_progress_bar(done_count, TUTORIAL_LESSON_COUNT, 15);
        let grad_badge = if all_done {
            format!("★ {}", data.text(locale, "tutorial.all_completed"))
        } else {
            format!(
                "{}: {done_count}/{TUTORIAL_LESSON_COUNT} ({total_exercises} {})",
                data.text(locale, "tutorial.progress"),
                data.text(locale, "tutorial.step")
            )
        };
        draw_text_clipped(
            buf,
            hi,
            hi.x,
            hi.y,
            &format!(" {grad_badge}  {bar}"),
            Style::default()
                .fg(if all_done { theme.ok } else { theme.arrow_gold })
                .bg(theme.panel_bg)
                .add_modifier(Modifier::BOLD),
        );

        // 2. Left Column: 5 Lessons
        let li = render_ff9_panel(
            buf,
            left_rect,
            Some(data.text(locale, "tutorial.select_lesson")),
            true,
            theme,
        );
        let row_h: u16 = if li.height >= 15 {
            3
        } else if li.height >= 10 {
            2
        } else {
            1
        };
        for (idx, lesson_id) in TutorialLesson::ALL.iter().enumerate() {
            let y = li.y + (idx as u16) * row_h;
            if y >= li.y + li.height {
                break;
            }
            let h = row_h.min((li.y + li.height).saturating_sub(y));
            let r = Rect::new(li.x, y, li.width, h);
            list_rects.push((idx, r));

            let is_cur = idx == cur;
            let done = progress.tutorial_progress.is_complete(*lesson_id);
            let def = data.tutorials.get(*lesson_id);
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

            let ptr = if is_cur { "☞" } else { " " };
            let glyph = if done { "★" } else { "▶" };
            let title = def
                .map(|d| data.text(locale, &d.name_key))
                .unwrap_or("Lesson");
            let step_cnt = def.map_or(0, |d| d.steps.len());
            let badge = if done {
                format!("★ {step_cnt}/{step_cnt}")
            } else {
                format!("0/{step_cnt}")
            };
            let st = Style::default()
                .fg(if is_cur {
                    theme.select_fg
                } else if done {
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
                &format!("{ptr} {glyph} {title}"),
                st,
                &badge,
                Style::default()
                    .fg(if done {
                        theme.ok
                    } else if is_cur {
                        theme.arrow_gold
                    } else {
                        theme.accent
                    })
                    .bg(bg)
                    .add_modifier(Modifier::BOLD),
            );
            if h >= 2
                && let Some(d) = def
            {
                let desc = data.text(locale, &d.description_key);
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

        // 3. Right Column: Lesson Syllabus & Interactive Guidance Overview
        if let Some(lesson_id) = TutorialLesson::ALL.get(cur)
            && let Some(def) = data.tutorials.get(*lesson_id)
            && right_rect.width >= 26
            && right_rect.height >= 10
        {
            let ri = render_ff9_panel(
                buf,
                right_rect,
                Some(data.text(locale, &def.name_key)),
                false,
                theme,
            );
            let done = progress.tutorial_progress.is_complete(*lesson_id);
            let desc = data.text(locale, &def.description_key);
            let wrapped = wrap_text_width(desc, ri.width.saturating_sub(2) as usize, 4);
            let mut ry = ri.y;
            for line in &wrapped {
                if ry >= ri.y + ri.height {
                    break;
                }
                draw_text_clipped(
                    buf,
                    ri,
                    ri.x + 1,
                    ry,
                    line,
                    Style::default()
                        .fg(theme.arrow_gold)
                        .bg(theme.panel_bg)
                        .add_modifier(Modifier::BOLD),
                );
                ry += 1;
            }
            ry += 1;
            if ry < ri.y + ri.height {
                draw_text_clipped(
                    buf,
                    ri,
                    ri.x + 1,
                    ry,
                    &format!(
                        "── {} ({}) ──",
                        pick4(
                            locale,
                            "本课实战练习清单",
                            "本課實戰練習清單",
                            "Lesson Exercises",
                            "本講座の演習一覧"
                        ),
                        def.steps.len()
                    ),
                    Style::default()
                        .fg(theme.accent)
                        .bg(theme.panel_bg)
                        .add_modifier(Modifier::BOLD),
                );
                ry += 1;
            }

            for (i, ex) in def.steps.iter().enumerate() {
                if ry >= ri.y + ri.height.saturating_sub(3) {
                    break;
                }
                let prompt = data.text(locale, &ex.prompt_key);
                let ex_lines = wrap_text_width(
                    &format!("▸ {}. {prompt}", i + 1),
                    ri.width.saturating_sub(2) as usize,
                    2,
                );
                for l in ex_lines {
                    if ry >= ri.y + ri.height.saturating_sub(2) {
                        break;
                    }
                    draw_text_clipped(
                        buf,
                        ri,
                        ri.x + 1,
                        ry,
                        &l,
                        Style::default().fg(theme.text).bg(theme.panel_bg),
                    );
                    ry += 1;
                }
            }

            let status_y = ri.y + ri.height.saturating_sub(2);
            if status_y > ry.saturating_sub(1) && status_y < ri.y + ri.height {
                let note = if all_done {
                    pick4(
                        locale,
                        "★ 恭喜毕业！已获全课徽章 — 按 [C] 直通盖亚职业生涯！",
                        "★ 恭喜畢業！已獲全課徽章 — 按 [C] 直通蓋亞職業生涯！",
                        "★ Graduate Badge Earned! Press [C] to launch Gaia Career!",
                        "★ 全講座修了！[C] でガイア生涯へ進めます！",
                    )
                } else if done {
                    pick4(
                        locale,
                        "★ 本课已完成！可随时重温，或选择下一课继续进阶。",
                        "★ 本課已完成！可隨時重溫，或選擇下一課繼續進階。",
                        "★ Lesson completed! Replay anytime or advance to the next lesson.",
                        "★ 修了済み！いつでも復習でき、次の講座へ進めます。",
                    )
                } else {
                    pick4(
                        locale,
                        "▸ 实操桌面将金色高亮目标手牌与落点，走错时提供即时温和纠错。",
                        "▸ 實操桌面將金色高亮目標手牌與落點，走錯時提供即時溫和糾錯。",
                        "▸ Tabletop highlights the guided card & square in gold with instant coaching.",
                        "▸ 盤面と手札が金色にガイドされ、ミス時は即座に解説されます。",
                    )
                };
                draw_text_clipped(
                    buf,
                    ri,
                    ri.x + 1,
                    status_y,
                    note,
                    Style::default()
                        .fg(if all_done || done {
                            theme.ok
                        } else {
                            theme.text_dim
                        })
                        .bg(theme.panel_bg)
                        .add_modifier(Modifier::BOLD),
                );
            }
        }
    }

    // 4. Bottom Clickable ButtonBar
    let mut specs = vec![
        ButtonSpec::new(
            pick4(
                locale,
                "[Enter] ★ 开始本课",
                "[Enter] ★ 開始本課",
                "[Enter] ★ Start Lesson",
                "[Enter] ★ 講座開始",
            ),
            theme.ok,
        ),
        ButtonSpec::new(
            pick4(
                locale,
                "[C] 前往盖亚生涯",
                "[C] 前往蓋亞生涯",
                "[C] Gaia Career",
                "[C] ガイア生涯",
            ),
            theme.arrow_gold,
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
    if all_done {
        specs[1] = ButtonSpec::new(
            pick4(
                locale,
                "[C] ★ 毕业直通盖亚生涯",
                "[C] ★ 畢業直通蓋亞生涯",
                "[C] ★ Graduate -> Career",
                "[C] ★ 修了→ガイア生涯",
            ),
            theme.arrow_gold,
        );
    }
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

    TutorialMenuRenderOut {
        list_rects,
        footer_buttons,
    }
}
