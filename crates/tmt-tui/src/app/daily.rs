// SPDX-License-Identifier: GPL-3.0-only
//! Daily Challenge Hub (`app/daily.rs`):
//! - Pure stdlib Gregorian calendar date derivation (`today_daily_date`, `shift_daily_date`)
//! - Powered directly by `tmt_core::DailyChallenge::generate` & `DailySession`
//! - Displays today's / historical date matchup, dealt 5-card hand, opponent AI stars,
//!   blocked stones, local best score, win streak, and history log

use crate::data::{Data, Locale, pick4};
use crate::input::PromptGlyphs;
use crate::storage::ProgressRecord;
use crate::theme::ThemePalette;
use crate::widgets::button_bar::{ButtonOrientation, ButtonSpec, HitRect, render_button_bar};
use crate::widgets::world_map::format_arrows_inline;
use crate::widgets::{
    ai_stars, draw_row_with_right_badge, draw_text_clipped, format_progress_bar, render_ff9_panel,
    render_royal_panel,
};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
};
use std::time::{SystemTime, UNIX_EPOCH};
use tmt_core::{DailyChallenge, DailyDate, DailyScore, Owner};

/// Howard Hinnant civil-from-days algorithm (pure stdlib, zero extra crates).
pub fn civil_from_days(days_since_epoch: i64) -> DailyDate {
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365; // [0, 399]
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = doy - (153 * mp + 2) / 5 + 1; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 }; // [1, 12]
    let year = (y + i64::from(m <= 2)).clamp(2000, 9999) as u16;
    DailyDate::new(year, m as u8, d as u8).unwrap_or(DailyDate {
        year: 2026,
        month: 1,
        day: 1,
    })
}

pub fn days_from_civil(date: DailyDate) -> i64 {
    let y = i64::from(date.year) - i64::from(date.month <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m = u64::from(date.month);
    let d = u64::from(date.day);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + (doe as i64) - 719_468
}

/// Derive today's Gregorian `DailyDate` from system clock.
pub fn today_daily_date() -> DailyDate {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    civil_from_days(secs.div_euclid(86_400))
}

pub fn shift_daily_date(date: DailyDate, delta_days: i64) -> DailyDate {
    civil_from_days(days_from_civil(date) + delta_days)
}

#[derive(Debug, Clone)]
pub struct DailyUi {
    pub selected_date: DailyDate,
}

impl Default for DailyUi {
    fn default() -> Self {
        Self {
            selected_date: today_daily_date(),
        }
    }
}

impl DailyUi {
    pub fn step_day(&mut self, delta: i64) {
        self.selected_date = shift_daily_date(self.selected_date, delta);
    }

    pub fn jump_today(&mut self) {
        self.selected_date = today_daily_date();
    }
}

/// Compute consecutive daily win streak ending at `today` (or yesterday if today not played yet).
pub fn current_daily_streak(progress: &ProgressRecord, today: DailyDate) -> usize {
    let mut streak = 0usize;
    let today_key = today.to_string();
    let mut cursor = if progress
        .daily_records
        .get(&today_key)
        .is_some_and(|e| e.won)
    {
        today
    } else {
        shift_daily_date(today, -1)
    };
    loop {
        let key = cursor.to_string();
        if progress.daily_records.get(&key).is_some_and(|e| e.won) {
            streak += 1;
            cursor = shift_daily_date(cursor, -1);
        } else {
            break;
        }
    }
    streak
}

/// Merge a finished `DailyScore` into persistent `ProgressRecord`.
pub fn record_daily_score(progress: &mut ProgressRecord, date: DailyDate, score: &DailyScore) {
    let key = date.to_string();
    let won = score.outcome.winner() == Some(Owner::Player);
    let entry = progress.daily_records.entry(key).or_default();
    entry.attempts += 1;
    if won {
        entry.won = true;
    }
    if score.points > entry.best_points
        || (score.points == entry.best_points && score.opponent_points < entry.opponent_points)
        || entry.attempts == 1
    {
        entry.best_points = score.points;
        entry.opponent_points = score.opponent_points;
    }
}

pub struct DailyRenderOut {
    pub footer_buttons: Vec<HitRect>,
}

#[allow(clippy::too_many_arguments)]
pub fn render_daily_hub(
    frame: &mut Frame,
    area: Rect,
    ui: &DailyUi,
    progress: &ProgressRecord,
    data: &Data,
    locale: Locale,
    theme: &ThemePalette,
    glyphs: &PromptGlyphs,
) -> DailyRenderOut {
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

    let today = today_daily_date();
    let is_today = ui.selected_date == today;
    let streak = current_daily_streak(progress, today);
    let total_won = progress.daily_records.values().filter(|e| e.won).count();
    let challenge = DailyChallenge::generate(ui.selected_date, &data.cards, &data.world).ok();

    let left_w = (body.width * 54 / 100).clamp(36, 70).min(body.width);
    let left_rect = Rect::new(body.x, body.y, left_w, body.height);
    let right_rect = Rect::new(
        body.x + left_w,
        body.y,
        body.width.saturating_sub(left_w),
        body.height,
    );

    {
        let buf = frame.buffer_mut();

        // 1. Top 3-Row Royal Header
        let hi = render_royal_panel(
            buf,
            header,
            Some(&format!(
                "{} · {}",
                data.text(locale, "daily.title"),
                ui.selected_date
            )),
            theme.panel_bg,
            theme.border_focus,
            theme,
        );
        let top_info = format!(
            " {} {} {}  │  ★ {}: {}  │  {}: {}  │  {}: {}",
            data.text(locale, "daily.date"),
            ui.selected_date,
            if is_today {
                format!("[{}]", data.text(locale, "daily.today"))
            } else {
                pick4(locale, "[历史日题]", "[歷史日題]", "[Archive]", "[過去日]").to_string()
            },
            pick4(locale, "连胜", "連勝", "Streak", "連勝"),
            streak,
            pick4(locale, "累计通关", "累計通關", "Total Wins", "累計勝利"),
            total_won,
            data.text(locale, "daily.seed"),
            ui.selected_date.seed(),
        );
        draw_text_clipped(
            buf,
            hi,
            hi.x,
            hi.y,
            &top_info,
            Style::default()
                .fg(theme.arrow_gold)
                .bg(theme.panel_bg)
                .add_modifier(Modifier::BOLD),
        );

        // 2. Left Panel: Daily Matchup Briefing & Dealt 5-Card Hand
        let li = render_ff9_panel(
            buf,
            left_rect,
            Some(&format!(
                "{} — {}",
                data.text(locale, "daily.title"),
                ui.selected_date
            )),
            true,
            theme,
        );
        let mut ry = li.y;
        draw_text_clipped(
            buf,
            li,
            li.x + 1,
            ry,
            data.text(locale, "daily.description"),
            Style::default().fg(theme.text_dim).bg(theme.panel_bg),
        );
        ry += 2;

        if let Some(ch) = &challenge {
            let npc = data.world.npc(&ch.opponent_id);
            let npc_name = npc
                .map(|n| data.text(locale, &n.name_key))
                .unwrap_or(&ch.opponent_id);
            let ai_lvl = npc.map_or(2, |n| n.ai_level);
            let first_lbl = match ch.setup.first {
                Owner::Player => pick4(
                    locale,
                    "■ 蓝方先手",
                    "■ 藍方先手",
                    "■ Blue First",
                    "■ 青先攻",
                ),
                Owner::Opponent => pick4(
                    locale,
                    "◆ 红方先手",
                    "◆ 紅方先手",
                    "◆ Red First",
                    "◆ 赤先攻",
                ),
            };

            let rows = [
                (
                    format!(
                        "▸ {}: {}  {}",
                        data.text(locale, "ui.opponent"),
                        npc_name,
                        ai_stars(ai_lvl)
                    ),
                    theme.select_fg,
                    true,
                ),
                (
                    format!(
                        "▸ {}: {}  │  {}: {}  │  {}: {}",
                        data.text(locale, "daily.seed"),
                        ch.setup.seed,
                        data.text(locale, "ui.blocked_cells"),
                        ch.setup.blocked.len(),
                        pick4(locale, "先手", "先手", "First", "先攻"),
                        first_lbl
                    ),
                    theme.accent,
                    false,
                ),
            ];
            for (txt, col, bold) in rows {
                if ry >= li.y + li.height {
                    break;
                }
                let mut st = Style::default().fg(col).bg(theme.panel_bg);
                if bold {
                    st = st.add_modifier(Modifier::BOLD);
                }
                draw_text_clipped(buf, li, li.x + 1, ry, &txt, st);
                ry += 1;
            }

            ry += 1;
            if ry < li.y + li.height {
                draw_text_clipped(
                    buf,
                    li,
                    li.x + 1,
                    ry,
                    pick4(
                        locale,
                        "── 今日固定发牌（■ 蓝方 5 张出战手牌）──",
                        "── 今日固定發牌（■ 藍方 5 張出戰手牌）──",
                        "── Fixed Daily Deal (■ Blue 5-Card Hand) ──",
                        "── 本日の固定手札（■ 青 5枚）──",
                    ),
                    Style::default()
                        .fg(theme.blue_accent)
                        .bg(theme.panel_bg)
                        .add_modifier(Modifier::BOLD),
                );
                ry += 1;
            }
            for (slot, card) in ch.setup.hands[0].iter().enumerate() {
                if ry >= li.y + li.height {
                    break;
                }
                let line = format!(
                    " [{}] #{:03} {:<16} [{}]  {}",
                    slot + 1,
                    card.species_id + 1,
                    data.card_name(locale, card.species_id),
                    card.display_code(),
                    format_arrows_inline(card.arrows),
                );
                draw_text_clipped(
                    buf,
                    li,
                    li.x + 1,
                    ry,
                    &line,
                    Style::default().fg(theme.text).bg(theme.panel_bg),
                );
                ry += 1;
            }

            // Show current date record if attempted
            ry += 1;
            if ry < li.y + li.height {
                let date_key = ui.selected_date.to_string();
                let rec_txt = if let Some(entry) = progress.daily_records.get(&date_key) {
                    format!(
                        "★ {}: ■ {} ∶ {} ◆  ({}: {} · {})",
                        data.text(locale, "daily.best_score"),
                        entry.best_points,
                        entry.opponent_points,
                        pick4(locale, "尝试", "嘗試", "Tries", "挑戦数"),
                        entry.attempts,
                        if entry.won {
                            data.text(locale, "daily.completed")
                        } else {
                            pick4(locale, "未获胜", "未獲勝", "Not yet won", "未勝利")
                        }
                    )
                } else {
                    pick4(
                        locale,
                        "▸ 本日尚未挑战 — 按 [Enter] 立即开战并保存复盘录像！",
                        "▸ 本日尚未挑戰 — 按 [Enter] 立即開戰並儲存覆盤錄像！",
                        "▸ Not yet attempted — press [Enter] to start & auto-record replay!",
                        "▸ 未挑戦 — [Enter] で対戦開始（終了後リプレイ自動保存）！",
                    )
                    .to_string()
                };
                draw_text_clipped(
                    buf,
                    li,
                    li.x + 1,
                    ry,
                    &rec_txt,
                    Style::default()
                        .fg(theme.ok)
                        .bg(theme.panel_bg)
                        .add_modifier(Modifier::BOLD),
                );
            }
        }

        // 3. Right Panel: Streak, Stats & Recent Daily History
        if right_rect.width >= 24 && right_rect.height >= 10 {
            let ri = render_ff9_panel(
                buf,
                right_rect,
                Some(pick4(
                    locale,
                    "本地每日挑战战绩与连胜",
                    "本地每日挑戰戰績與連勝",
                    "Local Best Scores & Streak",
                    "ローカル記録・連勝履歴",
                )),
                false,
                theme,
            );
            let total_played = progress.daily_records.len();
            let bar = format_progress_bar(total_won, total_played.max(1), 12);
            let stat_lines = [
                format!(
                    "★ {}: {} {}",
                    pick4(locale, "当前连胜", "當前連勝", "Current Streak", "現在連勝"),
                    streak,
                    pick4(locale, "天", "天", "days", "日")
                ),
                format!(
                    "● {}: {total_won}/{total_played}  {bar}",
                    pick4(locale, "胜场比率", "勝場比率", "Win Rate", "勝率")
                ),
            ];
            for (i, line) in stat_lines.iter().enumerate() {
                draw_text_clipped(
                    buf,
                    ri,
                    ri.x + 1,
                    ri.y + i as u16,
                    line,
                    Style::default()
                        .fg(if i == 0 {
                            theme.arrow_gold
                        } else {
                            theme.accent
                        })
                        .bg(theme.panel_bg)
                        .add_modifier(Modifier::BOLD),
                );
            }

            let hy0 = ri.y + 3;
            if hy0 < ri.y + ri.height {
                draw_text_clipped(
                    buf,
                    ri,
                    ri.x + 1,
                    hy0,
                    pick4(
                        locale,
                        "── 历史挑战记录（最新优先）──",
                        "── 歷史挑戰記錄（最新優先）──",
                        "── Recent Daily History ──",
                        "── 最近の挑戦履歴 ──",
                    ),
                    Style::default().fg(theme.text_dim).bg(theme.panel_bg),
                );
                let mut row_y = hy0 + 1;
                if progress.daily_records.is_empty() {
                    draw_text_clipped(
                        buf,
                        ri,
                        ri.x + 1,
                        row_y,
                        pick4(
                            locale,
                            "暂无每日挑战记录。",
                            "暫無每日挑戰記錄。",
                            "No daily runs recorded yet.",
                            "まだ記録がありません。",
                        ),
                        Style::default().fg(theme.text_dim).bg(theme.panel_bg),
                    );
                } else {
                    for (date_str, entry) in progress.daily_records.iter().rev() {
                        if row_y >= ri.y + ri.height {
                            break;
                        }
                        let icon = if entry.won { "★" } else { "●" };
                        let col = if entry.won { theme.ok } else { theme.text_dim };
                        draw_row_with_right_badge(
                            buf,
                            Rect::new(ri.x, row_y, ri.width, 1),
                            ri.x + 1,
                            &format!("{icon} {date_str}"),
                            Style::default().fg(col).bg(theme.panel_bg),
                            &format!(
                                "■{}∶{}◆ ({}x)",
                                entry.best_points, entry.opponent_points, entry.attempts
                            ),
                            Style::default().fg(theme.arrow_gold).bg(theme.panel_bg),
                        );
                        row_y += 1;
                    }
                }
            }
        }
    }

    // 4. Bottom Clickable ButtonBar
    let lbl_start = format!("[Enter] ★ {}", data.text(locale, "daily.start"));
    let lbl_today = format!("[H] {}", data.text(locale, "daily.today"));
    let specs = [
        ButtonSpec::new(&lbl_start, theme.ok),
        ButtonSpec::new(
            pick4(
                locale,
                "[←] 前一天",
                "[←] 前一天",
                "[←] Prev Day",
                "[←] 前日",
            ),
            theme.accent,
        ),
        ButtonSpec::new(
            pick4(
                locale,
                "[→] 后一天",
                "[→] 後一天",
                "[→] Next Day",
                "[→] 翌日",
            ),
            theme.accent,
        ),
        ButtonSpec::new(&lbl_today, theme.arrow_gold),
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

    DailyRenderOut { footer_buttons }
}
